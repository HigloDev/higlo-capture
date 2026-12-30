use crate::{
    geom::*,
    links::{self, State},
    prefs::{self, Prefs},
    ui::*,
    win::*,
    Res, APP_NAME,
};
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::UI::Shell::*;

const CLASS: &str = "HigloCaptureResident";
pub const TRAY: u32 = WM_APP + 51;
pub const TRAY_EVENT: u32 = WM_APP + 52;
const ACTIVATE: u32 = WM_APP + 53;
pub const RESTORE: u32 = WM_APP + 54;
pub static RESTART: AtomicU32 = AtomicU32::new(u32::MAX);

fn fill(dst: &mut [u16], text: &str) {
    dst.fill(0);
    for (a, b) in dst.iter_mut().zip(text.encode_utf16()) {
        *a = b
    }
}
fn notify(h: HWND, cmd: u32, active: bool, note: &str, key: &str) -> bool {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: h,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: icon(),
            ..Default::default()
        };
        let label = if active {
            format!("{APP_NAME} · {key}")
        } else {
            format!("{APP_NAME} · {key} 未注册，单击截图")
        };
        fill(&mut data.szTip, &label);
        if !note.is_empty() {
            data.uFlags |= NIF_INFO;
            data.dwInfoFlags = NIIF_INFO;
            fill(&mut data.szInfo, note);
            fill(&mut data.szInfoTitle, APP_NAME);
        }
        Shell_NotifyIconW(cmd, &data) != 0
    }
}

