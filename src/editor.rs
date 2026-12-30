use crate::{
    geom::*,
    layout::*,
    paint::{Tool::*, *},
    prefs::{self, Prefs},
    ui::{self, Colors, Scale},
    win::*,
    Frame, Res,
};

#[derive(Debug, Clone, Copy)]
enum Drag {
    New(P),
    Move(P, R),
    Resize(usize, R),
    Draw,
    ShiftMark(P, usize),
    ResizeMark(usize, usize, R),
    ArrowEnd(usize, usize),
}
struct Input {
    // Destroy the edit control before releasing the font it borrows.
    control: Window,
    _font: Font,
    restore: Option<(usize, Mark)>,
    pos: P,
}
pub struct Editor {
    pub base: Dib,
    dim: Dib,
    pub canvas: Dib,
    windows: Vec<R>,
    pub desktop: R,
    pub view: R,
    pub pos: P,
    pub sel: Option<R>,
    hover: R,
    drag: Option<Drag>,
    pub tool: Option<Tool>,
    pub cfg: Prefs,
    pub colors: Colors,
    filled: bool,
    cover: bool,
    force_copy: bool,
    color: u32,
    weight: i32,
    face: usize,
    pub marks: Vec<Mark>,
    redo: Vec<Mark>,
    focus: Option<usize>,
    edit: Option<Input>,
    pub dpi: u32,
    pub client: Option<String>,
    pub tip: Option<String>,
    pending_pin: Option<(Frame, P)>,
    pin_on_select: bool,
}
impl Editor {
    pub fn new(
        base: Dib,
        desktop: R,
        windows: Vec<R>,
        pos: P,
        client: Option<String>,
    ) -> Res<Self> {
        let cfg = Prefs::load();
        let colors = Colors::new(cfg.dark());
        let brightness = ((100 - cfg.dim) * 255 / 100) as u16;
        let view = base.area();
        let mut dim = Dib::new(view.w, view.h)?;
        dim.blit(&base, view);
        for px in dim.pixels().as_chunks_mut::<4>().0 {
            for c in &mut px[..3] {
                *c = (*c as u16 * brightness / 255) as u8
            }
        }
        let canvas = Dib::new(view.w, view.h)?;
        let mut out = Self {
            base,
            dim,
            canvas,
            desktop,
            view,
            windows,
            pos,
            sel: None,
            hover: view,
            drag: None,
            tool: None,
            color: COLORS[cfg.color],
            weight: [1, 3, 6][cfg.line],
            colors,
            cfg,
            filled: false,
            cover: false,
            force_copy: false,
            face: 0,
            marks: vec![],
            redo: vec![],
            focus: None,
            edit: None,
            dpi: 96,
            client,
            tip: None,
            pending_pin: None,
            pin_on_select: false,
        };
        out.hover = out.snap(pos);
        Ok(out)
    }
    fn snap(&self, q: P) -> R {
        self.windows
            .iter()
            .find(|b| b.contains(q))
            .copied()
            .unwrap_or(self.view)
    }
    fn set_monitor(&mut self, q: P) {
        let real = q.by(self.desktop.x, self.desktop.y);
        if !self.view.contains(q) {
            self.dpi = dpi_at(real) as u32
        }
        self.view = monitor(q.by(self.desktop.x, self.desktop.y))
            .by(-self.desktop.x, -self.desktop.y)
            .clip(self.base.area());
        if self.view.w < 300 || self.view.h < 150 {
            self.view = self.base.area()
        }
    }
    pub fn layout(&self) -> Layout {
        Layout::new(
            self.sel.unwrap_or(self.hover),
            self.view,
            self.tool,
            self.dpi,
        )
    }
    fn add(&mut self, m: Mark) {
        self.redo.clear();
        self.marks.push(m);
        self.focus = Some(self.marks.len() - 1)
    }
    fn undo(&mut self) {
        if let Some(m) = self.marks.pop() {
            self.redo.push(m)
        }
        self.focus = None
    }
    fn redo(&mut self) {
        if let Some(m) = self.redo.pop() {
            self.marks.push(m)
        }
        self.focus = None
    }
    fn mark(&self, tool: Tool, pt: P) -> Mark {
        Mark {
            tool,
            points: vec![pt],
            color: self.color,
            weight: self.weight,
            face: self.face,
            text: if tool == Mosaic && self.cover {
                "redact".into()
            } else {
                String::new()
            },
            style: self.cfg.text,
            filled: self.filled,
        }
    }
    fn refresh_input(&mut self) {
        let Some(field) = &mut self.edit else { return };
        let style = self.cfg.text;
        let px = style.size;
        let face = style.face(px);
        let h = field.control.0;
        let dark = style.bg || matches!(self.color, 0xffffff | 0xffda36);
        let width = (340 * self.dpi / 96) as i32;
        let b = r(
            field.pos.x,
            field.pos.y,
            width.min((self.sel.unwrap().right() - field.pos.x + 8).max(110)),
            px * 3 + 12,
        )
        .fit(self.view);
        unsafe {
            SetWindowLongPtrW(
                h,
                GWLP_USERDATA,
                (self.color | 0x1000000 | if dark { 0x2000000 } else { 0 }) as isize,
            );
            let current = GetWindowLongPtrW(h, GWL_STYLE);
            SetWindowLongPtrW(h, GWL_STYLE, (current & !3) | (style.align as isize));
            SetWindowPos(
                h,
                null_mut(),
                b.x,
                b.y,
                b.w,
                b.h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            SendMessageW(h, WM_SETFONT, face.handle() as usize, 1);
            SetFocus(h);
            InvalidateRect(h, null(), 1);
        }
        field._font = face;
    }
    fn begin_text(&mut self, h: HWND, pos: P, value: &str) {
        let px = self.cfg.text.size;
        let font = self.cfg.text.face(px);
        let b = r(pos.x, pos.y, (340 * self.dpi / 96) as i32, px * 3 + 8).fit(self.view);
        let input = child(
            h,
            "EDIT",
            value,
            b,
            WS_BORDER | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            120,
            font.handle(),
        );
        unsafe {
            SendMessageW(input, 0xc5, 4096, 0);
            SendMessageW(input, 0xb1, 0, -1);
            SetFocus(input);
        }
        self.edit = Some(Input {
            control: Window(input),
            _font: font,
            restore: None,
            pos,
        });
        self.refresh_input();
    }
    fn finish_text(&mut self, h: HWND, accept: bool) {
        if let Some(mut input) = self.edit.take() {
            let old = input.restore.take();
            let s = read_edit(input.control.0);
            let pos = input.pos;
            drop(input);
            unsafe {
                SetFocus(h);
            }
            if accept && !s.trim().is_empty() {
                let mut mark = self.mark(Text, pos);
                mark.text = s;
                if let Some((idx, _)) = old {
                    self.marks.insert(idx.min(self.marks.len()), mark);
                    self.redo.clear()
                } else {
                    self.add(mark)
                }
            } else if let Some((idx, mark)) = old {
                self.marks.insert(idx.min(self.marks.len()), mark)
            }
        }
    }
    fn paint_marks(&mut self, b: R) {
        self.canvas.blit(&self.base, b);
        for mark in &self.marks {
            mark.paint(&mut self.canvas, b);
        }
    }
    pub fn export(&mut self) -> Res<Frame> {
        let b = self.sel.ok_or("请先框选")?;
        self.paint_marks(b);
        self.canvas.extract(b)
    }
    pub fn render(&mut self) {
        let b = self.sel.unwrap_or(self.hover);
        let all = self.base.area();
        self.paint_marks(b);
        for side in [
            r(0, 0, all.w, b.y),
            r(0, b.bottom(), all.w, all.h - b.bottom()),
            r(0, b.y, b.x, b.h),
            r(b.right(), b.y, all.w - b.right(), b.h),
        ] {
            if side.w > 0 && side.h > 0 {
                self.canvas.blit(&self.dim, side)
            }
        }
        let active = self.drag.is_none();
        let scale = self.dpi as f32 / 96.;
        self.canvas.rect(b.grow(1), ui::DISPLAY, 1.65 * scale + 1.);
        self.canvas.rect(b.grow(1), ui::EXECUTE, 1.65 * scale);
        if self.sel.is_some() && active {
            if self.cfg.handles {
                for a in b.handles() {
                    let side = (4. * scale).round() as i32;
                    let z = r(a.x - side, a.y - side, side * 2 + 1, side * 2 + 1);
                    self.canvas.round(z.grow(1), 2. * scale, ui::DISPLAY, 255);
                    self.canvas.round(z, 1.5 * scale, ui::EXECUTE, 255);
                    self.canvas.round(
                        z.grow(-(1.5 * scale).round() as i32),
                        1. * scale,
                        WHITE,
                        255,
                    );
                }
            }
            if let Some((_, zone, c)) = self.focus_zone() {
                for a in zone.handles() {
                    if b.contains(a) {
                        self.canvas.dot(a, 4, c);
                        self.canvas.dot(a, 2, WHITE)
                    }
                }
            }
            if let Some(mark) = self
                .focus
                .and_then(|id| self.marks.get(id))
                .filter(|m| m.tool == Arrow)
            {
                for &a in &mark.points {
                    if b.contains(a) {
                        self.canvas.dot(a, 5, mark.color);
                        self.canvas.dot(a, 3, WHITE)
                    }
                }
            }
        }
        let dims = format!("{} × {} px", b.w, b.h);
        let k = Scale(scale);
        let sz = self.cfg.size - 1;
        let digits = Font::styled(k.n(sz + 1), "Consolas", 600, false, false);
        let width = self.canvas.text_width(&dims, &digits) + k.n(34);
        let yy = if b.y - k.n(36) >= self.view.y {
            b.y - k.n(36)
        } else {
            b.y + k.n(9)
        };
        let label = r(b.x, yy, width, k.n(28)).fit(self.view);
        self.canvas.round(label, 3. * scale, ui::DISPLAY, 251);
        self.canvas.rect(
            r(label.x + k.n(10), label.mid().y - k.n(5), k.n(3), k.n(10)),
            ui::EXECUTE,
            0.,
        );
        self.canvas.text_font(
            r(label.x + k.n(20), label.y, label.w - k.n(30), label.h),
            &dims,
            &digits,
            ui::READING,
            ui::CENTER,
        );
        if self.sel.is_some() && active {
            self.draw_bar();
        } else if matches!(
            self.drag,
            None | Some(Drag::New(_)) | Some(Drag::Resize(..))
        ) {
            self.magnify();
        }
        if let Some(text) = self.tip.as_ref().or(self.client.as_ref()) {
            let size = |x: i32| (x as f32 * scale).round() as i32;
            let label = r(
                self.view.mid().x - size(260),
                self.view.y + size(39),
                size(520),
                size(34),
            )
            .fit(self.view);
            self.canvas.round(label, 4. * scale, ui::DISPLAY, 243);
            self.canvas.label(label, text, size(15), WHITE);
        }
    }
    fn magnify(&mut self) {
        if !self.cfg.lens {
            return;
        }
        let q = self.pos.within(self.base.area());
        let v = self.view;
        let size = |x: i32| (x * self.dpi as i32 + 48) / 96;
        let k = size(7);
        let n = k * 19;
        let mut panel = r(
            q.x + size(21),
            q.y + size(23),
            n + size(10),
            n + size(if self.cfg.coords { 64 } else { 10 }),
        );
        if panel.right() > v.right() {
            panel.x = q.x - panel.w - 23
        }
        if panel.bottom() > v.bottom() {
            panel.y = q.y - panel.h - 23
        }
        panel = panel.fit(v);
        let to = r(panel.x + size(5), panel.y + size(5), n, n);
        let from = r(q.x - 9, q.y - 9, 19, 19);
        for i in 1..=5 {
            self.canvas
                .round(panel.by(0, 2).grow(i), size(8) as f32 + i as f32, 0, 8)
        }
        self.canvas.round(panel, size(5) as f32, ui::DISPLAY, 250);
        self.canvas.rect(to.grow(1), 0x999a94, 1.);
        self.canvas.stretch(&self.base, from, to, false);
        for cross in [r(to.x + 9 * k, to.y, k, n), r(to.x, to.y + 9 * k, n, k)] {
            self.canvas.rect(cross, ui::DISPLAY, size(2) as f32);
            self.canvas.rect(cross, ui::EXECUTE, size(1) as f32);
        }
        if !self.cfg.coords {
            return;
        }
        let i = ((q.y * self.base.w + q.x) * 4) as usize;
        let px = &self.base.pixels()[i..i + 3];
        let (x, y) = (q.x + self.desktop.x, q.y + self.desktop.y);
        self.canvas.label(
            r(panel.x, to.bottom() + size(5), panel.w, size(22)),
            &format!("({x}, {y})"),
            size(13),
            WHITE,
        );
        self.canvas.label(
            r(panel.x, to.bottom() + size(27), panel.w, size(22)),
            &format!("RGB: {},{},{}", px[2], px[1], px[0]),
            size(12),
            WHITE,
        );
    }
    fn draw_bar(&mut self) {
        let layout = self.layout();
        let k = Scale(layout.scale());
        let c = self.colors;
        let a = &mut self.canvas;
        a.surface(layout.bar, k.0, c);
        for &z in &layout.dividers {
            a.rect(z, c.edge, 0.)
        }
        for &(t, b) in &layout.buttons {
            let off = (t == Undo && self.marks.is_empty()) || (t == Redo && self.redo.is_empty());
            t.draw(a, b, self.tool == Some(t), b.contains(self.pos), off, c)
        }
        let mut help = None;
        if let (Some(pl), Some(t)) = (layout.palette, self.tool) {
            a.surface(pl, k.0, c);
            if let Some((_, b)) = layout.buttons.iter().find(|(v, _)| *v == t) {
                let x = b.mid().x.clamp(pl.x + k.n(13), pl.right() - k.n(13));
                let (y, off) = if pl.y > layout.bar.y {
                    (pl.y + 1, -k.n(7))
                } else {
                    (pl.bottom() - 1, k.n(7))
                };
                a.line(
                    &[p(x - k.n(7), y), p(x, y + off), p(x + k.n(7), y)],
                    c.paper,
                    0.,
                )
            }
            let divider = |a: &mut Dib, x, y, h| {
                a.rect(
                    r(pl.x + k.n(x), pl.y + k.n(y), k.n(1).max(1), k.n(h)),
                    c.line,
                    0.,
                )
            };
            if t == Text {
                divider(a, 211, 14, 20);
                divider(a, 253, 58, 20);
                a.rect(
                    r(
                        pl.x + k.n(10),
                        pl.y + k.n(46),
                        pl.w - k.n(20),
                        k.n(1).max(1),
                    ),
                    c.line,
                    0.,
                );
            } else if t != Face {
                divider(a, 110, 14, 20);
                if matches!(t, Box | Oval) {
                    divider(a, 361, 14, 20)
                }
            }
            let ts = self.cfg.text;
            for (i, &b) in layout.opts.iter().enumerate() {
                let hot = b.contains(self.pos);
                let m = b.mid();
                let fill = |a: &mut Dib, on: bool| {
                    if on || hot {
                        a.round(
                            b.grow(-1),
                            3. * k.0,
                            if on { c.active } else { c.hover },
                            255,
                        )
                    }
                };
                let mut glyph = |a: &mut Dib, icon: &str, on: bool, tip: &str| {
                    fill(a, on);
                    if hot {
                        help = Some((b, tip.to_owned()))
                    }
                    a.glyph(
                        ui::centered(b, k.n(18)),
                        icon,
                        if on { c.on_active } else { c.text },
                        k.0 * 1.6,
                    )
                };
                if t == Face {
                    fill(a, i == self.face);
                    a.face(m, k.n(12), i)
                } else if t == Text && i < 2 {
                    let value = if i == 0 {
                        prefs::FONT_NAMES[ts.font].to_owned()
                    } else {
                        ts.size.to_string()
                    };
                    a.round(b, k.0 * 3., if hot { c.accent } else { c.edge }, 255);
                    a.round(b.grow(-1), k.0 * 3., c.paper, 255);
                    let field = r(b.x + k.n(8), b.y, b.w - k.n(28), b.h);
                    a.text_font(
                        field,
                        &value,
                        &Font::styled(k.n(13), prefs::FAMILIES[self.cfg.font], 400, false, false),
                        c.ink,
                        ui::LEFT,
                    );
                    a.glyph(
                        r(b.right() - k.n(19), m.y - k.n(7), k.n(14), k.n(14)),
                        "chevron-down",
                        c.muted,
                        k.0 * 1.25,
                    );
                } else if t == Text && i < 6 {
                    let (icon, yes, label) = [
                        ("bold", ts.weight >= 600, "粗体"),
                        ("italic", ts.italic, "斜体"),
                        ("underline", ts.underline, "下划线"),
                        ("paint-bucket", ts.bg, "文字底色"),
                    ][i - 2];
                    glyph(a, icon, yes, label)
                } else if t == Text && i >= 14 {
                    glyph(
                        a,
                        ["align-left", "align-center", "align-right"][i - 14],
                        ts.align == i - 14,
                        ["左对齐", "居中", "右对齐"][i - 14],
                    )
                } else if i < 3 {
                    let chosen = [1, 3, 6][i] == self.weight;
                    fill(a, chosen);
                    a.dot(
                        m,
                        k.n([3, 5, 7][i]).max(1),
                        if chosen { c.on_active } else { c.muted },
                    );
                    if hot {
                        help = Some((b, ["细", "中", "粗"][i].into()))
                    }
                } else if t == Mosaic {
                    let on = self.cover == (i == 4);
                    fill(a, on);
                    a.text_font(
                        b,
                        if i == 3 { "马赛克" } else { "完全盖住" },
                        &Font::styled(
                            k.n(13),
                            prefs::FAMILIES[self.cfg.font],
                            if on { 600 } else { 400 },
                            false,
                            false,
                        ),
                        if on { c.on_active } else { c.text },
                        ui::CENTER,
                    )
                } else if t != Text && i == 11 {
                    glyph(a, "paint-bucket", self.filled, "填充形状")
                } else {
                    let index = i - if t == Text { 6 } else { 3 };
                    let color = COLORS[index];
                    let on = color == self.color;
                    if on || hot {
                        a.dot(m, k.n(13), if on { c.ink } else { c.edge });
                        a.dot(m, k.n(11), c.paper)
                    }
                    if color == WHITE {
                        a.dot(m, k.n(10), c.edge)
                    }
                    a.dot(m, k.n(9), color);
                    if on {
                        a.glyph(
                            ui::centered(b, k.n(13)),
                            "check",
                            if matches!(index, 1..=3 | 7) {
                                0x171816
                            } else {
                                WHITE
                            },
                            k.0 * 1.55,
                        )
                    }
                    if hot {
                        help = Some((
                            b,
                            [
                                "珊瑚红",
                                "橘黄",
                                "柠黄",
                                "青绿",
                                "湖蓝",
                                "紫罗兰",
                                "墨黑",
                                "雪白",
                            ][index]
                                .into(),
                        ))
                    }
                }
            }
        }
        if let Some(t) = layout.hit(self.pos) {
            let b = layout.buttons.iter().find(|(v, _)| *v == t).unwrap().1;
            let label = match t {
                Done if self.client.is_some() => "确认交给 MCP".to_owned(),
                Pin | Scroll | Ocr => format!(
                    "{}  {}",
                    t.name(),
                    self.cfg.keys[match t {
                        Pin => 1,
                        Scroll => 2,
                        _ => 3,
                    }]
                ),
                _ => t.name().to_owned(),
            };
            help = Some((b, label))
        }
        if let Some((b, s)) = help {
            let size = self.cfg.size - 1;
            let w = k.n(24
                + s.chars()
                    .map(|c| {
                        if c.is_ascii() {
                            (size + 3) / 2
                        } else {
                            size + 1
                        }
                    })
                    .sum::<i32>());
            let h = k.n(size + 16);
            let source = layout
                .palette
                .filter(|z| z.contains(b.mid()))
                .unwrap_or(layout.bar);
            let above = source.y - h - k.n(7);
            let over = source.y >= layout.bar.y && source != layout.bar
                || layout.palette.is_some_and(|z| z.y < source.y);
            let y = if above < self.view.y || over {
                source.bottom() + k.n(7)
            } else {
                above
            };
            let z = r(b.mid().x - w / 2, y, w, h).fit(self.view);
            a.round(z, k.0 * 3., ui::DISPLAY, 249);
            a.text_font(
                z,
                &s,
                &Font::styled(
                    k.n(size),
                    prefs::FAMILIES[self.cfg.font],
                    self.cfg.weight,
                    false,
                    false,
                ),
                WHITE,
                ui::CENTER,
            )
        }
    }
    fn select_option(&mut self, h: HWND, i: usize, z: R) {
        let at = p(z.x, z.bottom());
        let ts = &mut self.cfg.text;
        match self.tool {
            Some(Face) => self.face = i,
            Some(Text) => match i {
                0 => {
                    if let Some(j) = ui::choose(h, &prefs::FONT_NAMES, ts.font, at) {
                        ts.font = j
                    }
                }
                1 => {
                    let names = prefs::SIZES.map(|n| n.to_string());
                    let list = names.iter().map(String::as_str).collect::<Vec<_>>();
                    if let Some(j) = ui::choose(
                        h,
                        &list,
                        prefs::SIZES.iter().position(|n| *n == ts.size).unwrap_or(6),
                        at,
                    ) {
                        ts.size = prefs::SIZES[j]
                    }
                }
                2 => ts.weight = if ts.weight >= 600 { 400 } else { 700 },
                3 => ts.italic = !ts.italic,
                4 => ts.underline = !ts.underline,
                5 => ts.bg = !ts.bg,
                6..=13 => self.color = COLORS[i - 6],
                _ => ts.align = i - 14,
            },
            _ if i < 3 => self.weight = [1, 3, 6][i],
            Some(Mosaic) => self.cover = i == 4,
            _ if i == 11 => self.filled = !self.filled,
            _ => self.color = COLORS[i - 3],
        }
    }
    fn focus_zone(&self) -> Option<(usize, R, u32)> {
        let i = self.focus?;
        let m = self.marks.get(i)?;
        if !matches!(m.tool, Box | Oval) {
            return None;
        }
        Some((i, R::between(m.points[0], *m.points.last()?), m.color))
    }
    fn shape_at(&self, q: P) -> Option<Drag> {
        let radius = (6 * self.dpi / 96) as i32;
        for (i, m) in self.marks.iter().enumerate().rev() {
            let a = m.points[0];
            let b = *m.points.last()?;
            match m.tool {
                Box | Oval => {
                    let zone = R::between(a, b);
                    if self.focus == Some(i) {
                        if let Some(j) = q.nearest(zone.handles(), radius) {
                            return Some(Drag::ResizeMark(i, j, zone));
                        }
                    }
                    let hit = if m.filled && zone.contains(q) && m.tool == Box {
                        true
                    } else if m.tool == Box {
                        zone.grow(radius).contains(q) && !zone.grow(-radius).contains(q)
                    } else {
                        let u = 2. * (q.x - zone.mid().x) as f32 / zone.w as f32;
                        let v = 2. * (q.y - zone.mid().y) as f32 / zone.h as f32;
                        m.filled && u.hypot(v) <= 1.
                            || (u.hypot(v) - 1.).abs() * (zone.w.min(zone.h) as f32)
                                < 2. * radius as f32
                    };
                    if hit {
                        return Some(Drag::ShiftMark(q, i));
                    }
                }
                Arrow => {
                    if let Some(end) = q.nearest([a, b], radius) {
                        return Some(Drag::ArrowEnd(
                            i,
                            if end == 0 { 0 } else { m.points.len() - 1 },
                        ));
                    }
                    if q.touches_segment(a, b, radius) {
                        return Some(Drag::ShiftMark(q, i));
                    }
                }
                Face if (q.x - a.x).abs().max((q.y - a.y).abs()) <= 13 + m.weight * 3 => {
                    return Some(Drag::ShiftMark(q, i))
                }
                _ => {}
            }
        }
        None
    }
    fn text_at(&self, q: P) -> Option<usize> {
        let sel = self.sel?;
        self.marks
            .iter()
            .rposition(|m| m.tool == Text && m.text_bounds(&self.canvas, sel).contains(q))
    }
    fn motion(&mut self, q: P) {
        let q = q.within(self.base.area());
        self.pos = q;
        if let Some(drag) = self.drag {
            match drag {
                Drag::New(start) => {
                    if start.far(q) || self.sel.is_some() {
                        self.sel = Some(R::between(start, q));
                        self.set_monitor(q)
                    }
                }
                Drag::Move(pt, orig) => {
                    let cur = self.sel.unwrap();
                    let area = orig.by(q.x - pt.x, q.y - pt.y).fit(self.base.area());
                    self.sel = Some(area);
                    self.set_monitor(q);
                    for m in self.marks.iter_mut().chain(self.redo.iter_mut()) {
                        m.shift(area.x - cur.x, area.y - cur.y)
                    }
                }
                Drag::Resize(i, b) => self.sel = Some(b.resize(i, q)),
                Drag::Draw => {
                    let m = self.marks.last_mut().unwrap();
                    let end = q.within(self.sel.unwrap());
                    if m.tool == Pen || m.tool == Mosaic && m.text != "redact" {
                        if m.points.last() != Some(&end) {
                            m.points.push(end)
                        }
                    } else if m.points.len() == 1 {
                        m.points.push(end)
                    } else {
                        m.points[1] = end
                    }
                }
                Drag::ShiftMark(start, i) => {
                    let pt = q.within(self.sel.unwrap());
                    self.marks[i].shift(pt.x - start.x, pt.y - start.y);
                    self.drag = Some(Drag::ShiftMark(pt, i));
                }
                Drag::ResizeMark(i, j, b) => {
                    let rect = b.resize(j, q.within(self.sel.unwrap()));
                    self.marks[i].points =
                        vec![p(rect.x, rect.y), p(rect.right() - 1, rect.bottom() - 1)];
                }
                Drag::ArrowEnd(i, j) => self.marks[i].points[j] = q.within(self.sel.unwrap()),
            }
        } else if self.sel.is_none() {
            self.set_monitor(q);
            self.hover = self.snap(q)
        }
    }
    fn cursor(&self) {
        let Some(b) = self.sel else {
            pointer(IDC_CROSS);
            return;
        };
        let q = self.pos;
        let which = if self.layout().over(q) {
            IDC_HAND
        } else if let Some(i) = b
            .handle_at(q)
            .or_else(|| self.focus_zone().and_then(|(_, zone, _)| zone.handle_at(q)))
        {
            [IDC_SIZENWSE, IDC_SIZENS, IDC_SIZENESW, IDC_SIZEWE][i % 4]
        } else if b.contains(q) && (self.tool.is_none() || self.shape_at(q).is_some()) {
            IDC_SIZEALL
        } else if b.contains(q) && self.tool == Some(Text) {
            IDC_IBEAM
        } else {
            IDC_CROSS
        };
        pointer(which);
    }
    pub(crate) fn press(&mut self, h: HWND, q: P) -> Option<Tool> {
        self.tip = None;
        if self.edit.is_some() {
            let layout = self.layout();
            if let Some(i) = layout.opts.iter().position(|z| z.contains(q)) {
                self.select_option(h, i, layout.opts[i]);
                self.refresh_input();
                return None;
            }
        }
        self.finish_text(h, true);
        self.motion(q);
        if let Some(b) = self.sel {
            let ui = self.layout();
            if let Some(t) = ui.hit(q) {
                return Some(t);
            }
            if ui.over(q) {
                if let Some(i) = ui.opts.iter().position(|opt| opt.contains(q)) {
                    self.select_option(h, i, ui.opts[i]);
                }
                return None;
            }
            if let Some(i) = b.handle_at(q) {
                self.drag = Some(Drag::Resize(i, b))
            } else if b.contains(q) {
                if let Some(hit) = self.shape_at(q).filter(|_| self.tool != Some(Mosaic)) {
                    self.focus = match hit {
                        Drag::ResizeMark(i, _, _)
                        | Drag::ShiftMark(_, i)
                        | Drag::ArrowEnd(i, _) => Some(i),
                        _ => None,
                    };
                    self.drag = Some(hit);
                    return None;
                }
                self.focus = None;
                match self.tool {
                    Some(Text) => {
                        if let Some(i) = self.text_at(q) {
                            self.drag = Some(Drag::ShiftMark(q, i))
                        } else {
                            self.begin_text(h, q, "")
                        }
                    }
                    Some(Face) => self.add(self.mark(Face, q)),
                    Some(t) => {
                        self.add(self.mark(t, q));
                        self.drag = Some(Drag::Draw)
                    }
                    None => self.drag = Some(Drag::Move(q, b)),
                }
            } else {
                self.reset();
                self.drag = Some(Drag::New(q));
                self.hover = self.snap(q)
            }
        } else {
            self.drag = Some(Drag::New(q))
        }
        None
    }
    pub(crate) fn release(&mut self, q: P) {
        self.motion(q);
        if let Some(Drag::New(_)) = self.drag {
            if self.sel.is_none() {
                self.sel = Some(self.hover)
            }
        }
        self.drag = None;
    }
    fn reset(&mut self) {
        self.sel = None;
        self.focus = None;
        self.drag = None;
        self.marks.clear();
        self.redo.clear();
        if !self.cfg.repeat {
            self.tool = None;
        }
        self.tip = None;
        self.hover = self.snap(self.pos)
    }
    fn key(&mut self, key: u16) -> Option<Tool> {
        let ctrl = down(VK_CONTROL);
        if key == VK_ESCAPE {
            return Some(Cancel);
        }
        if self.drag.is_some() {
            return None;
        }
        if ctrl && key == VK_A {
            self.sel = Some(self.view);
            self.tool = None;
            return None;
        }
        if self.sel.is_none() {
            if key == VK_RETURN {
                self.sel = Some(self.hover);
                return Some(Done);
            }
            return None;
        }
        if let Some(key) = prefs::key_name(key, prefs::mods()) {
            if let Some(i) = self.cfg.keys[1..].iter().position(|v| v == &key) {
                return Some([Pin, Scroll, Ocr][i]);
            }
        }
        match key {
            VK_RETURN => Some(Done),
            VK_C if ctrl => {
                self.force_copy = true;
                Some(Done)
            }
            VK_S if ctrl => Some(Save),
            VK_Z if ctrl => Some(if down(VK_SHIFT) { Redo } else { Undo }),
            VK_Y if ctrl => Some(Redo),
            VK_DELETE | VK_BACK => Some(Undo),
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let dx = (key == VK_RIGHT) as i32 - (key == VK_LEFT) as i32;
                let dy = (key == VK_DOWN) as i32 - (key == VK_UP) as i32;
                let s = self.sel.unwrap();
                let next = s.by(dx, dy).fit(self.base.area());
                for m in self.marks.iter_mut().chain(self.redo.iter_mut()) {
                    m.shift(next.x - s.x, next.y - s.y)
                }
                self.sel = Some(next);
                None
            }
            _ => None,
        }
    }
    fn process(&mut self, h: HWND, m: &MSG) -> (bool, Option<Tool>) {
        if self.edit.is_some() {
            if m.message == WM_KEYDOWN
                && m.wParam == VK_A as usize
                && down(VK_CONTROL)
                && m.hwnd != h
            {
                unsafe {
                    SendMessageW(m.hwnd, 0xb1, 0, -1);
                }
                return (false, None);
            }
            if m.message == WM_KEYDOWN
                && (m.wParam == VK_ESCAPE as usize
                    || (m.wParam == VK_RETURN as usize && !down(VK_SHIFT)))
            {
                self.finish_text(h, m.wParam == VK_RETURN as usize);
                return (true, None);
            }
            if m.hwnd != h {
                dispatch(m);
                return (false, None);
            }
        }
        if m.hwnd != h {
            dispatch(m);
            return (false, None);
        }
        let q = point(m.lParam);
        let action = match m.message {
            WM_MOUSEMOVE => {
                if q == self.pos && self.drag.is_none() {
                    self.cursor();
                    return (false, None);
                }
                self.motion(q);
                self.cursor();
                None
            }
            WM_LBUTTONDOWN => {
                let a = self.press(h, q);
                if self.drag.is_some() {
                    unsafe {
                        SetCapture(h);
                    }
                }
                a
            }
            WM_LBUTTONUP => {
                if self.drag.is_none() {
                    return (false, None);
                }
                let pin = self.pin_on_select && matches!(self.drag, Some(Drag::New(_)));
                self.release(q);
                unsafe {
                    ReleaseCapture();
                }
                pin.then_some(Pin)
            }
            WM_LBUTTONDBLCLK => {
                if let Some(t) = self.layout().hit(q).filter(|_| self.sel.is_some()) {
                    Some(t)
                } else if let Some(i) = self.text_at(q).filter(|_| self.tool == Some(Text)) {
                    let m = self.marks.remove(i);
                    self.color = m.color;
                    self.weight = m.weight;
                    self.cfg.text = m.style;
                    self.begin_text(h, m.points[0], &m.text);
                    if let Some(edit) = &mut self.edit {
                        edit.restore = Some((i, m))
                    }
                    None
                } else if self.sel.is_some_and(|b| b.contains(q)) {
                    Some(Done)
                } else {
                    None
                }
            }
            WM_RBUTTONUP => {
                if self.edit.is_some() {
                    self.finish_text(h, false);
                    None
                } else if self.sel.is_some() {
                    self.reset();
                    unsafe {
                        ReleaseCapture();
                    }
                    None
                } else {
                    Some(Cancel)
                }
            }
            WM_SYSKEYDOWN if m.wParam == VK_F4 as usize => Some(Cancel),
            WM_KEYDOWN | WM_SYSKEYDOWN => self.key(m.wParam as u16),
            REPAINT => None,
            CLOSE | WM_DISPLAYCHANGE => Some(Cancel),
            _ => {
                dispatch(m);
                return (false, None);
            }
        };
        (true, action)
    }

