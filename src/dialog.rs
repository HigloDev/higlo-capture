use crate::{
    ai::{self, Config},
    geom::*,
    prefs::{Prefs, FAMILIES},
    ui::*,
    win::*,
    Frame, Res,
};

pub fn menu(h: HWND, items: &[(usize, &str)], pt: P) -> usize {
    unsafe {
        let m = CreatePopupMenu();
        for &(id, label) in items {
            AppendMenuW(
                m,
                if id == 0 { MF_SEPARATOR } else { MF_STRING },
                id,
                wide(label).as_ptr(),
            );
        }
        SetForegroundWindow(h);
        let id = TrackPopupMenu(
            m,
            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            h,
            null(),
        );
        DestroyMenu(m);
        PostMessageW(h, WM_NULL, 0, 0);
        id as usize
    }
}

// Requests always start on Cancel. The URL, model and prompt can be inspected even
// when long, and caller-provided text never replaces the fixed description.
struct Request<'a> {
    ai: bool,
    test: bool,
    details: &'a str,
}
fn consent_draw(
    d: &mut Dib,
    k: Scale,
    prefs: &Prefs,
    req: &Request,
    q: P,
    selected: Option<usize>,
) -> Vec<(usize, R)> {
    let mut u = Ui::new(d, k, prefs, q, selected);
    let c = u.c;
    u.rect(r(0, 0, 564, 416), c.paper);
    u.round(r(25, 24, 44, 44), 5, DISPLAY);
    u.icon(r(25, 24, 44, 44), "shield-check", READING, 25);
    u.legend(
        r(83, 27, 438, 35),
        if req.test {
            "用一张测试图验证看图能力？"
        } else if req.ai {
            "允许向视觉模型发送选区吗？"
        } else {
            "允许 MCP 客户端获取屏幕区域吗？"
        },
        18,
        c.ink,
        true,
    );
    u.ib(1, r(518, 12, 34, 34), "x", false);
    u.tx(
        r(26, 80, 517, 32),
        if req.test {
            "只会发送程序生成的纯色图。不会截取屏幕，服务商可能计费。"
        } else if req.ai {
            "将发送当前选区图片和问题。请先核对接收地址和画面。"
        } else {
            "点击允许后，会立即截取下列区域，返回给发起请求的客户端。"
        },
        14,
        c.muted,
        false,
        LEFT,
    );
    u.border(r(26, 121, 512, 174), 5, c.edge, c.paper);
    u.tx(
        r(39, 132, 484, 150),
        req.details,
        14,
        c.text,
        false,
        DT_WORDBREAK | DT_EDITCONTROL,
    );
    u.icon(r(24, 301, 23, 36), "lock", c.ink, 17);
    u.tx(
        r(54, 301, 476, 36),
        "仅此一次。取消后不会发送。",
        13,
        c.muted,
        false,
        LEFT,
    );
    u.rect(r(0, 340, 564, 76), c.layer);
    u.rect(r(0, 340, 564, 1), c.line);
    u.button(2, r(270, 354, 115, 39), "", "取消", false);
    u.button(
        3,
        r(396, 354, 142, 39),
        if req.ai { "send-horizontal" } else { "scan" },
        if req.test {
            "开始测试"
        } else if req.ai {
            "允许发送"
        } else {
            "允许截图"
        },
        true,
    );
    u.hits
}
pub fn consent(ai: bool, details: &str) -> bool {
    consent_window(ai, false, details).unwrap_or(false)
}
fn consent_window(ai: bool, test: bool, details: &str) -> Res<bool> {
    let cfg = Prefs::load();
    let req = Request { ai, test, details };
    let pos = cursor();
    let k = Scale::at(pos, 564, 416);
    let b = k.centered(pos, 564, 416);
    let font = Font::styled(k.n(cfg.size), FAMILIES[cfg.font], cfg.weight, false, false);
    let w = panel(
        "HigloCapturePermission",
        app_title!("确认"),
        b,
        k.n(9),
        true,
    )?;
    let h = w.0;
    dark(h, cfg.dark());
    let field = child(
        h,
        "EDIT",
        details,
        k.b(r(39, 132, 486, 150)),
        (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32 | WS_VSCROLL,
        217,
        font.handle(),
    );
    if field.is_null() {
        return Err(fail("无法显示授权详情"));
    }
    let mut db = Dib::new(b.w, b.h)?;
    let mut q = p(-1, -1);
    let mut selected = Some(2);
    let mut hits = consent_draw(&mut db, k, &cfg, &req, q, selected);
    w.show();
    db.present(h);
    let mut start = None;
    while let Some(m) = next() {
        let pt = k.logical(point(m.lParam));
        let action = match m.message {
            CLOSE => return Ok(false),
            WM_MOUSEMOVE if m.hwnd == h => {
                if hit(&hits, q) == hit(&hits, pt) {
                    continue;
                }
                q = pt;
                pointer(if hit(&hits, pt).is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                });
                None
            }
            WM_LBUTTONDOWN if m.hwnd == h => {
                start = hit(&hits, pt);
                if start.is_none() && pt.y < 75 {
                    drag(h)
                }
                None
            }
            WM_LBUTTONUP if m.hwnd == h => start.take().filter(|i| Some(*i) == hit(&hits, pt)),
            WM_KEYDOWN if m.wParam == VK_ESCAPE as usize => return Ok(false),
            WM_KEYDOWN if m.wParam == VK_TAB as usize => {
                selected = if selected == Some(3) {
                    Some(2)
                } else {
                    Some(3)
                };
                None
            }
            WM_KEYDOWN if m.hwnd == h && matches!(m.wParam as u16, VK_RETURN | VK_SPACE) => {
                selected
            }
            REPAINT => {
                db.present(h);
                continue;
            }
            _ => {
                dispatch(&m);
                continue;
            }
        };
        if let Some(id) = action {
            return Ok(id == 3);
        }
        hits = consent_draw(&mut db, k, &cfg, &req, q, selected);
        db.present(h)
    }
    Ok(false)
}
pub fn vision(_owner: HWND, f: Frame, prompt: &str) -> Res<String> {
    let cfg = Config::load()?;
    let info =
        format!(
        "接收地址    {}\r\n服务    {} · {}\r\n模型    {}\r\n选区    {} × {} px\r\n\r\n问题\r\n{}",
        cfg.url, cfg.provider.label(),cfg.protocol.label(),
        cfg.model,
        f.width(),
        f.height(),
        prompt
    );
    if !consent(true, &info) {
        return Err("已取消发送。".into());
    }
    waiting(cfg, f, prompt.to_owned(), "正在分析选区…")
}