const REBIND: u32 = WM_APP + 55;
const DISPLAY_MENU: u32 = WM_APP + 56;
const COMMAND_MENU: u32 = WM_APP + 57;
fn bind(h: HWND, id: i32, key: &str) -> bool {
    let Some((mods, v)) = prefs::parse(key) else {
        return false;
    };
    unsafe { RegisterHotKey(h, id, mods | MOD_NOREPEAT, v) != 0 }
}
pub fn request_key(h: HWND, key: &str) -> Res<()> {
    if bind(h, 11, key) {
        unsafe {
            UnregisterHotKey(h, 11);
        }
        Ok(())
    } else {
        Err(format!("{key} 已被其他程序占用，保留原来的快捷键。"))
    }
}
pub fn reload() {
    let h = find(CLASS);
    if !h.is_null() {
        unsafe {
            PostMessageW(h, REBIND, 0, 0);
        }
    }
}
pub fn show_menu(pos: P) -> Res<()> {
    let h = find(CLASS);
    if h.is_null() || unsafe { PostMessageW(h, DISPLAY_MENU, pos.x as usize, pos.y as isize) } == 0
    {
        return Err(format!("请先启动{APP_NAME}。"));
    }
    Ok(())
}
fn launch(h: HWND, action: usize) {
    if matches!(action, 1 | 2) && !find("HigloCaptureOverlay").is_null() {
        return;
    }
    let worker = std::thread::Builder::new()
        .name("higlo-capture-window".into())
        .spawn(move || {
            let result = match action {
                4 | 5 | 7 => crate::settings::open(match action {
                    4 => 6,
                    5 => 0,
                    _ => 3,
                }),
                _ => {
                    if action == 2 {
                        std::thread::sleep(std::time::Duration::from_secs(Prefs::load().delay))
                    }
                    crate::editor::snip(None).map(|_| ())
                }
            };
            if let Err(e) = result {
                msg(null_mut(), &e)
            }
        });
    if let Err(e) = worker {
        msg(h, &format!("启动失败，{e}"))
    }
}
const POP_W: i32 = 308;
const POP_H: i32 = 466;
struct Popup {
    cfg: Prefs,
    active: bool,
    states: [State; 2],
    mouse: P,
    focus: Option<usize>,
}
impl Popup {
    fn draw(&self, db: &mut Dib, k: Scale) -> Vec<(usize, R)> {
        let mut u = Ui::new(db, k, &self.cfg, self.mouse, self.focus);
        let c = u.c;
        let key = &self.cfg.keys[0];
        u.rect(r(0, 0, POP_W, POP_H), c.paper);
        u.rect(r(0, 0, POP_W, 68), c.layer);
        u.rect(r(0, 68, POP_W, 1), c.edge);
        u.d.logo(k.b(r(20, 17, 38, 38)));
        u.ib(10, r(260, 16, 32, 32), "x", false);
        u.tx(r(70, 9, 185, 28), APP_NAME, 16, c.ink, true, LEFT);
        u.lamp(
            p(75, 46),
            if self.active { c.running } else { c.danger },
            c.edge,
        );
        u.tx(
            r(86, 34, 204, 24),
            if self.active {
                "正在托盘运行"
            } else {
                "快捷键未启用"
            },
            12,
            c.muted,
            false,
            LEFT,
        );
        let mut y = 68;
        let time_label = format!("{} 秒后截图", self.cfg.delay);
        let label = if self.active {
            format!("释放 {key}")
        } else {
            format!("重新注册 {key}")
        };
        for (id, icon, name) in [
            (1, "scan", "截图"),
            (2, "timer", time_label.as_str()),
            (3, "keyboard", label.as_str()),
            (8, "power", "登录时自动启动"),
            (9, "monitor", "桌面图标"),
            (4, "sparkles", "识字与 AI"),
            (5, "settings", "设置"),
            (7, "circle-help", "使用帮助"),
            (6, "log-out", concat!("退出", env!("HIGLO_PRODUCT_NAME"))),
        ] {
            if matches!(id, 1 | 8 | 4 | 6) {
                u.rect(r(15, y, POP_W - 30, 1), c.line);
                y += 7
            }
            let b = r(8, y, POP_W - 16, 39);
            let hot = u.reg(id, b);
            let ink = if id == 1 {
                u.key(b, KeyState::Execute(hot))
            } else {
                if hot {
                    u.round(b, 4, c.hover);
                }
                if id == 6 {
                    c.danger
                } else {
                    c.text
                }
            };
            u.icon(r(17, y, 28, 39), icon, ink, 18);
            u.tx(
                r(55, y, if matches!(id, 1 | 8 | 9) { 161 } else { 236 }, 39),
                name,
                14,
                ink,
                id == 1,
                LEFT,
            );
            if id == 1 {
                u.tx(r(133, y, 152, 39), key, 13, c.on, true, RIGHT)
            }
            if id == 8 || id == 9 {
                let st = self.states[id - 8];
                u.toggle(
                    id,
                    r(246, y + 9, 38, 21),
                    st == State::On,
                    st != State::Foreign,
                );
                if st != State::Foreign {
                    u.hits.pop();
                }
            }
            y += 39;
            if matches!(id, 3 | 9 | 7) {
                y += 4
            }
        }
        u.hits
    }
}
fn popup(at: P, active: bool) -> Res<usize> {
    let k = Scale::at(at, POP_W, POP_H);
    let area = r(
        at.x - k.n(POP_W) + k.n(14),
        at.y - k.n(POP_H) - k.n(6),
        k.n(POP_W),
        k.n(POP_H),
    )
    .fit(workarea(at).grow(-5));
    let mut db = Dib::new(area.w, area.h)?;
    let w = panel(
        "HigloCaptureTrayMenu",
        app_title!("托盘"),
        area,
        k.n(8),
        true,
    )?;
    let mut model = Popup {
        cfg: Prefs::load(),
        active,
        states: [links::status(true), links::status(false)],
        mouse: p(-1, -1),
        focus: None,
    };
    let mut hits = model.draw(&mut db, k);
    w.show();
    db.present(w.0);
    while let Some(m) = next() {
        match m.message {
            CLOSE | DEACTIVATE => break,
            WM_MOUSEMOVE => {
                let q = k.logical(point(m.lParam));
                if hit(&hits, q) == hit(&hits, model.mouse) && model.focus.is_none() {
                    continue;
                }
                model.mouse = q;
                model.focus = None;
                pointer(if hit(&hits, q).is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                });
                hits = model.draw(&mut db, k)
            }
            WM_LBUTTONUP => return Ok(hit(&hits, k.logical(point(m.lParam))).unwrap_or_default()),
            WM_KEYDOWN => match m.wParam as u16 {
                VK_ESCAPE => break,
                VK_UP | VK_DOWN | VK_TAB => {
                    model.focus = next_focus(
                        &hits,
                        model.focus,
                        m.wParam == VK_UP as usize || down(VK_SHIFT),
                    );
                    model.mouse = p(-1, -1);
                    hits = model.draw(&mut db, k)
                }
                VK_RETURN | VK_SPACE => return Ok(model.focus.unwrap_or(1)),
                _ => continue,
            },
            REPAINT => (),
            _ => {
                dispatch(&m);
                continue;
            }
        }
        db.present(w.0);
    }
    Ok(0)
}
fn menu(at: P, active: bool) {
    if !find("HigloCaptureTrayMenu").is_null() {
        return;
    }
    std::thread::spawn(move || match popup(at, active) {
        Ok(0) => (),
        Ok(a) => {
            let h = find(CLASS);
            if !h.is_null() {
                unsafe {
                    PostMessageW(h, COMMAND_MENU, a, 0);
                }
            }
        }
        Err(e) => msg(null_mut(), &e),
    });
}
pub fn run() -> Res<()> {
    unsafe {
        let previous = find(CLASS);
        if !previous.is_null() {
            PostMessageW(previous, ACTIVATE, 0, 0);
            return Ok(());
        }
        let w = Window::new(CLASS, APP_NAME, r(0, 0, 0, 0), WS_POPUP, WS_EX_TOOLWINDOW)?;
        let h = w.0;
        RESTART.store(
            RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            Ordering::Relaxed,
        );
        let cfg = Prefs::load();
        let mut key = cfg.keys[0].clone();
        let mut id = 1;
        let mut hot = bind(h, id, &key);
        let label = |k: &str, active: bool| {
            format!("{APP_NAME} · {k}{}", if active { "" } else { " 未注册" })
        };
        let conflict = |s: &str| {
            format!("{s} 已被微信或其他程序占用。可点托盘图标截图，或在设置中更改快捷键。")
        };
        let welcome = if !hot {
            conflict(&key)
        } else if cfg.quiet {
            String::new()
        } else {
            format!("按 {key} 或点击托盘图标开始截图。")
        };
        if !notify(h, NIM_ADD, hot, &welcome, &key) {
            if hot {
                UnregisterHotKey(h, id);
            }
            return Err(fail("无法创建系统托盘图标"));
        }
        w.title(&if hot {
            label(&key, true)
        } else {
            format!("{APP_NAME} · {key} 已占用")
        });
        while let Some(m) = next() {
            let action = match m.message {
                WM_HOTKEY if hot && m.wParam == id as usize => 1,
                ACTIVATE => 1,
                CLOSE => 6,
                COMMAND_MENU => m.wParam,
                DISPLAY_MENU => {
                    menu(p(m.wParam as i32, m.lParam as i32), hot);
                    0
                }
                TRAY_EVENT => match m.lParam as u32 {
                    WM_LBUTTONUP => 1,
                    WM_RBUTTONUP | WM_CONTEXTMENU => {
                        menu(cursor(), hot);
                        0
                    }
                    _ => 0,
                },
                RESTORE => {
                    notify(h, NIM_ADD, hot, "", &key);
                    0
                }
                REBIND => {
                    let mut current = Prefs::load();
                    let mut note = String::new();
                    if current.keys[0] != key {
                        let alt = 3 - id;
                        if bind(h, alt, &current.keys[0]) {
                            if hot {
                                UnregisterHotKey(h, id);
                            }
                            hot = true;
                            id = alt;
                            key = current.keys[0].clone();
                        } else {
                            note = conflict(&current.keys[0]);
                            current.keys[0] = key.clone();
                            if let Err(e) = current.store() {
                                msg(h, &e)
                            }
                        }
                        notify(h, NIM_MODIFY, hot, &note, &key);
                        w.title(&label(&key, hot));
                    }
                    0
                }
                _ => {
                    dispatch(&m);
                    0
                }
            };
            match action {
                1 | 2 | 4 | 5 | 7 => launch(h, action),
                3 => {
                    let note = if hot {
                        UnregisterHotKey(h, id);
                        hot = false;
                        format!("已释放 {key}，可在托盘菜单重新注册。")
                    } else {
                        hot = bind(h, id, &key);
                        if hot {
                            format!("{key} 已就绪。")
                        } else {
                            conflict(&key)
                        }
                    };
                    notify(h, NIM_MODIFY, hot, &note, &key);
                    w.title(&label(&key, hot));
                }
                6 => break,
                8 | 9 => {
                    let startup = action == 8;
                    if let Err(e) = links::toggle(startup, links::status(startup) != State::On) {
                        msg(h, &e)
                    }
                    let panel = find("HigloCaptureSettings");
                    if !panel.is_null() {
                        PostMessageW(panel, crate::settings::SET_PAGE, 0, 0);
                    }
                }
                _ => (),
            }
        }
        if hot {
            UnregisterHotKey(h, id);
        }
        notify(h, NIM_DELETE, false, "", &key);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_layout() {
        let mut d = Dib::new(POP_W, POP_H).unwrap();
        let m = Popup {
            cfg: Prefs::default(),
            active: true,
            states: [State::On; 2],
            mouse: p(60, 92),
            focus: None,
        };
        let hits = m.draw(&mut d, Scale(1.));
        assert_eq!(hits.len(), 10);
        assert_eq!(hit(&hits, p(60, 92)), Some(1));
        crate::verification::write("tray.png", &d.extract(d.area()).unwrap())
    }
}
