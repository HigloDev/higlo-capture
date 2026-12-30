//! Assemble a downward scroll by voting on vertical displacement.
//! Each landmark is a short run of row fingerprints, unique within one viewport.
//! Repeated lines, reverse movement and uncertain matches do not grow the image.
use crate::Frame;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

pub const MAX_PIXELS: usize = 38_000_000;

pub struct Panorama {
    image: Frame,
    // After merging, the last viewport of the output may lack a pinned header.
    // Compare to the actual previous screen, not the merged pixels.
    previous: Vec<u64>,
    pub viewport: usize,
    pub count: usize,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Still,
    Grew(usize),
    Uncertain,
    Full,
}

fn scan_lines(bytes: &[u8], pitch: usize) -> Vec<u64> {
    // Ignore narrow borders and the scroll bar. Keep original pixels for export.
    let trim = (pitch / 100) * 4;
    bytes
        .chunks_exact(pitch)
        .map(|row| {
            let mut stamp = DefaultHasher::new();
            row[trim..pitch - trim].hash(&mut stamp);
            stamp.finish()
        })
        .collect()
}

fn anchors(lines: &[u64]) -> HashMap<&[u64], Option<usize>> {
    let mut table = HashMap::with_capacity(lines.len());
    for (i, feature) in lines.windows(3).enumerate() {
        table
            .entry(feature)
            .and_modify(|p| *p = None)
            .or_insert(Some(i));
    }
    table
}

fn displacement(old: &[u64], new: &[u64]) -> Option<usize> {
    let height = old.len();
    let min_shared = (height / 6).max(16);
    let before = anchors(old);
    let mut votes = vec![0usize; height];
    for (feature, pos) in anchors(new) {
        if let (Some(Some(a)), Some(b)) = (before.get(feature), pos) {
            if *a > b && height - (a - b) >= min_shared {
                votes[a - b] += 1;
            }
        }
    }
    let (dy, &winner) = votes.iter().enumerate().max_by_key(|(_, v)| **v)?;
    if winner < 4 || votes.iter().filter(|&&v| v * 2 >= winner).count() != 1 {
        return None;
    }
    // Validate across the overlap. Fixed navigation bars can survive at its ends.
    let shared = height - dy;
    let margin = shared / 8;
    let core = margin..shared - margin;
    let correct = core.clone().filter(|&y| old[y + dy] == new[y]).count();
    if correct * 5 < core.len() * 4 {
        return None;
    }
    Some(dy)
}

impl Panorama {
    pub fn start(first: Frame) -> Self {
        Self {
            viewport: first.height() as usize,
            previous: scan_lines(&first.bgra, first.stride()),
            image: first,
            count: 1,
        }
    }

    pub fn view(&self) -> &Frame {
        &self.image
    }

    pub fn into_frame(self) -> Frame {
        self.image
    }

    pub fn feed(&mut self, capture: &Frame) -> Step {
        if self.image.width() != capture.width() || self.viewport != capture.height() as usize {
            return Step::Uncertain;
        }
        let end = self.image.bgra.len();
        let pitch = capture.stride();
        let old = &self.previous;
        let new = scan_lines(&capture.bgra, pitch);
        if old == &new {
            return Step::Still;
        }
        let Some(dy) = displacement(old, &new) else {
            return Step::Uncertain;
        };
        let extra = dy * pitch;
        if end + extra > MAX_PIXELS * 4 || self.image.bgra.try_reserve(extra).is_err() {
            return Step::Full;
        }
        // Join inside a matching span, keeping the first header and latest footer.
        let overlap = self.viewport - dy;
        let cut = (1..overlap)
            .filter(|&i| old[i + dy - 1..=i + dy] == new[i - 1..=i])
            .min_by_key(|&i| i.abs_diff(overlap / 2));
        let Some(cut) = cut else {
            return Step::Uncertain;
        };
        self.image.bgra.truncate(end - (overlap - cut) * pitch);
        self.image
            .bgra
            .extend_from_slice(&capture.bgra[cut * pitch..]);
        self.previous = new;
        self.count += 1;
        Step::Grew(dy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(start: usize, rows: usize, pinned: bool) -> Frame {
        let mut pixels = Vec::new();
        for y in 0..rows {
            let row = y + start;
            for x in 0..120 {
                let color = if pinned && (y < 10 || y >= rows - 8) {
                    [90, 50, 15, 255]
                } else if row % 37 < 24 {
                    [255; 4]
                } else {
                    [row as u8, (row >> 8) as u8, (row * x % 251) as u8, 255]
                };
                pixels.extend(color);
            }
        }
        Frame::from_dib(120, rows as i32, pixels).unwrap()
    }

    #[test]
    fn long_capture_keeps_lines_in_order_and_fixed_bars_once() {
        for pinned in [true, false] {
            let mut roll = Panorama::start(sheet(0, 360, pinned));
            let mut start = 0;
            for dy in [1, 19, 53, 160, 231, 98, 5, 110] {
                start += dy;
                let shot = sheet(start, 360, pinned);
                assert_eq!(roll.feed(&shot), Step::Grew(dy));
                assert_eq!(roll.feed(&shot), Step::Still);
                assert!(
                    roll.view().bgra == sheet(0, 360 + start, pinned).bgra,
                    "offset={start}, pinned={pinned}"
                );
            }
            assert_eq!(roll.count, 9);
        }
    }

    #[test]
    fn wrong_size_reverse_and_unrelated_content_leave_output_intact() {
        let mut roll = Panorama::start(sheet(100, 200, false));
        for shot in [
            sheet(75, 200, false),
            sheet(300, 200, false),
            sheet(125, 202, false),
        ] {
            assert_eq!(roll.feed(&shot), Step::Uncertain);
        }
        assert_eq!(roll.view().bgra, sheet(100, 200, false).bgra);
        assert_eq!(roll.count, 1);
    }

    #[test]
    fn repeating_rows_are_ambiguous() {
        let a: Vec<u64> = (0..200).map(|i| i % 12).collect();
        let b: Vec<u64> = (0..200).map(|i| (i + 5) % 12).collect();
        assert_eq!(displacement(&a, &b), None);
    }
}
