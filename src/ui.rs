//! Small, DPI-aware drawing primitives shared by the editor and the native panels.
use crate::{
    geom::*,
    prefs::{Prefs, FAMILIES},
    win::*,
    Res,
};
use tiny_skia::PathBuilder;

// These colours apply to the controls only. Saved images use paint::COLORS.
pub const EXECUTE: u32 = 0xff7226;
pub const DISPLAY: u32 = 0x252623;
pub const READING: u32 = 0xf9f8f1;
pub const LIVE: u32 = 0x6ddc85;

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub ink: u32,
    pub text: u32,
    pub muted: u32,
    pub quiet: u32,
    pub paper: u32,
    pub layer: u32,
    pub wash: u32,
    pub hover: u32,
    pub line: u32,
    pub edge: u32,
    pub key: u32,
    pub lip: u32,
    pub highlight: u32,
    pub accent: u32,
    pub pressed: u32,
    pub active: u32,
    pub on_active: u32,
    pub danger: u32,
    pub on: u32,
    pub focus: u32,
    pub running: u32,
    pub needle: u32,
    pub display: u32,
}
impl Colors {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                ink: 0xf6f5ed,
                text: 0xe6e6de,
                muted: 0xbfbfb8,
                quiet: 0xb1b2ac,
                paper: 0x272825,
                layer: 0x1b1c1a,
                wash: 0x333431,
                hover: 0x434440,
                line: 0x414340,
                edge: 0x60615c,
                key: 0x3b3c38,
                lip: 0x0f100f,
                highlight: 0x575853,
                accent: EXECUTE,
                pressed: 0xff9149,
                active: 0xf0efe7,
                on_active: 0x1b1c1a,
                danger: 0xff9890,
                on: 0x181814,
                focus: 0xff9c58,
                running: LIVE,
                needle: 0xb33e00,
                display: 0x171815,
            }
        } else {
            Self {
                ink: 0x191a18,
                text: 0x292b28,
                muted: 0x555751,
                quiet: 0x60615b,
                paper: 0xf5f4ee,
                layer: 0xe5e4dd,
                wash: 0xecebe5,
                hover: 0xd8d8d0,
                line: 0xd8d7ce,
                edge: 0xb9bab1,
                key: 0xfdfcf6,
                lip: 0xa2a299,
                highlight: 0xffffff,
                accent: EXECUTE,
                pressed: 0xff8b43,
                active: DISPLAY,
                on_active: READING,
                danger: 0xad281b,
                on: 0x181814,
                focus: 0xa33a00,
                running: 0x16743c,
                needle: EXECUTE,
                display: DISPLAY,
            }
        }
    }
}
pub const CENTER: u32 = DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
pub const LEFT: u32 = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
pub const RIGHT: u32 = DT_RIGHT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
#[derive(Clone, Copy, Debug)]
pub struct Scale(pub f32);
impl Scale {
    pub fn at(pos: P, w: i32, h: i32) -> Self {
        let a = workarea(pos);
        Self(
            (dpi_at(pos) as f32 / 96.)
                .min((a.w - 16).max(1) as f32 / w as f32)
                .min((a.h - 16).max(1) as f32 / h as f32)
                .max(0.4),
        )
    }
    pub fn n(self, x: i32) -> i32 {
        (x as f32 * self.0).round() as i32
    }
    pub fn b(self, b: R) -> R {
        r(
            self.n(b.x),
            self.n(b.y),
            self.n(b.right()) - self.n(b.x),
            self.n(b.bottom()) - self.n(b.y),
        )
    }
    pub fn pt(self, a: P) -> P {
        p(self.n(a.x), self.n(a.y))
    }
    pub fn logical(self, a: P) -> P {
        p(
            (a.x as f32 / self.0).floor() as i32,
            (a.y as f32 / self.0).floor() as i32,
        )
    }
    pub fn centered(self, pos: P, w: i32, h: i32) -> R {
        let mon = workarea(pos);
        r(
            mon.mid().x - self.n(w) / 2,
            mon.mid().y - self.n(h) / 2,
            self.n(w),
            self.n(h),
        )
        .fit(mon)
    }
}
pub fn centered(b: R, size: i32) -> R {
    r(b.x + (b.w - size) / 2, b.y + (b.h - size) / 2, size, size)
}
pub fn bgr(c: u32) -> u32 {
    (c & 255) << 16 | c & 0xff00 | (c >> 16) & 255
}
pub fn control_color(h: HWND, dc: HDC, field: HWND) -> LRESULT {
    unsafe {
        let c = Colors::new(GetWindowLongPtrW(h, GWLP_USERDATA) == 1);
        let value = if GetDlgCtrlID(field) == 120 {
            GetWindowLongPtrW(field, GWLP_USERDATA) as u32
        } else {
            0
        };
        let ink = if value & 0x1000000 != 0 {
            value & 0xffffff
        } else {
            c.ink
        };
        let paper = if value & 0x2000000 != 0 {
            0x172821
        } else if value != 0 {
            0xffffff
        } else {
            c.paper
        };
        SetTextColor(dc, bgr(ink));
        SetBkColor(dc, bgr(paper));
        SetDCBrushColor(dc, bgr(paper));
        GetStockObject(DC_BRUSH) as _
    }
}
pub fn dark(h: HWND, on: bool) {
    unsafe {
        SetWindowLongPtrW(h, GWLP_USERDATA, on as isize);
    }
}
pub fn round_window(h: HWND, b: R, radius: i32) {
    unsafe {
        let region = CreateRoundRectRgn(0, 0, b.w + 1, b.h + 1, radius * 2, radius * 2);
        if !region.is_null() && SetWindowRgn(h, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}
pub fn panel(class: &str, title: &str, b: R, radius: i32, top: bool) -> Res<Window> {
    let w = Window::new(
        class,
        title,
        b,
        WS_POPUP | WS_CLIPCHILDREN | WS_SYSMENU,
        if top {
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW
        } else {
            WS_EX_APPWINDOW
        },
    )?;
    round_window(w.0, b, radius);
    Ok(w)
}
pub fn drag(h: HWND) {
    unsafe {
        ReleaseCapture();
        SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
    }
}
pub fn show_panel(w: &Window, motion: bool) {
    unsafe {
        let mut enabled = 0i32;
        if motion
            && SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            ) != 0
            && enabled != 0
        {
            AnimateWindow(w.0, 90, AW_BLEND);
        }
    }
    w.show()
}
pub fn point_screen(h: HWND, q: P) -> P {
    unsafe {
        let mut z = POINT { x: q.x, y: q.y };
        ClientToScreen(h, &mut z);
        p(z.x, z.y)
    }
}
pub fn place_edit(h: HWND, b: R, shown: bool) {
    unsafe {
        if shown {
            SetWindowPos(
                h,
                null_mut(),
                b.x,
                b.y,
                b.w,
                b.h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            ShowWindow(h, SW_HIDE);
        }
    }
}
pub fn choose(h: HWND, labels: &[&str], idx: usize, at: P) -> Option<usize> {
    let labels: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}  {s}", if idx == i { "✓" } else { "　" }))
        .collect();
    let items: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, s)| (i + 1, s.as_str()))
        .collect();
    crate::dialog::menu(h, &items, point_screen(h, at)).checked_sub(1)
}
impl Dib {
    pub fn glyph(&mut self, b: R, name: &str, c: u32, stroke: f32) {
        let mut a = crate::vectors::path(name).iter().copied();
        let mut t = PathBuilder::new();
        let point = |a: &mut std::iter::Copied<std::slice::Iter<'_, i16>>| {
            let x = a.next().unwrap() as f32;
            let y = a.next().unwrap() as f32;
            (
                b.x as f32 + x * b.w as f32 / 3072.,
                b.y as f32 + y * b.h as f32 / 3072.,
            )
        };
        while let Some(op) = a.next() {
            match op {
                0 => {
                    let (x, y) = point(&mut a);
                    t.move_to(x, y)
                }
                1 => {
                    let (x, y) = point(&mut a);
                    t.line_to(x, y)
                }
                2 => {
                    let (x, y) = point(&mut a);
                    let (u, v) = point(&mut a);
                    let (i, j) = point(&mut a);
                    t.cubic_to(x, y, u, v, i, j)
                }
                3 => t.close(),
                _ => return,
            }
        }
        self.path(t.finish(), c, stroke.max(1.), 255)
    }
    pub fn logo(&self, b: R) {
        unsafe {
            let icon = LoadImageW(instance(), 1usize as _, IMAGE_ICON, b.w, b.h, LR_SHARED);
            DrawIconEx(self.dc, b.x, b.y, icon, b.w, b.h, 0, null_mut(), DI_NORMAL);
        }
    }
    pub fn surface(&mut self, b: R, k: f32, c: Colors) {
        let seam = (k * 0.7).round().max(1.) as i32;
        for i in (1..=6).rev() {
            let off = (i as f32 * k).round() as i32;
            self.round(
                b.by(0, (2. * k) as i32).grow(off),
                (7. + i as f32) * k,
                0x10110f,
                if i <= 2 { 22 } else { 8 },
            )
        }
        self.round(b, 7. * k, c.lip, 255);
        self.round(b.grow(-seam), 6. * k, c.paper, 255)
    }

    // The rim and lower lip stay inside the original rectangular hit target.
    pub fn round_key(&mut self, b: R, c: Colors, state: KeyState) {
        let unit = (b.h as f32 / 38.).round().max(1.) as i32;
        let face = centered(b, (b.w.min(b.h) - unit * 5).max(1));
        let (body, lip, light) = match state {
            KeyState::Plain => (c.key, c.lip, c.highlight),
            KeyState::Hover => (c.hover, c.ink, c.highlight),
            KeyState::Down => (c.active, c.active, c.active),
            KeyState::Execute(hot) => (if hot { c.pressed } else { c.accent }, 0xa3410c, 0xffa86b),
            KeyState::Disabled => {
                self.ellipse(face, c.wash, 0.);
                return;
            }
        };
        self.ellipse(face.by(0, unit), lip, 0.);
        self.ellipse(
            face,
            if state == KeyState::Hover {
                c.ink
            } else {
                c.edge
            },
            0.,
        );
        self.ellipse(face.grow(-unit), light, 0.);
        let mut cap = face.grow(-unit);
        cap.y += unit;
        cap.h -= unit;
        self.ellipse(cap, body, 0.);
    }

    pub fn text_width(&self, text: &str, font: &Font) -> i32 {
        let chars: Vec<_> = text.encode_utf16().collect();
        let mut extent = SIZE::default();
        unsafe {
            let old = SelectObject(self.dc, font.handle());
            GetTextExtentPoint32W(self.dc, chars.as_ptr(), chars.len() as i32, &mut extent);
            SelectObject(self.dc, old);
        }
        extent.cx
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    Plain,
    Hover,
    Down,
    Execute(bool),
    Disabled,
}
pub fn hit<A: Copy>(hits: &[(A, R)], q: P) -> Option<A> {
    // Controls are registered in paint order, including overlapping popups.
    for &(action, bounds) in hits.iter().rev() {
        if bounds.contains(q) {
            return Some(action);
        }
    }
    None
}
pub fn next_focus<A: Copy + Eq>(hits: &[(A, R)], selected: Option<A>, back: bool) -> Option<A> {
    let n = hits.len();
    if n == 0 {
        return None;
    }
    let old = hits.iter().position(|(id, _)| Some(*id) == selected);
    Some(
        hits[match (back, old) {
            (false, None) => 0,
            (true, None) => n - 1,
            (false, Some(i)) => (i + 1) % n,
            (true, Some(i)) => (i + n - 1) % n,
        }]
        .0,
    )
}
pub struct Ui<'a, A> {
    pub d: &'a mut Dib,
    pub k: Scale,
    pub cfg: &'a Prefs,
    pub c: Colors,
    pub mouse: P,
    pub focus: Option<A>,
    pub hits: Vec<(A, R)>,
}
impl<'a, A: Copy + Eq> Ui<'a, A> {
    pub fn new(d: &'a mut Dib, k: Scale, cfg: &'a Prefs, mouse: P, focus: Option<A>) -> Self {
        Self {
            d,
            k,
            cfg,
            c: Colors::new(cfg.dark()),
            mouse,
            focus,
            hits: vec![],
        }
    }
    pub fn rect(&mut self, b: R, c: u32) {
        self.d.rect(self.k.b(b), c, 0.)
    }
    pub fn round(&mut self, b: R, n: i32, c: u32) {
        self.d.round(self.k.b(b), n as f32 * self.k.0, c, 255)
    }
    pub fn border(&mut self, b: R, n: i32, col: u32, bg: u32) {
        let n = n.min(5);
        self.round(b, n, col);
        self.round(b.grow(-1), n - 1, bg)
    }
    pub fn icon(&mut self, b: R, name: &str, c: u32, size: i32) {
        self.d.glyph(
            self.k.b(centered(b, size)),
            name,
            c,
            self.k.0 * size as f32 * 0.077,
        )
    }
    fn font(&self, b: R, sz: i32, bold: bool) -> Font {
        let cfg = self.cfg;
        let px = (sz + cfg.size - 14).clamp(10, (b.h - 3).max(10));
        Font::styled(
            self.k.n(px),
            FAMILIES[cfg.font],
            if bold {
                cfg.weight.max(600)
            } else {
                cfg.weight
            },
            false,
            false,
        )
    }
    pub fn tx(&self, b: R, text: &str, sz: i32, c: u32, bold: bool, flags: u32) {
        self.d
            .text_font(self.k.b(b), text, &self.font(b, sz, bold), c, flags)
    }
    /// Keep short fixed labels (version strings, dialog titles) intact when the
    /// selected font's glyphs are wider than their allotted space.
    pub fn legend(&self, b: R, text: &str, sz: i32, color: u32, bold: bool) {
        let target = self.k.b(b);
        let mut size = sz;
        let mut font = self.font(b, size, bold);
        while size + self.cfg.size - 14 > sz.min(14)
            && self.d.text_width(text, &font) > target.w - 2
        {
            size -= 1;
            font = self.font(b, size, bold);
        }
        self.d.text_font(target, text, &font, color, LEFT)
    }
    pub fn reg(&mut self, id: A, b: R) -> bool {
        if b.y < self.k.logical(p(0, self.d.h)).y && b.bottom() > 0 {
            self.hits.push((id, b));
        }
        if self.focus == Some(id) {
            let r = self.k.b(b.grow(2));
            self.d.rect(r, self.c.focus, self.k.0 * 1.5)
        }
        b.contains(self.mouse) || self.focus == Some(id)
    }
    // Grip belongs to a draggable title strip. Keep it clear of status messages.
    pub fn grip(&mut self, mid: P) {
        for x in -5..=5 {
            for y in -1..=1 {
                self.d.dot(
                    self.k.pt(p(mid.x + x * 5, mid.y + y * 5)),
                    self.k.n(1).max(1),
                    self.c.edge,
                );
            }
        }
    }