pub fn probe(cfg: Config) -> Res<String> {
    const QUESTION: &str = "整张图是哪一种颜色？请只用中文回答一个颜色词，不要解释。";
    let info=format!("接收地址    {}\r\n服务    {} · {}\r\n模型    {}\r\n图片    程序生成的 128 × 128 px 纯色图\r\n\r\n问题\r\n{QUESTION}",cfg.url,cfg.provider.label(),cfg.protocol.label(),cfg.model);
    if !consent_window(true, true, &info)? {
        return Ok("已取消测试，未发送图片。".into());
    }
    // Do not tell the model which color is in the test image.
    let choice = windows::core::GUID::new()
        .map_err(|_| "无法生成测试图")?
        .data1
        % 4;
    let (pixel, name) = match choice {
        0 => ([0, 0, 255, 255], "红"),
        1 => ([0, 255, 0, 255], "绿"),
        2 => ([255, 0, 0, 255], "蓝"),
        _ => ([0, 255, 255, 255], "黄"),
    };
    let f = Frame::from_dib(128, 128, pixel.repeat(128 * 128))?;
    let answer = waiting(cfg, f, QUESTION.to_owned(), "正在测试看图能力…")?;
    let text = answer
        .trim_matches(['。', '.', ' ', '\n', '\r', '*', '！'])
        .trim_end_matches('色');
    if text == name {
        Ok(format!(
            "测试通过 · 已识别{name}色，点击「保存并启用」即可使用。"
        ))
    } else {
        Err("服务已回应，但颜色校验未通过。请检查模型的看图能力。".into())
    }
}

fn waiting(cfg: Config, f: Frame, question: String, message: &str) -> Res<String> {
    let prefs = Prefs::load();
    let pos = cursor();
    let k = Scale::at(pos, 354, 86);
    let b = k.centered(pos, 354, 86);
    let window = panel("HigloCaptureWait", app_title!("正在分析"), b, k.n(7), true)?;
    let mut db = Dib::new(b.w, b.h)?;
    let mut u = Ui::<usize>::new(&mut db, k, &prefs, p(-1, -1), None);
    let c = u.c;
    u.rect(r(0, 0, 354, 86), c.paper);
    u.round(r(18, 21, 44, 44), 5, DISPLAY);
    u.icon(r(18, 21, 44, 44), "sparkles", c.accent, 23);
    u.tx(r(77, 12, 260, 31), message, 16, c.ink, true, LEFT);
    u.tx(
        r(77, 43, 264, 29),
        "Esc 关闭等待，已发出的请求仍会处理。",
        12,
        c.muted,
        false,
        LEFT,
    );
    window.show();
    db.present(window.0);
    if unsafe { SetTimer(window.0, 1, 85, None) } == 0 {
        return Err(fail("无法显示请求进度"));
    }
    let job = std::thread::spawn(move || ai::ask(&cfg, &f, &question));
    while !job.is_finished() {
        let Some(m) = next() else {
            return Err("已关闭等待窗口。".into());
        };
        if m.message == CLOSE || m.message == WM_KEYDOWN && m.wParam as u16 == VK_ESCAPE {
            return Err("已关闭等待窗口，模型请求已发出。".into());
        }
        if m.message == REPAINT {
            db.present(window.0)
        } else {
            dispatch(&m)
        }
    }
    job.join().map_err(|_| "模型调用异常")?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirm_default_is_refuse() {
        let mut db = Dib::new(564, 416).unwrap();
        let mut cfg = Prefs::default();
        for ai in [false, true] {
            let r = Request {
                ai,
                test: false,
                details: if ai {
                    "接收地址    http://127.0.0.1:11434/v1/chat/completions\r\n模型    fixture-only\r\n选区    672 × 242 px\r\n\r\n问题\r\n请提取今天的会议安排。"
                } else {
                    "左上角    (100, 100)\r\n宽度    672 px\r\n高度    242 px"
                },
            };
            let cancel = Some(2);
            let hits = consent_draw(&mut db, Scale(1.), &cfg, &r, p(-1, -1), cancel);
            assert_eq!(hit(&hits, p(300, 370)), cancel);
            assert_ne!(hit(&hits, p(460, 370)), cancel);
            crate::verification::write(
                if ai {
                    "ai-confirm.png"
                } else {
                    "mcp-confirm.png"
                },
                &db.extract(db.area()).unwrap(),
            );
            cfg.theme = 1;
        }
    }
}
