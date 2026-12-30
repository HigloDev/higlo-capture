//! Offline QR reader. Values are display text only, never shell targets.
use crate::{Frame, Res};
use rqrr::PreparedImage;

pub fn qr(frame: &Frame) -> Res<String> {
    let (w, h) = (frame.width() as usize, frame.height() as usize);
    let mut results = Vec::new();
    // A second pass also supports a light symbol on a dark background.
    for invert in [0u8, 255] {
        let mut image = PreparedImage::prepare_from_greyscale(w, h, |x, y| {
            let start = (y * w + x) * 4;
            let bgr = &frame.bgra[start..start + 3];
            let tone = u16::from(bgr[2]) * 3 + u16::from(bgr[1]) * 6 + u16::from(bgr[0]);
            (tone / 10) as u8 ^ invert
        });
        for grid in image.detect_grids() {
            if let Ok((_, text)) = grid.decode() {
                if !text.trim().is_empty() && !results.contains(&text) {
                    results.push(text);
                }
            }
        }
        if !results.is_empty() {
            return Ok(results.join("\r\n"));
        }
    }
    Err("没有在选区内找到二维码。".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_qr_in_either_polarity() {
        let code = include_str!("../tests/qr.txt").lines().collect::<Vec<_>>();
        let side = (code.len() + 8) * 5;
        let mut surface = vec![255; side * side * 4];
        for (j, row) in code.iter().enumerate() {
            for (i, dot) in row.bytes().enumerate() {
                if dot == b'1' {
                    for y in 0..5 {
                        let pos = (((j + 4) * 5 + y) * side + (i + 4) * 5) * 4;
                        surface[pos..pos + 20].fill(0);
                    }
                }
            }
        }
        for _ in 0..2 {
            for px in surface.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            let img = Frame::from_dib(side as i32, side as i32, surface.clone()).unwrap();
            assert_eq!(qr(&img).unwrap(), "HigloCapture-OK");
            for value in &mut surface {
                *value = !*value;
            }
        }
    }

    #[test]
    fn blank_is_not_a_code() {
        let img = Frame::from_dib(80, 60, vec![255; 80 * 60 * 4]).unwrap();
        assert!(qr(&img).is_err());
    }
}
