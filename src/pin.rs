//! A pinned image is a per-pixel layered window. Its controls are a separate
//! strip so zoom, opacity and shadows never modify the exported pixels.
use crate::{dialog, geom::*, prefs::Prefs, ui::*, win::*, Frame, Res};
const WIDTH: i32 = 558;
const HEIGHT: i32 = 48;
struct Pin {
    cfg: Prefs,
    origin: P,
    area: R,
    scale: f32,
    top: bool,
    alpha: i32,
    mouse: P,
}
fn fit_image(frame: &Dib, b: R) -> R {
    let f = (b.w as f32 / frame.w as f32)
        .min(b.h as f32 / frame.h as f32)
        .min(1.);
    let w = (frame.w as f32 * f).round().max(1.) as i32;
    let h = (frame.h as f32 * f).round().max(1.) as i32;
    r(b.mid().x - w / 2, b.mid().y - h / 2, w, h)
}
impl Pin {
    fn new(cfg: Prefs, src: &Dib, origin: P) -> Self {
        let mut model = Self {
            origin,
            area: r(origin.x, origin.y, src.w, src.h),
            scale: 1.,
            top: cfg.pin_top,
            alpha: cfg.pin_opacity,
            mouse: p(-1, -1),
            cfg,
        };
        model.resize(src, model.cfg.pin_zoom as f32 / 100., origin, true);
        model
    }
    fn resize(&mut self, src: &Dib, scale: f32, at: P, reset: bool) {
        let mon = workarea(if reset { self.origin } else { at });
        let max = ((mon.w - 6) as f32 / src.w as f32)
            .min((mon.h - 6) as f32 / src.h as f32)
            .min(6.);
        let next = scale.clamp(max.min(0.05), max);
        let loc = if reset {
            self.origin
        } else {
            at.by(
                -((at.x - self.area.x) as f32 * next / self.scale) as i32,
                -((at.y - self.area.y) as f32 * next / self.scale) as i32,
            )
        };
        self.scale = next;
        self.area = r(
            loc.x,
            loc.y,
            (src.w as f32 * next).round().max(1.) as i32,
            (src.h as f32 * next).round().max(1.) as i32,
        )
        .fit(mon.grow(-2));
    }
    fn toolbar(&self, d: &mut Dib, k: Scale) -> Vec<(usize, R)> {
        let mut u = Ui::new(d, k, &self.cfg, self.mouse, None);
        let c = u.c;
        u.rect(r(0, 0, WIDTH, HEIGHT), c.paper);
        for x in [53, 211, 381] {
            u.rect(r(x, 13, 1, 22), c.edge)
        }
        u.ib(4, r(8, 6, 36, 36), "pin", self.top);
        u.ib(5, r(61, 6, 36, 36), "minus", false);
        let val = r(98, 6, 68, 36);
        let hot = u.reg(7, val);
        u.border(val, 4, if hot { c.accent } else { c.edge }, DISPLAY);
        u.tx(
            val,
            &format!("{}%", (self.scale * 100.).round() as i32),
            14,
            READING,
            true,
            CENTER,
        );
        u.ib(6, r(167, 6, 36, 36), "plus", false);
        u.icon(r(219, 6, 24, 36), "blend", c.muted, 17);
        u.slider(8, r(251, 6, 70, 36), (self.alpha - 15) as f32 / 85.);
        u.tx(
            r(331, 6, 46, 36),
            &format!("{}%", self.alpha),
            13,
            c.muted,
            false,
            CENTER,
        );
        for (i, (id, name)) in [(1, "copy"), (2, "download"), (9, "ellipsis"), (3, "x")]
            .iter()
            .enumerate()
        {
            u.ib(*id, r(391 + i as i32 * 40, 6, 36, 36), name, false)
        }
        u.hits
    }
    fn strip_area(&self, k: Scale) -> R {
        let v = workarea(self.area.mid());
        let b = self.area;
        let h = k.n(HEIGHT);
        let w = k.n(WIDTH);
        let y = if b.bottom() + h + k.n(14) < v.bottom() {
            b.bottom() + k.n(10)
        } else if b.y - h - k.n(14) > v.y {
            b.y - h - k.n(10)
        } else {
            b.bottom() - h - k.n(10)
        };
        r(b.mid().x - w / 2, y, w, h).fit(v.grow(-4))
    }
    fn margin(&self, k: Scale) -> i32 {
        if self.cfg.pin_shadow {
            k.n(14)
        } else {
            1
        }
    }
    fn image(&self, src: &Dib, k: Scale) -> Res<Dib> {
        let m = self.margin(k);
        let mut bg = Dib::new(self.area.w + m * 2, self.area.h + m * 2)?;
        let inner = bg.area().grow(-m);
        bg.pixels().fill(0);
        if self.cfg.pin_shadow {
            for i in (1..=10).rev() {
                let delta = k.n(i);
                bg.round(
                    inner.grow(delta).by(0, k.n(3)),
                    (delta + 3) as f32,
                    0x141512,
                    if i <= 3 { 14 } else { 5 },
                )
            }
        }
        bg.rect(inner.grow(1), Colors::new(self.cfg.dark()).edge, 0.);
        bg.stretch(src, src.area(), inner, true);
        let stride = bg.w as usize * 4;
        let data = bg.pixels();
        for y in inner.y..inner.bottom() {
            let line = y as usize * stride;
            for px in data[line + 4 * inner.x as usize..line + 4 * inner.right() as usize]
                .as_chunks_mut::<4>()
                .0
            {
                px[3] = 255
            }
        }
        Ok(bg)
    }
    fn display(&self, h: HWND, bg: &Dib, k: Scale) -> Res<()> {
        let margin = self.margin(k);
        let dst = POINT {
            x: self.area.x - margin,
            y: self.area.y - margin,
        };
        let size = SIZE { cx: bg.w, cy: bg.h };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: (self.alpha * 255 / 100) as u8,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        if unsafe {
            UpdateLayeredWindow(
                h,
                null_mut(),
                &dst,
                &size,
                bg.dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            )
        } == 0
        {
            return Err(fail("无法绘制贴图"));
        }
        Ok(())
    }
    fn place(&self, h: HWND, bar: HWND, k: Scale) {
        let a = self.strip_area(k);
        let m = self.margin(k);
        let order = if self.top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        unsafe {
            SetWindowPos(
                h,
                order,
                self.area.x - m,
                self.area.y - m,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE,
            );
            SetWindowPos(
                bar,
                order,
                a.x,
                a.y,
                a.w,
                a.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}
pub fn pin(f: &Frame, origin: P) -> Res<()> {
    let src = Dib::from_frame(f)?;
    let mut model = Pin::new(Prefs::load(), &src, origin);
    let k = Scale::at(origin, WIDTH, HEIGHT);
    let window = Window::new(
        "HigloCapturePin",
        app_title!("贴图"),
        model.area,
        WS_POPUP,
        WS_EX_TOOLWINDOW | WS_EX_LAYERED,
    )?;
    let h = window.0;
    let bar = Window::new(
        "HigloCapturePinTools",
        app_title!("贴图工具"),
        model.strip_area(k),
        WS_POPUP,
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
    )?;
    let tools = bar.0;
    let mut db = Dib::new(k.n(WIDTH), k.n(HEIGHT))?;
    round_window(tools, db.area(), k.n(7));
    let mut bg = model.image(&src, k)?;
    model.display(h, &bg, k)?;
    window.show();
    model.place(h, tools, k);
    let mut hits = model.toolbar(&mut db, k);
    db.present(tools);
    let mut drag_from: Option<(P, R)> = None;
    let mut opacity = false;
    while let Some(e) = next() {
        let q = k.logical(point(e.lParam));
        let mut action = 0;
        match e.message {
            CLOSE => break,
            WM_LBUTTONDOWN if e.hwnd == tools => {
                if hit(&hits, q) == Some(8) {
                    unsafe {
                        SetCapture(tools);
                    }
                    opacity = true;
                    action = 8;
                }
            }
            WM_LBUTTONDOWN if e.hwnd == h => {
                drag_from = Some((cursor(), model.area));
                unsafe {
                    SetCapture(h);
                }
                model.place(h, tools, k);
            }
            WM_LBUTTONUP => {
                if opacity || drag_from.is_some() {
                    unsafe {
                        ReleaseCapture();
                    }
                    opacity = false;
                    drag_from = None;
                } else if e.hwnd == tools {
                    action = hit(&hits, q).unwrap_or_default()
                }
            }
            WM_MOUSEMOVE if e.hwnd == tools => {
                if opacity {
                    action = 8
                } else if hit(&hits, q) == hit(&hits, model.mouse) {
                    continue;
                }
                model.mouse = q;
                pointer(if hit(&hits, q).is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                });
            }
            WM_MOUSEMOVE => {
                pointer(IDC_SIZEALL);
                if let Some((pt, old)) = drag_from {
                    let now = cursor();
                    let v = workarea(now);
                    model.area = old.by(now.x - pt.x, now.y - pt.y).fit(v);
                    model.place(h, tools, k)
                }
                continue;
            }
            WM_MOUSEWHEEL => action = if (e.wParam >> 16) as i16 > 0 { 6 } else { 5 },
            WM_LBUTTONDBLCLK if e.hwnd == h => action = 7,
            WM_RBUTTONUP => action = 9,
            WM_KEYDOWN => match e.wParam as u16 {
                VK_ESCAPE => break,
                VK_C if down(VK_CONTROL) => action = 1,
                VK_S if down(VK_CONTROL) => action = 2,
                VK_0 => action = 7,
                VK_OEM_PLUS | VK_ADD => action = 6,
                VK_OEM_MINUS | VK_SUBTRACT => action = 5,
                _ => continue,
            },
            DEACTIVATE if e.hwnd == h => {
                if unsafe { GetForegroundWindow() } != tools {
                    bar.hide();
                }
                continue;
            }
            REPAINT => {
                if e.hwnd == tools {
                    db.present(tools)
                }
                continue;
            }
            _ => {
                dispatch(&e);
                continue;
            }
        }
        if action == 9 {
            action = dialog::menu(
                h,
                &[
                    (4, if model.top { "取消置顶" } else { "置顶" }),
                    (7, "还原大小和位置"),
                    (
                        10,
                        if model.cfg.pin_shadow {
                            "关闭边缘投影"
                        } else {
                            "显示边缘投影"
                        },
                    ),
                    (0, ""),
                    (1, "复制\tCtrl+C"),
                    (2, "另存为…\tCtrl+S"),
                    (0, ""),
                    (3, "关闭贴图\tEsc"),
                ],
                cursor(),
            )
        }
        match action {
            1 => {
                if let Err(e) = copy_image(h, f) {
                    msg(h, &e)
                }
            }
            2 => {
                if let Err(e) = save(h, f) {
                    msg(h, &e)
                }
            }
            3 => break,
            4 => model.top = !model.top,
            5..=7 | 10 => {
                let at = if e.message == WM_MOUSEWHEEL {
                    cursor()
                } else {
                    model.area.mid()
                };
                if action == 10 {
                    model.cfg.pin_shadow = !model.cfg.pin_shadow
                } else {
                    let scale = match action {
                        5 => model.scale - 0.1,
                        6 => model.scale + 0.1,
                        _ => 1.,
                    };
                    model.resize(&src, scale, at, action == 7)
                }
                bg = model.image(&src, k)?;
                model.display(h, &bg, k)?;
            }
            8 => {
                model.alpha =
                    15 + (((q.x - 251) as f32 / 70.).clamp(0., 1.) * 17.).round() as i32 * 5;
                model.display(h, &bg, k)?
            }
            _ => (),
        }
        if action != 0 {
            model.place(h, tools, k)
        }
        hits = model.toolbar(&mut db, k);
        db.present(tools);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Back,
    Finish,
    Pin,
}
fn preview_draw(d: &mut Dib, src: &Dib, k: Scale, cfg: &Prefs, q: P) -> Vec<(usize, R)> {
    let mut u = Ui::new(d, k, cfg, q, None);
    let c = u.c;
    u.rect(r(0, 0, 840, 592), c.paper);
    u.d.logo(k.b(r(19, 16, 22, 22)));
    u.tx(r(52, 0, 210, 54), "截图预览", 16, c.ink, true, LEFT);
    u.ib(1, r(792, 9, 36, 36), "x", false);
    u.grip(p(420, 27));
    u.rect(r(0, 54, 840, 465), c.display);
    u.rect(r(0, 54, 840, 1), c.line);
    u.rect(r(0, 518, 840, 1), c.line);
    let z = fit_image(src, k.b(r(24, 76, 792, 421)));
    u.d.surface(z.grow(2), k.0, c);
    u.d.stretch(src, src.area(), z, true);
    u.tx(
        r(24, 528, 242, 50),
        &format!("{} × {} px", src.w, src.h),
        14,
        c.muted,
        false,
        LEFT,
    );
    u.button(1, r(262, 536, 126, 38), "arrow-left", "继续编辑", false);
    u.button(2, r(398, 536, 120, 38), "pin", "贴图", false);
    u.button(3, r(528, 536, 116, 38), "download", "保存", false);
    u.button(4, r(654, 536, 162, 38), "copy", "复制图片", true);
    u.hits
}
pub fn preview(f: &Frame, cfg: &Prefs) -> Res<Choice> {
    let pos = cursor();
    let k = Scale::at(pos, 840, 592);
    let b = k.centered(pos, 840, 592);
    let window = panel("HigloCapturePreview", app_title!("预览"), b, k.n(8), true)?;
    let h = window.0;
    let src = Dib::from_frame(f)?;
    let mut db = Dib::new(b.w, b.h)?;
    let mut q = p(-1, -1);
    let mut hits = preview_draw(&mut db, &src, k, cfg, q);
    show_panel(&window, cfg.motion);
    db.present(h);
    while let Some(e) = next() {
        let pt = k.logical(point(e.lParam));
        let a = match e.message {
            CLOSE => break,
            WM_LBUTTONDOWN if pt.y < 54 && hit(&hits, pt).is_none() => {
                drag(h);
                continue;
            }
            WM_LBUTTONUP => hit(&hits, pt).unwrap_or_default(),
            WM_MOUSEMOVE => {
                if hit(&hits, pt) == hit(&hits, q) {
                    continue;
                }
                q = pt;
                pointer(if hit(&hits, pt).is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                });
                hits = preview_draw(&mut db, &src, k, cfg, q);
                db.present(h);
                continue;
            }
            WM_KEYDOWN => match e.wParam as u16 {
                VK_ESCAPE => break,
                VK_C if down(VK_CONTROL) => 4,
                VK_RETURN => 4,
                VK_S if down(VK_CONTROL) => 3,
                _ => 0,
            },
            REPAINT => {
                db.present(h);
                continue;
            }
            _ => {
                dispatch(&e);
                continue;
            }
        };
        match a {
            1 => break,
            2 => return Ok(Choice::Pin),
            3 => match save(h, f) {
                Ok(true) => return Ok(Choice::Finish),
                Err(e) => msg(h, &e),
                _ => (),
            },
            4 => match copy_image(h, f) {
                Ok(()) => return Ok(Choice::Finish),
                Err(e) => msg(h, &e),
            },
            _ => (),
        }
    }
    Ok(Choice::Back)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_pixels_in_pin() {
        let src = crate::verification::sample();
        let k = Scale(1.);
        let mut m = Pin::new(Prefs::default(), &src, p(10, 10));
        m.area = r(0, 0, src.w, src.h);
        m.scale = 1.;
        let mut d = Dib::new(WIDTH, HEIGHT).unwrap();
        let hits = m.toolbar(&mut d, k);
        assert_eq!(hits.len(), 9);
        crate::verification::write("pin-tools.png", &d.extract(d.area()).unwrap());
        let mut img = m.image(&src, k).unwrap();
        let margin = m.margin(k);
        assert_eq!(img.pixels()[3], 0);
        assert_eq!(
            img.pixels()[(margin as usize * (src.w as usize + 2 * margin as usize)
                + margin as usize)
                * 4
                + 3],
            255
        );
        let mut db = Dib::new(840, 592).unwrap();
        let a = preview_draw(&mut db, &src, k, &m.cfg, p(700, 540));
        assert_eq!(hit(&a, p(700, 540)), Some(4));
        crate::verification::write("preview.png", &db.extract(db.area()).unwrap());
    }
}
