use crate::{
    geom::*,
    paint::{Tool, Tool::*},
};
pub const TOOLS: [Tool; 17] = [
    Box, Oval, Face, Arrow, Pen, Mosaic, Text, Undo, Redo, Scroll, Ocr, Translate, Ai, Pin, Save,
    Cancel, Done,
];
pub fn drawing(t: Tool) -> bool {
    matches!(t, Box | Oval | Face | Arrow | Pen | Mosaic | Text)
}
pub struct Layout {
    pub bar: R,
    pub buttons: Vec<(Tool, R)>,
    pub dividers: Vec<R>,
    pub palette: Option<R>,
    pub opts: Vec<R>,
}
impl Layout {
    pub fn new(sel: R, view: R, active: Option<Tool>, dpi: u32) -> Self {
        // Position the main strip first. A second row always points back to its tool.
        let scale = (dpi.max(96) as f32 / 96.)
            .min((view.w - 12) as f32 / 728.)
            .min((view.h - 8) as f32 / 170.)
            .clamp(0.34, 4.);
        let dp = |n: i32| (scale * n as f32).round() as i32;
        let w = dp(724);
        let h = dp(50);
        let edge = dp(5);
        let gap = dp(12);
        let below = sel.bottom() + gap;
        let above = sel.y - gap - h;
        let y = if below + h <= view.bottom() - edge {
            below
        } else if above >= view.y + edge {
            above
        } else {
            sel.bottom() - h - gap
        };
        let bar = r(sel.right() - w, y, w, h).fit(view.grow(-edge));
        let mut buttons = Vec::new();
        let mut dividers = Vec::new();
        let mut x = 6;
        for t in TOOLS {
            if matches!(t, Undo | Scroll | Pin) {
                dividers.push(r(bar.x + dp(x + 5), bar.y + dp(15), dp(1).max(1), dp(20)));
                x += 11;
            }
            buttons.push((t, r(bar.x + dp(x), bar.y + dp(6), dp(39), dp(38))));
            x += 40;
        }
        let mut palette = None;
        let mut opts = Vec::new();
        if let Some(tool) = active.filter(|t| drawing(*t)) {
            let target = buttons.iter().find(|(t, _)| *t == tool).unwrap().1;
            let mut cells = Vec::new();
            let (pw, ph) = match tool {
                Face => {
                    for i in 0..12 {
                        cells.push(r(8 + i % 6 * 40, 7 + i / 6 * 39, 39, 38))
                    }
                    (256, 92)
                }
                Text => {
                    cells.push(r(10, 8, 127, 32));
                    cells.push(r(142, 8, 63, 32));
                    for i in 0..4 {
                        cells.push(r(218 + i * 34, 8, 33, 32))
                    }
                    for i in 0..8 {
                        cells.push(r(10 + i * 30, 53, 30, 30))
                    }
                    for i in 0..3 {
                        cells.push(r(258 + i * 32, 52, 32, 32))
                    }
                    (364, 92)
                }
                _ => {
                    for i in 0..3 {
                        cells.push(r(8 + i * 32, 8, 31, 32))
                    }
                    if tool == Mosaic {
                        cells.extend([r(118, 8, 78, 32), r(196, 8, 98, 32)]);
                        (302, 48)
                    } else {
                        for i in 0..8 {
                            cells.push(r(116 + i * 30, 9, 30, 30))
                        }
                        if matches!(tool, Box | Oval) {
                            cells.push(r(367, 8, 33, 32));
                            (408, 48)
                        } else {
                            (364, 48)
                        }
                    }
                }
            };
            let above = bar.y - dp(ph + 9);
            let below = bar.bottom() + dp(9);
            let py = if above >= view.y + edge
                && (bar.bottom() < sel.y || below + dp(ph) > view.bottom() - edge)
            {
                above
            } else {
                below
            };
            let popup = r(target.mid().x - dp(26), py, dp(pw), dp(ph)).fit(view.grow(-edge));
            palette = Some(popup);
            for cell in cells {
                opts.push(r(
                    popup.x + dp(cell.x),
                    popup.y + dp(cell.y),
                    dp(cell.w),
                    dp(cell.h),
                ))
            }
        }
        Self {
            bar,
            buttons,
            dividers,
            palette,
            opts,
        }
    }
    pub fn scale(&self) -> f32 {
        self.bar.w as f32 / 724.
    }
    pub fn hit(&self, pos: P) -> Option<Tool> {
        crate::ui::hit(&self.buttons, pos)
    }
    pub fn over(&self, pos: P) -> bool {
        self.bar.contains(pos) || self.palette.is_some_and(|b| b.contains(pos))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_topmost_visible_control_receives_a_click() {
        let hits = [
            (Pen, r(-2, 3, 6, 4)),
            (Arrow, r(2, 5, 8, 4)),
            (Undo, r(3, 5, 0, 8)),
        ];
        assert_eq!(crate::ui::hit(&hits, p(3, 6)), Some(Arrow));
        assert_eq!(crate::ui::hit(&hits, p(-2, 3)), Some(Pen));
        assert_eq!(crate::ui::hit(&hits, p(10, 6)), None);
    }
    #[test]
    fn on_screen() {
        for view in [
            r(0, 0, 640, 480),
            r(0, 0, 1920, 1080),
            r(1920, 100, 1440, 900),
        ] {
            for s in [
                view,
                r(view.x, view.y, 2, 2),
                r(view.right() - 40, view.bottom() - 60, 38, 58),
            ] {
                for dpi in [96, 144, 192] {
                    let l = Layout::new(s, view, Some(Text), dpi);
                    assert_eq!(l.bar.clip(view), l.bar);
                    assert_eq!(l.palette.unwrap().clip(view), l.palette.unwrap());
                    for (t, b) in &l.buttons {
                        assert_eq!(l.hit(b.mid()), Some(*t));
                        assert!(l.bar.contains(b.mid()))
                    }
                    for b in &l.opts {
                        assert!(l.palette.unwrap().contains(b.mid()))
                    }
                }
            }
        }
    }
}
