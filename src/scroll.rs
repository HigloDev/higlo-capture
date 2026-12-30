use crate::panorama::{Panorama, Step, MAX_PIXELS};
use crate::{editor::Editor, geom::*, prefs::Prefs, ui::*, win::*, Frame, Res};

struct Hole(HWND);
impl Drop for Hole {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.0, 5);
            SetWindowRgn(self.0, null_mut(), 1);
        }
    }
}
fn hole(h: HWND, outer: R, inside: R) -> Res<Hole> {
    unsafe {
        let base = CreateRectRgn(0, 0, outer.w, outer.h);
        let rect = CreateRectRgn(inside.x, inside.y, inside.right(), inside.bottom());
        let ok = CombineRgn(base, base, rect, RGN_DIFF) > 0;
        DeleteObject(rect);
        if !ok || SetWindowRgn(h, base, 1) == 0 {
            DeleteObject(base);
            return Err(fail("无法创建滚动区域"));
        }
        let hole = Hole(h);
        if SetTimer(h, 5, 135, None) == 0 {
            return Err(fail("无法启动滚动采集"));
        }
        Ok(hole)
    }
}
struct Strip {
    b: R,
    k: Scale,
    compact: bool,
}
impl Strip {
    fn fit(b: R, v: R, dpi: u32) -> Res<Self> {
        let left = b.x - v.x;
        let right = v.right() - b.right();
        let space = right.max(left);
        let scale = (dpi as f32 / 96.)
            .min((space - 24) as f32 / 285.)
            .min((v.h - 26) as f32 / 502.);
        if scale >= 0.76 {
            let k = Scale(scale);
            let x = if right >= left {
                b.right() + k.n(11)
            } else {
                b.x - k.n(295)
            };
            let pos = r(x, b.mid().y - k.n(251), k.n(284), k.n(502)).fit(v.grow(-7));
            if pos.clip(b).w == 0 {
                return Ok(Self {
                    b: pos,
                    k,
                    compact: false,
                });
            }
        }
        let space = (v.bottom() - b.bottom()).max(b.y - v.y);
        let scale = (dpi as f32 / 96.)
            .min((space - 12) as f32 / 82.)
            .min((v.w - 10) as f32 / 395.);
        if scale < 0.65 {
            return Err("请在选区侧边或上下留出空间，方便查看拼接进度。".into());
        }
        let k = Scale(scale);
        let y = if v.bottom() - b.bottom() >= b.y - v.y {
            b.bottom() + 6
        } else {
            b.y - k.n(82) - 6
        };
        let pos = r(b.mid().x - k.n(197), y, k.n(394), k.n(82)).fit(v.grow(-4));
        if pos.clip(b).h != 0 {
            return Err("请缩小选区，给拼接面板留一点位置。".into());
        }
        Ok(Self {
            b: pos,
            k,
            compact: true,
        })
    }
    fn draw(
        &self,
        d: &mut Dib,
        cfg: &Prefs,
        st: &Panorama,
        status: &str,
        mouse: P,
    ) -> Vec<(usize, R)> {
        let k = self.k;
        let mut u = Ui::new(d, k, cfg, mouse, None);
        let c = u.c;
        let count = st.count;
        let image = st.view();
        let dims = format!("{} × {} px", image.width(), image.height());
        if self.compact {
            u.rect(r(0, 0, 394, 82), c.paper);
            u.rect(r(0, 0, 394, 32), c.display);
            u.tx(r(13, 4, 231, 29), status, 13, READING, false, LEFT);
            u.tx(r(239, 4, 141, 29), &dims, 12, READING, true, RIGHT);
            for (i, icon) in ["rotate-ccw", "arrow-down", "download", "x"]
                .iter()
                .enumerate()
            {
                u.ib(i + 1, r(12 + i as i32 * 61, 36, 55, 37), icon, false)
            }
            u.button(5, r(265, 36, 114, 37), "check", "完成", true);
        } else {
            u.rect(r(0, 0, 284, 502), c.paper);
            u.icon(r(13, 6, 30, 43), "move-vertical", c.ink, 19);
            u.tx(r(48, 6, 159, 43), "滚动截图", 16, c.ink, true, LEFT);
            u.ib(4, r(239, 9, 34, 34), "x", false);
            u.rect(r(0, 53, 284, 1), c.line);
            u.tx(r(16, 59, 140, 31), "拼接预览", 14, c.ink, true, LEFT);
            u.tx(
                r(155, 59, 111, 31),
                &format!("已拼 {count} 帧"),
                13,
                c.ink,
                false,
                RIGHT,
            );
            let board = r(16, 96, 252, 203);
            u.border(board, 5, c.lip, c.display);
            let z = k.b(board.grow(-10));
            let ratio = (z.w as f32 / image.width() as f32).min(z.h as f32 / image.height() as f32);
            let w = (image.width() as f32 * ratio).max(1.) as i32;
            let h = (image.height() as f32 * ratio).max(1.) as i32;
            let box_ = r(z.mid().x - w / 2, z.mid().y - h / 2, w, h);
            let pitch = u.d.w as usize * 4;
            let pixels = u.d.pixels();
            for ty in 0..h {
                let row = (ty + box_.y) as usize * pitch + box_.x as usize * 4;
                let sy = ty as usize * image.height() as usize / h as usize;
                for tx in 0..w as usize {
                    let sx = tx * image.width() as usize / w as usize;
                    let src = sy * image.stride() + sx * 4;
                    let dst = row + tx * 4;
                    pixels[dst..dst + 4].copy_from_slice(&image.bgra[src..src + 4]);
                }
            }
            let seen = (h as f32 * st.viewport as f32 / image.height() as f32)
                .round()
                .max(1.) as i32;
            u.d.rect(
                r(box_.x, box_.bottom() - seen, w, seen),
                c.accent,
                k.0 * 1.6,
            );
            u.rect(r(16, 312, 3, 12), c.accent);
            u.tx(r(27, 302, 241, 32), &dims, 14, c.ink, true, LEFT);
            u.icon(r(14, 334, 22, 28), "mouse", c.ink, 17);
            u.tx(r(39, 334, 235, 28), status, 13, c.muted, false, LEFT);
            u.button(1, r(16, 373, 115, 37), "rotate-ccw", "重来", false);
            u.button(2, r(140, 373, 128, 37), "arrow-down", "下一屏", false);
            u.rect(r(0, 428, 284, 1), c.line);
            u.button(3, r(16, 445, 115, 40), "download", "保存", false);
            u.button(5, r(140, 445, 128, 40), "check", "完成", true);
        }
        u.hits
    }
}
fn next_screen(area: R, owner: HWND) -> bool {
    // Only on an explicit click, and only the window at the centre of the live selection.
    let pt = area.mid();
    unsafe {
        let target = WindowFromPoint(POINT { x: pt.x, y: pt.y });
        if target.is_null() || target == owner {
            return false;
        }
        let pos = ((pt.y as u16 as u32) << 16) | (pt.x as u16 as u32);
        PostMessageW(
            target,
            WM_MOUSEWHEEL,
            ((-120i16) as u16 as usize) << 16,
            pos as isize,
        ) != 0
    }
}
pub fn run(editor: &mut Editor, w: &Window) -> Res<Option<Frame>> {
    let Some(b) = editor.sel else { return Ok(None) };
    if b.w < 64 || b.h < 64 {
        return Err("请至少框选 64 × 64 像素。".into());
    }
    if b.w as usize * b.h as usize > MAX_PIXELS {
        return Err("请缩小选区，长图上限为 3800 万像素。".into());
    }
    let strip = Strip::fit(b, editor.view, editor.dpi)?;
    let k = strip.k;
    let bar = strip.b;
    let mut db = Dib::new(bar.w, bar.h)?;
    let mut stitch = Panorama::start(editor.base.extract(b)?);
    let _hole = hole(w.0, editor.desktop, b)?;
    let real = b.by(editor.desktop.x, editor.desktop.y);
    let mut status = "在选区内向下滚动";
    let mut mouse = p(-1, -1);
    let mut hits = vec![];
    let mut dirty = true;
    let mut fresh = true;
    loop {
        if dirty {
            hits = strip.draw(&mut db, &editor.cfg, &stitch, status, mouse);
            let dst = &mut editor.canvas;
            if fresh {
                dst.blit(&editor.base, dst.area());
                dst.round(dst.area(), 0., 0, (editor.cfg.dim * 255 / 100) as u8);
                dst.rect(b.grow(1), EXECUTE, k.0 * 2.);
                dst.surface(bar, k.0, editor.colors);
                fresh = false;
            }
            unsafe {
                let region = CreateRoundRectRgn(
                    bar.x,
                    bar.y,
                    bar.right() + 1,
                    bar.bottom() + 1,
                    k.n(22),
                    k.n(22),
                );
                SelectClipRgn(dst.dc, region);
                dst.stretch(&db, db.area(), bar, false);
                SelectClipRgn(dst.dc, null_mut());
                DeleteObject(region);
            }
            dst.present(w.0);
            dirty = false;
        }
        let Some(m) = next() else { return Ok(None) };
        let pt = k.logical(point(m.lParam).by(-bar.x, -bar.y));
        let action = match m.message {
            WM_TIMER if m.wParam == 5 => {
                if stitch.view().bgra.len() >= MAX_PIXELS * 4 {
                    if status != "已达长图上限，请保存" {
                        status = "已达长图上限，请保存";
                        dirty = true;
                    }
                    continue;
                }
                let mut raw = capture(real)?;
                let shot = raw.extract(raw.area())?;
                let old = status;
                match stitch.feed(&shot) {
                    Step::Grew(_) => {
                        status = "已拼接，继续向下滚动";
                        dirty = true
                    }
                    Step::Uncertain => status = "画面未对齐，请回滚一点",
                    Step::Full => status = "已达长图上限，请保存",
                    Step::Still => (),
                }
                dirty |= old != status;
                continue;
            }
            WM_MOUSEMOVE => {
                let target = hit(&hits, pt);
                dirty |= target != hit(&hits, mouse);
                mouse = pt;
                pointer(if target.is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                });
                continue;
            }
            WM_LBUTTONUP => hit(&hits, pt).unwrap_or(0),
            WM_RBUTTONUP | CLOSE | WM_DISPLAYCHANGE => return Ok(None),
            WM_KEYDOWN => match m.wParam as u16 {
                VK_ESCAPE => 4,
                VK_RETURN => 5,
                VK_C if down(VK_CONTROL) => 6,
                VK_S if down(VK_CONTROL) => 3,
                _ => 0,
            },
            REPAINT => {
                dirty = true;
                continue;
            }
            _ => {
                dispatch(&m);
                continue;
            }
        };
        match action {
            1 => {
                if stitch.count == 1 || confirm(w.0, "清除已拼接的内容，从当前画面重新开始？")
                {
                    let mut raw = capture(real)?;
                    stitch = Panorama::start(raw.extract(raw.area())?);
                    status = "已重置，请向下滚动";
                    dirty = true;
                }
            }
            2 => {
                status = if next_screen(real, w.0) {
                    "未滚动时请手动滚轮"
                } else {
                    "请在选区内手动滚动"
                };
                dirty = true
            }
            4 => return Ok(None),
            3 | 5 | 6 => {
                if stitch.count == 1 && !confirm(w.0, "尚未拼接下一屏。只使用当前选区吗？")
                {
                    continue;
                }
                let f = stitch.view();
                if action == 3 {
                    if !save(w.0, f)? || editor.client.is_some() {
                        continue;
                    }
                } else if editor.client.is_none() {
                    if action == 6 || editor.cfg.copy_done {
                        copy_image(w.0, f)?
                    } else {
                        w.hide();
                        let result = crate::pin::preview(f, &editor.cfg);
                        w.show();
                        match result? {
                            crate::pin::Choice::Back => {
                                dirty = true;
                                continue;
                            }
                            crate::pin::Choice::Pin => {
                                w.hide();
                                crate::pin::pin(f, p(real.x, real.y))?;
                            }
                            crate::pin::Choice::Finish => (),
                        }
                    }
                }
                return Ok(Some(stitch.into_frame()));
            }
            _ => (),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn strip(offset: i32) -> Frame {
        let mut v = Vec::new();
        for y in offset..offset + 280 {
            for x in 0..320 {
                let z = (y * 2659 + x * 89) as u32;
                let k = z.wrapping_mul(2654435761);
                v.extend([(k >> 24) as u8, (k >> 13) as u8, (k >> 6) as u8, 255]);
            }
        }
        Frame::from_dib(320, 280, v).unwrap()
    }
    #[test]
    fn native_strip_avoids_capture() {
        let view = r(0, 0, 1320, 788);
        let src = crate::verification::sample();
        let mut d = src;
        let st = Panorama::start(d.extract(d.area()).unwrap());
        for (b, name) in [
            (r(42, 82, 827, 488), "scroll"),
            (r(10, 20, 1290, 558), "scroll-mini"),
        ] {
            let strip = Strip::fit(b, view, 96).unwrap();
            let clip = strip.b.clip(b);
            assert!(clip.w == 0 || clip.h == 0);
            let mut panel = Dib::new(strip.b.w, strip.b.h).unwrap();
            let hits = strip.draw(
                &mut panel,
                &Prefs::default(),
                &st,
                "在选区内向下滚动",
                p(-1, -1),
            );
            assert_eq!(hits.len(), 5);
            crate::verification::write(
                &format!("{name}.png"),
                &panel.extract(panel.area()).unwrap(),
            );
        }
    }
    #[test]
    fn exact_join() {
        let first = strip(0);
        let mut s = Panorama::start(first.clone());
        assert_eq!(s.feed(&first), Step::Still);
        for offset in [68, 136, 204] {
            assert!(matches!(s.feed(&strip(offset)), Step::Grew(68)));
        }
        let f = s.into_frame();
        assert_eq!(f.height(), 484);
        assert_eq!(&f.bgra[..first.bgra.len()], &first.bgra);
        assert_eq!(&f.bgra[204 * 320 * 4..], &strip(204).bgra);
    }
}