    pub fn lamp(&mut self, mid: P, light: u32, ring: u32) {
        let m = self.k.pt(mid);
        self.d.dot(m, self.k.n(5), ring);
        self.d.dot(m, self.k.n(3).max(1), light);
    }

    // Keys have a top seam and a narrow foot. An inset option reverses the ink.
    pub fn key(&mut self, b: R, state: KeyState) -> u32 {
        let c = self.c;
        let (body, edge, foot, glint, text) = match state {
            KeyState::Down => {
                self.round(b, 4, c.active);
                return c.on_active;
            }
            KeyState::Plain => (c.key, c.edge, c.lip, c.highlight, c.text),
            KeyState::Hover => (c.hover, c.muted, c.muted, c.highlight, c.ink),
            KeyState::Execute(hot) => (
                if hot { c.pressed } else { c.accent },
                0xd35a11,
                0x9b400f,
                0xffac75,
                c.on,
            ),
            KeyState::Disabled => (c.wash, c.line, c.line, c.wash, c.quiet),
        };
        self.round(b, 5, foot);
        let mut top = b;
        top.h -= 1;
        self.round(top, 5, edge);
        let mut inset = top.grow(-1);
        self.round(inset, 4, glint);
        inset.y += 1;
        inset.h -= 1;
        self.round(inset, 3, body);
        text
    }