    fn analyze(&mut self, w: &Window, t: Tool) -> Res<()> {
        let f = self.export()?;
        let tab = match t {
            Ocr => 0,
            Translate => 1,
            _ => 2,
        };
        w.hide();
        let masks = crate::insight::open(&f, tab);
        w.show();
        let lines = masks?;
        let sel = self.sel.unwrap();
        for b in &lines {
            let mut mark = self.mark(Mosaic, p(sel.x + b.x, sel.y + b.y));
            mark.text = "redact".into();
            mark.points
                .push(p(b.right() + sel.x - 1, b.bottom() + sel.y - 1));
            self.add(mark)
        }
        if !lines.is_empty() {
            self.tip = Some(format!(
                "已遮挡 {} 行，请核对后再分享。可按 Ctrl+Z 撤销。",
                lines.len()
            ))
        }
        Ok(())
    }
    pub fn run(&mut self) -> Res<Option<Frame>> {
        let w = Window::new(
            "HigloCaptureOverlay",
            app_title!("框选"),
            self.desktop,
            WS_POPUP | WS_CLIPCHILDREN,
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        )?;
        let h = w.0;
        ui::dark(h, self.cfg.dark());
        self.dpi = dpi_at(self.pos.by(self.desktop.x, self.desktop.y)) as u32;
        self.set_monitor(self.pos);
        self.hover = self.snap(self.pos);
        self.render();
        w.show();
        self.canvas.present(h);
        pointer(IDC_CROSS);
        while let Some(m) = next() {
            let (dirty, action) = self.process(h, &m);
            if !dirty {
                continue;
            }
            if let Some(t) = action {
                self.focus = None;
                match t {
                    Cancel => return Ok(None),
                    Done => {
                        if self.sel.is_some() {
                            let f = self.export()?;
                            if self.client.is_some() {
                                return Ok(Some(f));
                            }
                            if !self.cfg.copy_done && !self.force_copy {
                                w.hide();
                                let result = crate::pin::preview(&f, &self.cfg);
                                match result {
                                    Ok(crate::pin::Choice::Pin) => {
                                        let b = self.sel.unwrap();
                                        self.pending_pin = Some((
                                            f,
                                            p(b.x + self.desktop.x, b.y + self.desktop.y),
                                        ));
                                        return Ok(None);
                                    }
                                    Ok(crate::pin::Choice::Finish) => return Ok(None),
                                    Ok(crate::pin::Choice::Back) => (),
                                    Err(e) => msg(h, &e),
                                }
                                w.show();
                                self.render();
                                self.canvas.present(h);
                                continue;
                            }
                            self.force_copy = false;
                            match copy_image(h, &f) {
                                Ok(()) => return Ok(None),
                                Err(e) => msg(h, &e),
                            }
                        }
                    }
                    Save => {
                        let f = self.export()?;
                        match save(h, &f) {
                            Ok(true) if self.client.is_none() => return Ok(None),
                            Err(e) => msg(h, &e),
                            _ => {}
                        }
                    }
                    Undo => self.undo(),
                    Redo => self.redo(),
                    Pin => {
                        let f = self.export()?;
                        let b = self.sel.unwrap();
                        let origin = p(b.x + self.desktop.x, b.y + self.desktop.y);
                        if self.client.is_none() {
                            self.pending_pin = Some((f, origin));
                            return Ok(None);
                        }
                        w.hide();
                        crate::pin::pin(&f, origin)?;
                        w.show();
                    }
                    Scroll => {
                        if self.marks.is_empty() {
                            self.tool = None;
                            match crate::scroll::run(self, &w) {
                                Ok(Some(f)) => {
                                    if self.client.is_some() {
                                        return Ok(Some(f));
                                    }
                                    return Ok(None);
                                }
                                Ok(None) => {}
                                Err(e) => msg(h, &e),
                            }
                        } else {
                            self.tip =
                                Some("请先撤销标注再滚动截图，以免把临时标记拼入长图。".into())
                        }
                    }
                    Ocr | Translate | Ai => {
                        if let Err(e) = self.analyze(&w, t) {
                            msg(h, &e)
                        }
                        unsafe {
                            SetForegroundWindow(h);
                            SetFocus(h);
                        }
                    }
                    _ if drawing(t) => {
                        self.tool = if self.tool == Some(t) { None } else { Some(t) }
                    }
                    _ => {}
                }
            }
            self.render();
            self.canvas.present(h);
        }
        Ok(None)
    }
}
pub fn snip(client: Option<String>) -> Res<Option<Frame>> {
    snip_mode(client, None)
}
pub fn snip_mode(client: Option<String>, mode: Option<Tool>) -> Res<Option<Frame>> {
    static ACTIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Ok(active) = ACTIVE.try_lock() else {
        return Ok(None);
    };
    if !find("HigloCaptureOverlay").is_null() {
        return Err("已有一个截图窗口，请先完成或取消。".into());
    }
    let b = screen();
    let pos = cursor().by(-b.x, -b.y);
    let list = windows(b);
    let base = capture(b)?;
    let mut editor = Editor::new(base, b, list, pos, client)?;
    editor.pin_on_select = mode == Some(Pin);
    editor.tool = mode.filter(|t| drawing(*t));
    let result = editor.run()?;
    let pin = editor.pending_pin.take();
    drop(editor);
    drop(active);
    if let Some((image, pos)) = pin {
        crate::pin::pin(&image, pos)?;
    }
    Ok(result)
}
