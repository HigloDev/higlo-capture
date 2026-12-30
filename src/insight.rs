//! Native side-by-side OCR, translation, vision and QR workspace.
use crate::{
    ai, dialog,
    geom::*,
    prefs::{Prefs, FAMILIES},
    ui::*,
    win::*,
    Frame, Res,
};
const TABS: [&str; 4] = ["提取文字", "翻译", "AI 助手", "二维码"];
const LANG: [&str; 5] = ["简体中文", "English", "日本語", "한국어", "Français"];
const PIC: R = r(18, 104, 464, 493);
const QUESTION: R = r(537, 192, 423, 73);
struct State {
    cfg: Prefs,
    tab: usize,
    reply: [String; 4],
    ran: [bool; 4],
    sensitive: Vec<R>,
    masked: bool,
    zoom: i32,
    pan: P,
    prompt: String,
    language: usize,
    model: Option<String>,
    note: String,
    mouse: P,
    focus: Option<usize>,
}
impl State {
    fn new(tab: usize, cfg: Prefs) -> Self {
        Self {
            cfg,
            tab,
            reply: Default::default(),
            ran: [false; 4],
            sensitive: Vec::new(),
            masked: false,
            zoom: 100,
            pan: p(0, 0),
            prompt: "请用中文总结这张截图，保留关键数字。".to_owned(),
            language: 0,
            model: ai::Config::load().ok().map(|v| v.summary()),
            note: String::new(),
            mouse: p(-1, -1),
            focus: None,
        }
    }
    fn status(&self) -> String {
        if !self.note.is_empty() {
            return self.note.clone();
        }
        if self.masked {
            return "已遮挡疑似敏感行。返回后会保留遮挡，请再次检查。".into();
        }
        if self.cfg.protect && !self.sensitive.is_empty() {
            return format!(
                "识别到 {} 行可能含敏感信息，分享前请检查。",
                self.sensitive.len()
            );
        }
        match self.tab {
            0 => "本机识别，文字可直接编辑。",
            3 => "仅解析内容，不会自动打开链接。",
            _ if self.model.is_none() => "尚未配置视觉模型。请先打开右上角的设置。",
            _ => "图片只在确认后发送，回答请对照原图核实。",
        }
        .into()
    }
    fn text_box(&self) -> R {
        let top = [167, 227, 340, 167][self.tab];
        r(526, top, 447, 535 - top)
    }
    fn picture(&self, src: &Dib, k: Scale) -> R {
        let b = k.b(PIC.grow(-9));
        let f =
            (b.w as f32 / src.w as f32).min(b.h as f32 / src.h as f32) * self.zoom as f32 / 100.;
        let w = (src.w as f32 * f).round().max(1.) as i32;
        let h = (src.h as f32 * f).round().max(1.) as i32;
        let offset = |a: i32, lim: i32| a.clamp(-lim.max(0), lim.max(0));
        r(
            b.mid().x - w / 2 + offset(k.n(self.pan.x), (w - b.w) / 2),
            b.mid().y - h / 2 + offset(k.n(self.pan.y), (h - b.h) / 2),
            w,
            h,
        )
    }
    fn draw(&self, d: &mut Dib, k: Scale, src: &Dib, fixture: bool) -> Vec<(usize, R)> {
        let mut u = Ui::new(d, k, &self.cfg, self.mouse, self.focus);
        let c = u.c;
        u.rect(r(0, 0, 1000, 670), c.paper);
        u.icon(r(16, 0, 29, 54), "scan-text", c.ink, 19);
        u.tx(r(50, 0, 250, 54), "识字与 AI", 16, c.ink, true, LEFT);
        u.ib(5, r(910, 9, 36, 36), "settings", false);
        u.ib(6, r(952, 9, 36, 36), "x", false);
        u.rect(r(0, 54, 1000, 1), c.line);
        u.grip(p(500, 27));
        u.rect(r(0, 55, 499, 550), c.display);
        u.rect(r(0, 605, 499, 65), c.layer);
        u.rect(r(499, 55, 1, 615), c.line);
        u.tx(
            r(22, 59, 214, 41),
            if self.masked {
                "当前选区 · 已遮挡"
            } else {
                "当前选区"
            },
            14,
            READING,
            false,
            LEFT,
        );
        u.tx(
            r(260, 59, 218, 41),
            &format!("{} × {} px", src.w, src.h),
            13,
            0xd0d1c9,
            false,
            RIGHT,
        );
        let z = self.picture(src, k);
        let clip = k.b(PIC);
        unsafe {
            let prev = SaveDC(u.d.dc);
            IntersectClipRect(u.d.dc, clip.x, clip.y, clip.right(), clip.bottom());
            u.d.stretch(src, src.area(), z, true);
            RestoreDC(u.d.dc, prev);
        }
        u.border(r(21, 620, 137, 34), 8, c.edge, c.paper);
        u.ib(7, r(22, 621, 32, 32), "minus", false);
        let val = r(54, 621, 71, 32);
        if u.reg(8, val) {
            u.round(val, 3, c.hover)
        }
        u.tx(val, &format!("{}%", self.zoom), 13, c.ink, true, CENTER);
        u.ib(9, r(125, 621, 32, 32), "plus", false);
        if !self.sensitive.is_empty() {
            u.button(
                10,
                r(276, 619, 157, 36),
                if self.masked {
                    "undo-2"
                } else {
                    "shield-check"
                },
                if self.masked {
                    "撤销遮挡"
                } else {
                    "遮挡敏感行"
                },
                false,
            )
        }
        u.ib(11, r(443, 619, 36, 36), "download", false);
        u.rect(r(524, 107, 451, 1), c.line);
        for (i, title) in TABS.iter().enumerate() {
            let b = r([508, 641, 752, 883][i], 56, 103, 51);
            let on = i == self.tab;
            let hover = u.reg(i + 1, b);
            if hover && !on {
                u.round(b.grow(-6), 4, c.hover)
            }
            u.tx(b, title, 14, if on { c.ink } else { c.muted }, on, CENTER);
            if on {
                let size = title.chars().count() as i32 * self.cfg.size;
                u.round(r(b.mid().x - size / 2, 104, size, 3), 2, c.accent)
            }
        }
        let remote = matches!(self.tab, 1 | 2);
        let label = match self.tab {
            0 => format!("{}识字 · 本机", ["简体中文", "英语", "系统"][self.cfg.lang]),
            3 => "二维码解析 · 本机".into(),
            _ => self.model.as_deref().unwrap_or("尚未配置视觉模型").into(),
        };
        u.icon(
            r(524, 114, 20, 43),
            if remote { "sparkles" } else { "monitor-check" },
            c.ink,
            17,
        );
        u.tx(r(552, 114, 291, 43), &label, 13, c.muted, false, LEFT);
        let content = &self.reply[self.tab];
        u.tx(
            r(842, 114, 131, 43),
            &format!("{} 字符", content.chars().filter(|v| *v != '\r').count()),
            13,
            c.muted,
            false,
            RIGHT,
        );
        if self.tab == 1 {
            let z = r(524, 165, 202, 38);
            u.button(14, z, "languages", LANG[self.language], false);
            u.icon(r(691, 165, 32, 38), "chevron-down", c.muted, 14);
            u.button(15, r(740, 165, 233, 38), "languages", "翻译选区", true)
        } else if self.tab == 2 {
            u.tx(
                r(524, 151, 449, 29),
                "想问这张图什么？",
                14,
                c.ink,
                true,
                LEFT,
            );
            u.border(r(524, 182, 451, 93), 9, c.edge, c.paper);
            if fixture {
                u.tx(
                    QUESTION,
                    &self.prompt,
                    14,
                    c.text,
                    false,
                    DT_WORDBREAK | DT_EDITCONTROL,
                )
            }
            u.button(16, r(524, 285, 128, 36), "list", "总结", false);
            u.button(17, r(661, 285, 135, 36), "list-checks", "提取待办", false);
            u.button(15, r(806, 285, 169, 36), "send-horizontal", "下一步", true);
        }
        if self.tab == 2 {
            u.reg(19, QUESTION);
        }
        if !content.is_empty() {
            u.reg(20, self.text_box());
        }
        if fixture {
            u.tx(
                self.text_box(),
                content,
                15,
                c.ink,
                false,
                DT_WORDBREAK | DT_EDITCONTROL,
            )
        }
        if content.is_empty() && remote {
            let area = self.text_box();
            let m = area.mid();
            u.icon(
                r(m.x - 22, m.y - 64, 44, 44),
                if self.tab == 1 {
                    "languages"
                } else {
                    "sparkles"
                },
                c.ink,
                30,
            );
            u.tx(
                r(area.x, m.y - 13, area.w, 38),
                if self.model.is_none() {
                    "需要视觉模型"
                } else if self.tab == 1 {
                    "选择语言，翻译图片中的文字"
                } else {
                    "在上方输入问题或选择快捷指令"
                },
                16,
                c.ink,
                true,
                CENTER,
            );
            if self.model.is_none() {
                u.button(
                    21,
                    r(m.x - 90, m.y + 32, 180, 36),
                    "settings",
                    "设置视觉模型",
                    false,
                )
            }
        }
        if content.is_empty() && !remote {
            u.tx(
                self.text_box(),
                if self.ran[self.tab] {
                    "请换用更清晰的选区，或点左下方的重试按钮。"
                } else {
                    "正在本机识别…"
                },
                14,
                c.muted,
                false,
                DT_WORDBREAK,
            )
        }
        u.round(r(524, 548, 451, 45), 4, c.wash);
        u.icon(r(534, 548, 26, 45), "shield-check", c.ink, 17);
        u.tx(r(568, 548, 398, 45), &self.status(), 13, c.ink, false, LEFT);
        u.rect(r(500, 605, 500, 1), c.line);
        u.ib(12, r(521, 619, 36, 36), "rotate-ccw", false);
        if !content.is_empty() {
            u.button(13, r(690, 619, 138, 37), "file-down", "保存文本", false);
            u.button(18, r(837, 619, 140, 37), "copy", "复制文字", true);
        }
        if u.mouse.x >= 520 && u.mouse.x <= 557 && u.mouse.y >= 619 {
            u.tx(
                r(561, 621, 120, 30),
                if remote {
                    "清空结果"
                } else {
                    "重新识别"
                },
                13,
                c.muted,
                false,
                LEFT,
            )
        }
        u.hits
    }
    fn recognize(&mut self, f: &Frame) {
        let i = self.tab;
        if !matches!(i, 0 | 3) || self.ran[i] {
            return;
        }
        self.ran[i] = true;
        let result = if i == 0 {
            ai::ocr(f).map(|v| {
                if !self.masked {
                    self.sensitive = v.sensitive
                }
                v.text
            })
        } else {
            ai::qr(f)
        };
        match result {
            Ok(s) if s.trim().is_empty() => self.note = "没有识别到文字，请重新框选。".into(),
            Ok(s) => self.reply[i] = s,
            Err(e) => self.note = e,
        }
    }
    fn filtered(&self, src: &Frame) -> Res<Frame> {
        if !self.masked {
            return Ok(src.clone());
        }
        let mut db = Dib::from_frame(src)?;
        for &b in &self.sensitive {
            db.rect(b, 0x282828, 0.)
        }
        db.extract(db.area())
    }
}
pub fn open(f: &Frame, tab: usize) -> Res<Vec<R>> {
    let pos = cursor();
    let k = Scale::at(pos, 1000, 670);
    let b = k.centered(pos, 1000, 670);
    let mut state = State::new(tab, Prefs::load());
    let mut src = Dib::from_frame(f)?;
    let mut db = Dib::new(b.w, b.h)?;
    let font = Font::styled(
        k.n(state.cfg.size + 1),
        FAMILIES[state.cfg.font],
        state.cfg.weight,
        false,
        false,
    );
    let window = panel(
        "HigloCaptureInsight",
        app_title!("识字与 AI"),
        b,
        k.n(9),
        true,
    )?;
    let h = window.0;
    dark(h, state.cfg.dark());
    let edit = |id: usize, s: &str| {
        child(
            h,
            "EDIT",
            s,
            r(0, 0, 1, 1),
            (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_VSCROLL,
            id,
            font.handle(),
        )
    };
    let text = edit(251, "");
    let prompt = edit(252, &state.prompt);
    if text.is_null() || prompt.is_null() {
        return Err(fail("无法创建文字输入框"));
    }
    unsafe {
        SendMessageW(prompt, 0x00c5, 2000, 0);
        SendMessageW(text, 0x00c5, 1_000_000, 0);
        ShowWindow(text, SW_HIDE);
        ShowWindow(prompt, SW_HIDE);
    }
    let mut hits = state.draw(&mut db, k, &src, false);
    show_panel(&window, state.cfg.motion);
    db.present(h);
    let mut refresh = true;
    let mut repaint = true;
    let mut pan_from: Option<(P, P)> = None;
    loop {
        if refresh {
            if state.masked && !state.ran[state.tab] && matches!(state.tab, 0 | 3) {
                let safe = state.filtered(f)?;
                state.recognize(&safe)
            } else if !state.masked {
                state.recognize(f)
            }
            let content = &state.reply[state.tab];
            unsafe {
                SetWindowTextW(text, wide(content).as_ptr());
                SetFocus(h);
            }
            place_edit(text, k.b(state.text_box()), !content.is_empty());
            place_edit(prompt, k.b(QUESTION), state.tab == 2);
            repaint = true;
            refresh = false;
        }
        if repaint {
            hits = state.draw(&mut db, k, &src, false);
            db.present(h);
            repaint = false
        }
        let Some(m) = next() else { break };
        let pt = k.logical(point(m.lParam));
        let key = m.wParam as u16;
        let e = match m.message {
            CLOSE => break,
            COMMAND if (m.wParam >> 16) == EN_CHANGE as usize => {
                match m.wParam & 0xffff {
                    251 => state.reply[state.tab] = read_edit(text),
                    252 => state.prompt = read_edit(prompt),
                    _ => (),
                }
                repaint = true;
                continue;
            }
            WM_LBUTTONDOWN if m.hwnd == h => {
                if pt.y < 54 && hit(&hits, pt).is_none() {
                    drag(h)
                } else if PIC.contains(pt) {
                    pan_from = Some((pt, state.pan));
                    unsafe {
                        SetCapture(h);
                    }
                }
                continue;
            }
            WM_LBUTTONUP if m.hwnd == h => {
                if pan_from.take().is_some() {
                    unsafe {
                        ReleaseCapture();
                    }
                    continue;
                }
                hit(&hits, pt).unwrap_or(0)
            }
            WM_MOUSEMOVE if m.hwnd == h => {
                if let Some((at, old)) = pan_from {
                    let z = state.picture(&src, Scale(1.));
                    let clamp = |v: i32, n: i32| v.clamp(-n.max(0), n.max(0));
                    state.pan = p(
                        clamp(old.x + pt.x - at.x, (z.w - PIC.w + 18) / 2),
                        clamp(old.y + pt.y - at.y, (z.h - PIC.h + 18) / 2),
                    );
                    repaint = true;
                }
                let target = hit(&hits, pt);
                repaint |= target != hit(&hits, state.mouse) || state.focus.is_some();
                state.focus = None;
                state.mouse = pt;
                pointer(if target.is_some() {
                    IDC_HAND
                } else if PIC.contains(pt) && state.zoom > 100 {
                    IDC_SIZEALL
                } else {
                    IDC_ARROW
                });
                continue;
            }
            WM_MOUSEWHEEL if m.hwnd == h => {
                if (m.wParam >> 16) as i16 > 0 {
                    9
                } else {
                    7
                }
            }
            WM_KEYDOWN if key == VK_ESCAPE => break,
            WM_KEYDOWN if key == VK_A && m.hwnd != h && down(VK_CONTROL) => {
                unsafe {
                    SendMessageW(m.hwnd, 0x00b1, 0, -1);
                }
                continue;
            }
            WM_KEYDOWN if key == VK_TAB => {
                let current = if m.hwnd == prompt {
                    Some(19)
                } else if m.hwnd == text {
                    Some(20)
                } else {
                    state.focus
                };
                state.focus = next_focus(&hits, current, down(VK_SHIFT));
                unsafe {
                    SetFocus(match state.focus {
                        Some(19) => prompt,
                        Some(20) => text,
                        _ => h,
                    });
                }
                repaint = true;
                continue;
            }
            WM_KEYDOWN if key == VK_S && down(VK_CONTROL) => 13,
            WM_KEYDOWN if key == VK_C && down(VK_CONTROL) && m.hwnd == h => 18,
            WM_KEYDOWN if matches!(key, VK_RETURN | VK_SPACE) && m.hwnd == h => {
                state.focus.unwrap_or(0)
            }
            WM_KEYDOWN if key == VK_RETURN && m.hwnd == prompt && down(VK_CONTROL) => 15,
            REPAINT => {
                db.present(h);
                continue;
            }
            _ => {
                dispatch(&m);
                continue;
            }
        };
        if e == 0 {
            continue;
        }
        state.note.clear();
        let tab = state.tab;
        match e {
            1..=4 => {
                state.tab = e - 1;
                refresh = true;
            }
            5 | 21 => {
                window.hide();
                let result = crate::settings::open(6);
                window.show();
                state.model = ai::Config::load().ok().map(|v| v.summary());
                state.cfg = Prefs::load();
                dark(h, state.cfg.dark());
                if let Err(e) = result {
                    state.note = e
                }
                refresh = true;
            }
            6 => break,
            7 => state.zoom = (state.zoom - 25).max(50),
            8 => {
                state.zoom = 100;
                state.pan = p(0, 0)
            }
            9 => state.zoom = (state.zoom + 25).min(500),
            10 => {
                state.masked = !state.masked;
                let out = state.filtered(f)?;
                src = Dib::from_frame(&out)?;
                state.reply = Default::default();
                state.ran = [false; 4];
                state.tab = 0;
                state.recognize(&out);
                refresh = true;
            }
            11 => {
                if let Err(e) = save(h, &state.filtered(f)?) {
                    state.note = e
                }
            }
            12 => {
                state.reply[tab].clear();
                state.ran[tab] = false;
                if state.masked {
                    state.recognize(&state.filtered(f)?)
                }
                refresh = true;
            }
            13 if !state.reply[tab].is_empty() => {
                if let Err(e) = save_text(h, &state.reply[tab]) {
                    state.note = e
                }
            }
            14 => {
                if let Some(i) = choose(h, &LANG, state.language, k.pt(p(524, 203))) {
                    state.language = i
                }
            }
            15 => {
                let question = if tab == 1 {
                    format!(
                        "将图中的文字翻译为{}，保留段落和数字，只给出译文。",
                        LANG[state.language]
                    )
                } else {
                    read_edit(prompt).trim().to_owned()
                };
                if question.is_empty() {
                    state.note = "请先输入问题。".into()
                } else if state.model.is_none() {
                    state.note = "请先打开设置，保存视觉模型。".into()
                } else {
                    match dialog::vision(h, state.filtered(f)?, &question) {
                        Ok(s) => {
                            state.reply[tab] = s.replace("\r\n", "\n").replace('\n', "\r\n");
                            refresh = true
                        }
                        Err(e) => state.note = e,
                    }
                    window.show();
                }
            }
            16 | 17 => {
                state.prompt = if e == 16 {
                    "请用中文总结这张截图，保留关键数字。"
                } else {
                    "请提取要做的事、负责人和时间，不确定的地方标明待确认。"
                }
                .into();
                unsafe {
                    SetWindowTextW(prompt, wide(&state.prompt).as_ptr());
                    SetFocus(prompt);
                }
            }
            18 if !state.reply[tab].is_empty() => {
                state.note = match copy_text(h, &state.reply[tab]) {
                    Ok(()) => "已复制文字".into(),
                    Err(e) => e,
                }
            }
            _ => (),
        }
        repaint = true;
    }
    Ok(if state.masked {
        state.sensitive
    } else {
        vec![]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redaction_changes_only_the_chosen_area() {
        let mut src = crate::verification::sample();
        let f = src.extract(src.area()).unwrap();
        let mut s = State::new(0, Prefs::default());
        s.sensitive = vec![r(328, 256, 146, 37)];
        let mut d = Dib::new(1000, 670).unwrap();
        s.reply[0] =
            "周三的日程\r\n\r\n09:30   产品体验会\r\n\r\n14:00   设计评审\r\n\r\n16:30   团队同步"
                .into();
        for tab in 0..4 {
            s.tab = tab;
            let hits = s.draw(&mut d, Scale(1.), &src, true);
            assert_eq!(hit(&hits, p(969, 21)), Some(6));
            crate::verification::write(
                &format!("insight-{tab}.png"),
                &d.extract(d.area()).unwrap(),
            );
        }
        s.masked = true;
        let safe = s.filtered(&f).unwrap();
        let i = ((260 * src.w + 350) * 4) as usize;
        assert_eq!(safe.bgra[..32], f.bgra[..32]);
        assert_eq!(&safe.bgra[i..i + 3], &[40, 40, 40]);
        assert_ne!(&f.bgra[i..i + 3], &[40, 40, 40]);
        s.masked = false;
        assert_eq!(s.filtered(&f).unwrap().bgra, f.bgra)
    }
}