    pub fn button(&mut self, id: A, b: R, name: &str, text: &str, primary: bool) {
        let hot = self.reg(id, b);
        let ink = self.key(
            b,
            if primary {
                KeyState::Execute(hot)
            } else if hot {
                KeyState::Hover
            } else {
                KeyState::Plain
            },
        );
        if name.is_empty() {
            self.tx(b, text, 14, ink, true, CENTER)
        } else {
            let font = self.font(b, 14, primary);
            let width = self.d.text_width(text, &font);
            let indent = ((b.w - 24 - (width as f32 / self.k.0).ceil() as i32) / 2).max(4);
            self.icon(r(b.x + indent, b.y, 18, b.h), name, ink, 17);
            self.d.text_font(
                self.k.b(r(b.x + indent + 24, b.y, b.w - indent - 27, b.h)),
                text,
                &font,
                ink,
                LEFT,
            )
        }
    }
    pub fn ib(&mut self, id: A, b: R, name: &str, selected: bool) {
        let c = self.c;
        let hot = self.reg(id, b);
        if selected || hot {
            self.round(b, 4, if selected { c.active } else { c.hover })
        }
        let color = if name == "x" && hot {
            c.danger
        } else if selected {
            c.on_active
        } else {
            c.text
        };
        self.icon(b, name, color, 18)
    }
    pub fn toggle(&mut self, id: A, b: R, on: bool, enabled: bool) {
        let c = self.c;
        let hot = enabled && self.reg(id, b.grow(5));
        let track = if !enabled {
            c.line
        } else if on {
            if hot {
                c.pressed
            } else {
                c.accent
            }
        } else {
            DISPLAY
        };
        self.border(
            b,
            4,
            if hot {
                c.focus
            } else if !enabled {
                c.edge
            } else {
                0x333430
            },
            track,
        );
        let size = b.h - 4;
        let thumb = r(
            if on { b.right() - size - 2 } else { b.x + 2 },
            b.y + 2,
            size,
            size,
        );
        self.round(thumb.by(0, 1), 3, if enabled { 0x777872 } else { c.edge });
        self.round(thumb, 3, if enabled { 0xfdfcf5 } else { c.paper });
        let m = thumb.mid();
        for dx in [-2, 1] {
            self.rect(
                r(m.x + dx, m.y - 4, 1, 8),
                if enabled { 0xb9bab2 } else { c.line },
            );
        }
        if enabled {
            if on {
                self.rect(r(b.x + (b.w - b.h) / 2, m.y - 4, 2, 8), c.on);
            } else {
                self.d.ellipse(
                    self.k.b(r(b.right() - (b.w - b.h) / 2 - 4, m.y - 3, 6, 6)),
                    READING,
                    (1.3 * self.k.0).max(1.),
                );
            }
        }
    }
    pub fn swatch(&mut self, id: A, b: R, idx: usize, chosen: bool) {
        let c = self.c;
        let hot = self.reg(id, b);
        let col = crate::paint::COLORS[idx];
        let m = self.k.pt(b.mid());
        if chosen || hot {
            self.d
                .dot(m, self.k.n(13), if chosen { c.ink } else { c.edge });
            self.d.dot(m, self.k.n(11), c.paper)
        }
        if idx == 7 {
            self.d.dot(m, self.k.n(10), c.edge)
        }
        self.d.dot(m, self.k.n(9), col);
        if chosen {
            self.icon(
                b,
                "check",
                if matches!(idx, 1..=3 | 7) {
                    0x171816
                } else {
                    0xffffff
                },
                13,
            )
        }
    }
    pub fn slider(&mut self, id: A, b: R, frac: f32) {
        let c = self.c;
        let hot = self.reg(id, b);
        let w = (b.w as f32 * frac.clamp(0., 1.)).round() as i32;
        let y = b.mid().y;
        let ticks = if b.w >= 110 { 10 } else { 4 };
        for i in 0..=ticks {
            let h = if (2 * i) % ticks == 0 { 5 } else { 3 };
            self.rect(
                r(b.x + (b.w * i + ticks / 2) / ticks, y - 5 - h, 1, h),
                c.quiet,
            );
        }
        self.round(r(b.x, y - 2, b.w, 4), 2, c.edge);
        self.round(r(b.x, y - 2, b.w, 2), 1, c.lip);
        let knob = r(b.x + w - 8, y - 10, 16, 20);
        if hot {
            self.round(knob.grow(1), 4, c.focus)
        }
        self.border(knob, 3, c.ink, c.active);
        self.rect(r(knob.mid().x - 1, y - 6, 2, 12), c.needle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: u32, b: u32) -> f64 {
        let luminance = |rgb: u32| {
            let linear = |offset: u32| {
                let channel = ((rgb >> offset) & 255) as f64 / 255.;
                if channel <= 0.04045 {
                    channel / 12.92
                } else {
                    ((channel + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0) + 0.05
        };
        let (x, y) = (luminance(a), luminance(b));
        x.max(y) / x.min(y)
    }

    #[test]
    fn text_and_status_contrast_on_both_finishes() {
        for dark in [false, true] {
            let c = Colors::new(dark);
            for (fg, bg) in [
                (c.text, c.paper),
                (c.muted, c.paper),
                (c.quiet, c.layer),
                (c.muted, c.layer),
                (c.quiet, c.paper),
                (c.text, c.key),
                (c.ink, c.hover),
                (c.danger, c.paper),
                (c.danger, c.hover),
                (c.on, c.accent),
                (c.on, c.pressed),
                (c.on_active, c.active),
                (READING, c.display),
                (0xc9cbc1, c.display),
            ] {
                assert!(contrast(fg, bg) >= 4.5, "{fg:06x} over {bg:06x}");
            }
            for (fg, bg) in [
                (c.needle, c.active),
                (c.focus, c.layer),
                (c.focus, c.paper),
                (c.running, c.layer),
                (LIVE, c.display),
            ] {
                assert!(contrast(fg, bg) >= 3., "{fg:06x} over {bg:06x}");
            }
        }
    }

    #[test]
    fn switch_and_key_targets_survive_scaling_and_theme_changes() {
        let b = r(10, 14, 40, 22);
        let key = r(72, 8, 120, 36);
        for scale in [1., 1.25, 1.5, 2.] {
            let k = Scale(scale);
            let mut d = Dib::new(k.n(200), k.n(56)).unwrap();
            for theme in 0..=1 {
                let cfg = Prefs {
                    theme,
                    ..Prefs::default()
                };
                let mut u = Ui::new(&mut d, k, &cfg, p(-1, -1), Some(2));
                u.rect(r(0, 0, 200, 56), u.c.paper);
                u.toggle(1, b, theme == 0, true);
                u.button(2, key, "check", "完成", true);
                assert_eq!(u.hits, [(1, b.grow(5)), (2, key)]);
                assert_eq!(hit(&u.hits, p(b.x - 4, b.y)), Some(1));
                assert_eq!(next_focus(&u.hits, Some(2), false), Some(1));
                u.hits.clear();
                u.toggle(1, b, false, false);
                assert!(u.hits.is_empty());
            }
        }
    }
}
