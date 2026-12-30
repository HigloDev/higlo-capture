use crate::{geom::*, win::*};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Rect, Stroke,
    Transform,
};
#[cfg(test)]
pub const INK: u32 = 0x202223;
pub const WHITE: u32 = 0xffffff;
#[cfg(test)]
pub const RED: u32 = 0xfa5151;
pub const COLORS: [u32; 8] = [
    0xff514b, 0xff992c, 0xffda36, 0x15c685, 0x2d96ff, 0x9664fa, 0x172026, 0xffffff,
];

impl Dib {
    pub(crate) fn path(&mut self, path: Option<Path>, color: u32, width: f32, alpha: u8) {
        let Some(path) = path else { return };
        let mut a = Paint::default();
        // The native DIB is BGRA. Swap red and blue once here, instead of on every frame.
        a.set_color(Color::from_rgba8(
            color as u8,
            (color >> 8) as u8,
            (color >> 16) as u8,
            alpha,
        ));
        let (w, h) = (self.w as u32, self.h as u32);
        let mut pix = PixmapMut::from_bytes(self.pixels(), w, h).unwrap();
        if width > 0. {
            let stroke = Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pix.stroke_path(&path, &a, &stroke, Transform::identity(), None);
        } else {
            pix.fill_path(&path, &a, FillRule::Winding, Transform::identity(), None);
        }
    }
    pub fn rect(&mut self, b: R, c: u32, width: f32) {
        if let Some(b) = Rect::from_xywh(b.x as _, b.y as _, b.w as _, b.h as _) {
            self.path(Some(PathBuilder::from_rect(b)), c, width, 255)
        }
    }
    pub fn round(&mut self, b: R, radius: f32, c: u32, opacity: u8) {
        let (x, y, w, h) = (b.x as f32, b.y as f32, b.right() as f32, b.bottom() as f32);
        let k = radius.min((w - x) / 2.).min((h - y) / 2.);
        let mut t = PathBuilder::new();
        t.move_to(x + k, y);
        t.line_to(w - k, y);
        t.quad_to(w, y, w, y + k);
        t.line_to(w, h - k);
        t.quad_to(w, h, w - k, h);
        t.line_to(x + k, h);
        t.quad_to(x, h, x, h - k);
        t.line_to(x, y + k);
        t.quad_to(x, y, x + k, y);
        t.close();
        self.path(t.finish(), c, 0., opacity);
    }
    #[cfg(test)]
    pub fn panel(&mut self, b: R) {
        for i in (1..=7).rev() {
            self.round(
                b.by(0, 2).grow(i),
                9. + i as f32,
                0,
                if i <= 2 { 10 } else { 4 },
            );
        }
        self.round(b, 8., WHITE, 255)
    }
    pub fn ellipse(&mut self, b: R, c: u32, width: f32) {
        let mut t = PathBuilder::new();
        if let Some(rect) = Rect::from_xywh(b.x as _, b.y as _, b.w as _, b.h as _) {
            t.push_oval(rect);
            self.path(t.finish(), c, width, 255)
        }
    }
    pub fn dot(&mut self, m: P, rad: i32, c: u32) {
        self.ellipse(r(m.x - rad, m.y - rad, rad * 2, rad * 2), c, 0.)
    }
    pub fn line(&mut self, pts: &[P], color: u32, width: f32) {
        if pts.len() < 2 {
            if let Some(&a) = pts.first() {
                self.dot(a, ((width / 2.) as i32).max(1), color)
            }
            return;
        }
        let mut t = PathBuilder::new();
        t.move_to(pts[0].x as _, pts[0].y as _);
        for a in &pts[1..] {
            t.line_to(a.x as _, a.y as _)
        }
        if width == 0. {
            t.close();
        }
        self.path(t.finish(), color, width, 255);
    }
    pub fn text(&self, b: R, s: &str, sz: i32, c: u32, bold: bool, flags: u32) {
        self.text_font(b, s, &Font::new(sz, bold), c, flags)
    }
    pub fn text_font(&self, b: R, s: &str, font: &Font, c: u32, flags: u32) {
        unsafe {
            let old = SelectObject(self.dc, font.handle());
            let mut area = RECT {
                left: b.x,
                top: b.y,
                right: b.right(),
                bottom: b.bottom(),
            };
            SetBkMode(self.dc, TRANSPARENT as _);
            SetTextColor(
                self.dc,
                ((c >> 16) & 255) | (c & 0xff00) | ((c & 255) << 16),
            );
            let ws = wide(s);
            DrawTextW(self.dc, ws.as_ptr(), -1, &mut area, flags | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
    }
    pub fn shadow_text(&self, z: R, s: &str, face: &Font, flags: u32) {
        let clip = z.clip(self.area());
        if clip.w <= 0 || clip.h <= 0 {
            return;
        }
        let Ok(bg) = Dib::new(clip.w, clip.h) else {
            return;
        };
        unsafe {
            BitBlt(
                bg.dc, 0, 0, clip.w, clip.h, self.dc, clip.x, clip.y, SRCCOPY,
            );
            bg.text_font(z.by(-clip.x, -clip.y), s, face, 0x061d17, flags);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as _,
                BlendFlags: 0,
                SourceConstantAlpha: 94,
                AlphaFormat: 0,
            };
            AlphaBlend(
                self.dc, clip.x, clip.y, clip.w, clip.h, bg.dc, 0, 0, clip.w, clip.h, blend,
            );
        }
    }
    pub fn label(&self, b: R, s: &str, sz: i32, c: u32) {
        self.text(
            b,
            s,
            sz,
            c,
            false,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS,
        )
    }
    pub fn arrow(&mut self, start: P, end: P, c: u32, width: f32) {
        let (dx, dy) = ((end.x - start.x) as f32, (end.y - start.y) as f32);
        let len = dx.hypot(dy);
        if len < 3. {
            self.dot(end, 2, c);
            return;
        }
        let (u, v) = (dx / len, dy / len);
        let k = (width * 4.5 + 6.).min(len * 0.6);
        let point = |x: f32, y: f32| {
            p(
                (end.x as f32 - u * x - v * y).round() as _,
                (end.y as f32 - v * x + u * y).round() as _,
            )
        };
        self.line(
            &[
                start,
                point(k * 0.74, width * 0.82),
                point(k, k * 0.38),
                end,
                point(k, -k * 0.38),
                point(k * 0.74, -width * 0.82),
            ],
            c,
            0.,
        );
    }
    pub fn mosaic(&mut self, points: &[P], size: i32, clip: R) {
        use std::collections::BTreeSet;
        let size = size.max(3);
        let mut cells = BTreeSet::new();
        let mut last = points[0];
        for q in points {
            let (dx, dy) = (q.x - last.x, q.y - last.y);
            let n = 1 + dx.abs().max(dy.abs()) / (size / 2);
            for i in 0..=n {
                let x = (last.x + i * dx / n - clip.x).div_euclid(size);
                let y = (last.y + i * dy / n - clip.y).div_euclid(size);
                for ix in x - 1..=x + 1 {
                    for iy in y - 1..=y + 1 {
                        cells.insert((ix, iy));
                    }
                }
            }
            last = *q;
        }
        let stride = self.w as usize * 4;
        let bounds = clip.clip(self.area());
        let bytes = self.pixels();
        for (x, y) in cells {
            let b = r(clip.x + x * size, clip.y + y * size, size, size).clip(bounds);
            if b.w == 0 || b.h == 0 {
                continue;
            }
            let mut sum = [0u32; 3];
            for yy in b.y..b.bottom() {
                for xx in b.x..b.right() {
                    let start = stride * yy as usize + xx as usize * 4;
                    for k in 0..3 {
                        sum[k] += bytes[start + k] as u32;
                    }
                }
            }
            let col = sum.map(|s| (s / (b.w * b.h) as u32) as u8);
            for yy in b.y..b.bottom() {
                for xx in b.x..b.right() {
                    let start = stride * yy as usize + xx as usize * 4;
                    bytes[start..start + 3].copy_from_slice(&col);
                }
            }
        }
    }
    pub fn face(&mut self, center: P, radius: i32, kind: usize) {
        let a = radius;
        if kind >= 6 {
            let icon = ["👍", "👏", "👌", "❤", "🎉", "🔥"]
                .get(kind - 6)
                .copied()
                .unwrap_or("★");
            let ink = [0xe79013, 0xf59e24, 0xd78324, 0xf03b52, 0x9962e2, 0xf05411]
                .get(kind - 6)
                .copied()
                .unwrap_or(0xe87034);
            let z = r(center.x - a * 2, center.y - a * 2, 4 * a, 4 * a);
            self.text_font(
                z,
                icon,
                &Font::styled(a * 2, "Segoe UI Emoji", 400, false, false),
                ink,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
            return;
        }
        self.dot(center, a, 0xffb51f);
        self.dot(center, a - 1, 0xffd633);
        let m = |x: i32, y: i32| center.by(x * a / 10, y * a / 10);
        let d = 0x493326;
        for x in [-4, 4] {
            if kind == 2 || (x > 0 && kind == 1) {
                self.line(
                    &[m(x - 2, -1), m(x, -3), m(x + 2, -1)],
                    d,
                    (a / 7).max(1) as f32,
                )
            } else if kind == 3 {
                self.line(
                    &[
                        m(x, -1),
                        m(x - 3, -4),
                        m(x - 2, -6),
                        m(x, -5),
                        m(x + 2, -6),
                        m(x + 3, -4),
                    ],
                    0xf02c45,
                    0.,
                )
            } else {
                self.dot(m(x, -2), (a / 8).max(1), d);
            }
        }
        if kind == 4 {
            self.dot(m(0, 4), (a / 4).max(2), d)
        } else if kind == 5 {
            self.line(&[m(-4, 6), m(-2, 4), m(2, 4), m(4, 6)], d, 2.);
            self.dot(m(-5, 2), a / 6, 0x459ce6)
        } else {
            self.line(
                &[m(-5, 2), m(-3, 5), m(0, 6), m(3, 5), m(5, 2)],
                d,
                (a / 7).max(1) as f32,
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Box,
    Oval,
    Face,
    Arrow,
    Pen,
    Mosaic,
    Text,
    Undo,
    Redo,
    Scroll,
    Ocr,
    Translate,
    Ai,
    Pin,
    Save,
    Cancel,
    Done,
}
impl Tool {
    pub fn name(self) -> &'static str {
        use Tool::*;
        match self {
            Box => "矩形",
            Oval => "椭圆",
            Face => "表情",
            Arrow => "箭头",
            Pen => "画笔",
            Mosaic => "马赛克",
            Text => "文字",
            Undo => "撤销  Ctrl+Z",
            Redo => "重做  Ctrl+Y",
            Scroll => "滚动截图",
            Ocr => "提取文字",
            Translate => "翻译",
            Ai => "AI 助手",
            Pin => "钉在桌面",
            Save => "保存  Ctrl+S",
            Cancel => "取消  Esc",
            Done => "完成  Enter",
        }
    }
    pub fn icon(self) -> &'static str {
        use Tool::*;
        match self {
            Box => "square",
            Oval => "circle",
            Face => "smile",
            Arrow => "arrow-up-right",
            Pen => "pencil",
            Mosaic => "grid-3x3",
            Text => "type",
            Undo => "undo-2",
            Redo => "redo-2",
            Scroll => "move-vertical",
            Ocr => "scan-text",
            Translate => "languages",
            Ai => "sparkles",
            Pin => "pin",
            Save => "download",
            Cancel => "x",
            Done => "check",
        }
    }
    pub fn draw(
        self,
        a: &mut Dib,
        b: R,
        active: bool,
        hover: bool,
        disabled: bool,
        c: crate::ui::Colors,
    ) {
        use Tool::*;
        let k = b.h as f32 / 38.;
        use crate::ui::KeyState;
        let state = if disabled {
            KeyState::Disabled
        } else if self == Done {
            KeyState::Execute(hover)
        } else if active {
            KeyState::Down
        } else if hover {
            KeyState::Hover
        } else {
            KeyState::Plain
        };
        a.round_key(b, c, state);
        let ink = match state {
            KeyState::Disabled => c.edge,
            KeyState::Down => c.on_active,
            KeyState::Execute(_) => c.on,
            _ if self == Cancel => c.danger,
            _ => c.ink,
        };
        let size = if self == Done { 21. } else { 18. };
        a.glyph(
            crate::ui::centered(b, (size * k).round() as i32),
            self.icon(),
            ink,
            if self == Done { 2.5 * k } else { 1.65 * k },
        )
    }
}
#[derive(Clone, Debug)]
pub struct Mark {
    pub tool: Tool,
    pub points: Vec<P>,
    pub color: u32,
    pub weight: i32,
    pub text: String,
    pub face: usize,
    pub style: crate::prefs::TextStyle,
    pub filled: bool,
}
impl Mark {
    pub fn paint(&self, a: &mut Dib, b: R) {
        use Tool::*;
        let first = self.points[0];
        let end = *self.points.last().unwrap();
        let area = R::between(first, end);
        let c = self.color;
        let w = self.weight as f32;
        match self.tool {
            Box => a.rect(area, c, if self.filled { 0. } else { w }),
            Oval => a.ellipse(area, c, if self.filled { 0. } else { w }),
            Arrow => a.arrow(first, end, c, w),
            Pen => a.line(&self.points, c, w),
            Mosaic if self.text == "redact" => a.rect(area.clip(b), 0x282828, 0.),
            Mosaic => a.mosaic(&self.points, 4 + self.weight * 2, b),
            Face => a.face(first, 13 + self.weight * 3, self.face),
            Text => self.draw_text(a, b),
            _ => {}
        }
    }
    fn text_lines(&self, a: &Dib, b: R) -> (Vec<(String, i32)>, R) {
        let pos = self.points[0];
        let t = self.style;
        let font = t.face(t.size);
        let limit = (b.right() - pos.x).max(1);
        let mut lines = Vec::new();
        let mut width = 0;
        let dy = (t.size * t.spacing / 100).max(t.size + 2);
        unsafe {
            let previous = SelectObject(a.dc, font.handle());
            for item in self.text.lines() {
                if pos.y + dy * (lines.len() as i32) >= b.bottom() {
                    break;
                }
                let chars = item.encode_utf16().collect::<Vec<_>>();
                if chars.is_empty() {
                    lines.push((String::new(), 0));
                    continue;
                }
                let mut offset = 0;
                while offset < chars.len() {
                    let rest = &chars[offset..];
                    let mut n = 0i32;
                    let mut extent = SIZE::default();
                    GetTextExtentExPointW(
                        a.dc,
                        rest.as_ptr(),
                        rest.len() as i32,
                        limit,
                        &mut n,
                        null_mut(),
                        &mut extent,
                    );
                    let mut count = (n.max(1) as usize).min(rest.len());
                    if count < rest.len() && (0xd800..=0xdbff).contains(&rest[count - 1]) {
                        if count == 1 {
                            count += 1
                        } else {
                            count -= 1
                        }
                    }
                    GetTextExtentPoint32W(a.dc, rest.as_ptr(), count as i32, &mut extent);
                    lines.push((String::from_utf16_lossy(&rest[..count]), extent.cx));
                    width = width.max(extent.cx);
                    offset += count;
                    if pos.y + dy * (lines.len() as i32) >= b.bottom() {
                        break;
                    }
                }
            }
            SelectObject(a.dc, previous);
        }
        let height = dy * lines.len() as i32;
        (lines, r(pos.x, pos.y, width.min(limit).max(1), height))
    }
    pub fn text_bounds(&self, a: &Dib, b: R) -> R {
        self.text_lines(a, b).1.grow(4)
    }
    fn draw_text(&self, a: &mut Dib, b: R) {
        let t = self.style;
        let (lines, zone) = self.text_lines(a, b);
        if lines.is_empty() {
            return;
        }
        let height = zone.h / lines.len() as i32;
        let face = t.face(t.size);
        if t.bg {
            a.round(zone.grow(5).clip(b), 5., 0x12251f, 218)
        }
        unsafe {
            let saved = SaveDC(a.dc);
            IntersectClipRect(a.dc, b.x, b.y, b.right(), b.bottom());
            let flags = DT_SINGLELINE | DT_VCENTER | t.flags();
            for (i, (s, _)) in lines.iter().enumerate() {
                let z = r(zone.x, zone.y + i as i32 * height, zone.w + 2, height);
                if t.shadow {
                    a.shadow_text(z.by(1, 2), s, &face, flags)
                }
                a.text_font(z, s, &face, self.color, flags)
            }
            RestoreDC(a.dc, saved);
        }
    }
    pub fn shift(&mut self, dx: i32, dy: i32) {
        for pt in &mut self.points {
            *pt = pt.by(dx, dy)
        }
    }
}
