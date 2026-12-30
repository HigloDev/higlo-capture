//! The preferences window is a native panel. Only editable fields are child controls.
use crate::{
    geom::*,
    links::{self, State},
    paint::COLORS,
    prefs::*,
    providers::{Config, Profiles, Protocol, Provider},
    ui::*,
    win::*,
    Res,
};

const WIDTH: i32 = 956;
const HEIGHT: i32 = 716;
const X: i32 = 246;
const RIGHT_X: i32 = 910;
const W: i32 = RIGHT_X - X;
const CLASS: &str = "HigloCaptureSettings";
pub const SET_PAGE: u32 = WM_APP + 93;
const PAGES: [(&str, &str); 9] = [
    ("常规与启动", "power"),
    ("截图与标注", "scan"),
    ("外观与字体", "case-sensitive"),
    ("快捷键", "keyboard"),
    ("保存与复制", "save"),
    ("贴图", "pin"),
    ("识字与 AI", "sparkles"),
    ("MCP 连接", "plug"),
    (concat!("关于", env!("HIGLO_PRODUCT_NAME")), "info"),
];
const MAPPING: [(&str, &str); 6] = [
    ("screen_info", "桌面尺寸和配置状态，不读取屏幕内容"),
    ("capture_selection", "手动框选并确认，返回选区图片"),
    ("ocr_selection", "本机识字，只返回识别文字"),
    ("qr_selection", "本机解析二维码，不打开链接"),
    ("analyze_selection", "单独确认模型请求，只返回回答"),
    ("capture_region", "按指定位置截图，需要本人确认"),
];
const WEIGHTS: [&str; 4] = ["常规 400", "中等 500", "半粗 600", "粗体 700"];
const ALIGN: [&str; 3] = ["左对齐", "居中", "右对齐"];
const FORMAT_NAMES: [&str; 3] = ["PNG · 无损", "JPEG", "WebP · 无损"];
const LANG: [&str; 3] = ["简体中文", "English", "跟随系统"];
const DELAYS: [&str; 4] = ["1 秒", "3 秒", "5 秒", "10 秒"];
const NAMES: [&str; 4] = ["全局截图", "贴图", "滚动截图", "提取文字"];
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Act {
    Page(usize),
    Field(usize),
    Close,
    Reset,
    ResetFonts,
    ResetKeys,
    Startup,
    Shortcut,
    Quiet,
    Delay,
    Lens,
    Coords,
    Handles,
    Dim,
    Line(usize),
    Color(usize),
    Repeat,
    Theme(usize),
    FontTab(bool),
    Typeface,
    Size,
    Weight,
    Spacing,
    Motion,
    Align,
    Italic,
    Underline,
    Bg,
    Shadow,
    Key(usize),
    Format,
    Quality,
    CopyDone,
    PinTop,
    PinShadow,
    Opacity,
    Zoom,
    Lang,
    Protect,
    Service(Provider),
    Wire(Protocol),
    Auth,
    DefaultModel,
    Forget,
    Check,
    Save,
    Json,
    Toml,
    Try,
    Tray,
    Scroll,
    Help,
}
use Act::*;
#[derive(Clone)]
struct Model {
    page: usize,
    cfg: Prefs,
    text: bool,
    record: Option<usize>,
    scroll: i32,
    limit: i32,
    links: [State; 2],
    hot: bool,
    running: bool,
    fields: [String; 3],
    profiles: Profiles,
    draft: Config,
    key_typed: bool,
    boxes: [Option<R>; 4],
    notice: String,
    problem: bool,
    focus: Option<Act>,
    mouse: P,
}
fn mcp_config(toml: bool) -> String {
    let exe = std::env::current_exe()
        .unwrap_or_else(|_| "HigloCapture.exe".into())
        .to_string_lossy()
        .into_owned();
    if toml {
        format!(
            "[mcp_servers.higlo-capture]\ncommand = {}\nargs = [\"--mcp\"]",
            serde_json::json!(exe)
        )
    } else {
        serde_json::to_string_pretty(
            &serde_json::json!({"mcpServers":{"higlo-capture":{"command":exe,"args":["--mcp"]}}}),
        )
        .unwrap()
    }
}
impl Model {
    fn new(page: usize, cfg: Prefs) -> Self {
        let (profiles, notice) = match Profiles::read() {
            Ok(p) => (p, String::new()),
            Err(e) => (Profiles::default(), e),
        };
        let model = profiles.get(profiles.active.unwrap_or(Provider::DeepSeek));
        let fields = [cfg.prefix.clone(), model.url.clone(), model.model.clone()];
        let mut s = Self {
            page: page.min(8),
            cfg,
            text: false,
            record: None,
            scroll: 0,
            limit: 0,
            links: [State::Off; 2],
            hot: false,
            running: false,
            fields,
            profiles,
            draft: model,
            key_typed: false,
            boxes: [None; 4],
            problem: !notice.is_empty(),
            notice,
            focus: None,
            mouse: p(-1, -1),
        };
        s.sync_status();
        s
    }
    fn dirty(&self) -> bool {
        let original = self.profiles.get(self.draft.provider);
        self.key_typed
            || self.fields[1] != original.url
            || self.fields[2] != original.model
            || self.draft.protocol != original.protocol
            || self.draft.claude_bearer != original.claude_bearer
    }
    fn set_field(&self, h: HWND, i: usize) {
        unsafe {
            let edit = GetDlgItem(h, 200 + i as i32);
            SetWindowTextW(edit, wide(&self.fields[i]).as_ptr());
            SendMessageW(edit, 0x00cd, 0, 0); // EM_EMPTYUNDOBUFFER
        }
    }
    fn select_profile(&mut self, h: HWND, provider: Provider) {
        self.draft = self.profiles.get(provider);
        self.fields[1] = self.draft.url.clone();
        self.fields[2] = self.draft.model.clone();
        self.set_field(h, 1);
        self.set_field(h, 2);
        self.key_typed = false;
        self.focus = None;
        unsafe {
            let key = GetDlgItem(h, 203);
            SetWindowTextW(key, wide("").as_ptr());
            SendMessageW(key, 0x00cd, 0, 0);
        }
    }
    fn candidate(&self, h: HWND) -> Res<Config> {
        use zeroize::Zeroizing;
        let mut cfg = self.draft.clone();
        let custom = cfg.provider == Provider::Custom;
        let mut key = Zeroizing::new(String::new());
        unsafe {
            if custom {
                cfg.url = cfg.protocol.complete(&read_edit(GetDlgItem(h, 201)))
            }
            cfg.model = read_edit(GetDlgItem(h, 202)).trim().to_owned();
            if cfg.provider != Provider::Ollama {
                let edit = GetDlgItem(h, 203);
                let n = GetWindowTextLengthW(edit);
                if n > 4096 {
                    return Err("Key 过长，请确认填写内容。".into());
                }
                let mut buf = Zeroizing::new(vec![0; n as usize + 1]);
                let got = GetWindowTextW(edit, buf.as_mut_ptr(), n + 1);
                if got != n {
                    return Err("无法读取 Key，请重新填写。".into());
                }
                *key = String::from_utf16(&buf[..got as usize]).map_err(|_| "Key 格式无效。")?;
            }
        }
        cfg.prepared(&key)
    }

    fn draw_ai(&self, u: &mut Ui<Act>, boxes: &mut [Option<R>; 4], k: Scale, mut y: i32) -> i32 {
        let c = u.c;
        let cfg = &self.draft;
        let provider = cfg.provider;
        let custom = provider == Provider::Custom;
        let local = provider == Provider::Ollama;
        let more = self.step();
        let profile = self
            .profiles
            .active
            .map(|p| format!("正在使用  {}", p.label()))
            .unwrap_or_else(|| "尚未启用".to_owned());
        u.rect(r(X, y + 8, 3, 12), c.accent);
        u.tx(r(X + 12, y, W - 12, 28), "视觉模型", 14, c.ink, true, LEFT);
        u.tx(
            r(X + 218, y, W - 218, 28),
            &profile,
            13,
            c.muted,
            false,
            RIGHT,
        );
        y += 34;
        for (i, v) in Provider::ALL.into_iter().enumerate() {
            let b = r(X + (i as i32 % 4) * 168, y + (i as i32 / 4) * 47, 160, 39);
            let on = provider == v;
            let hot = u.reg(Service(v), b);
            let ink = u.key(
                b,
                if on {
                    KeyState::Down
                } else if hot {
                    KeyState::Hover
                } else {
                    KeyState::Plain
                },
            );
            let label = if v == Provider::Anthropic {
                "Anthropic"
            } else {
                v.label()
            };
            u.tx(b, label, 14, ink, on, CENTER);
            if on && self.cfg.size <= 16 {
                u.icon(r(b.right() - 26, b.y, 19, b.h), "check", ink, 15)
            }
        }
        y += 96;
        macro_rules! edit {
            ($idx:expr,$b:expr,$preview:expr,$placeholder:expr) => {{
                let b = $b;
                let height = 22 + more.min(10);
                let field = r(b.x + 12, b.y + (b.h - height) / 2, b.w - 24, height);
                if field.y >= 58 && field.bottom() < HEIGHT - 3 {
                    boxes[$idx] = Some(k.b(field));
                    u.reg(Field($idx), b);
                }
                let border = if self.focus == Some(Field($idx)) || b.contains(self.mouse) {
                    c.focus
                } else {
                    c.edge
                };
                u.border(b, 8, border, c.paper);
                let preview: &str = $preview;
                if preview.is_empty() {
                    u.tx(field, $placeholder, 14, c.quiet, false, LEFT);
                } else {
                    u.tx(field, preview, 14, c.text, false, LEFT);
                }
            }};
        }
        if custom {
            for (i, p) in Protocol::ALL.into_iter().enumerate() {
                let b = r(X + i as i32 * 224, y, 216, 36);
                let on = p == cfg.protocol;
                let hot = u.reg(Wire(p), b);
                u.round(
                    b,
                    4,
                    if on {
                        c.active
                    } else if hot {
                        c.hover
                    } else {
                        c.layer
                    },
                );
                u.tx(
                    b,
                    p.label(),
                    14,
                    if on { c.on_active } else { c.muted },
                    on,
                    CENTER,
                );
            }
            y += 47;
            u.tx(r(X, y, 105, 40), "接口地址", 14, c.ink, false, LEFT);
            edit!(
                1,
                r(X + 106, y, W - 106, 40),
                &self.fields[1],
                "https://example.com/v1  或完整接口地址"
            );
            y += 49;
            if cfg.protocol == Protocol::Messages {
                u.tx(r(X, y, 100, 36), "认证方式", 14, c.ink, false, LEFT);
                let b = r(X + 106, y, W - 106, 36);
                let hot = u.reg(Auth, b);
                u.round(b, 8, if hot { c.hover } else { c.layer });
                u.tx(
                    r(b.x + 12, y, b.w - 52, b.h),
                    if cfg.claude_bearer {
                        "Authorization · Bearer"
                    } else {
                        "x-api-key · Claude 标准"
                    },
                    14,
                    c.text,
                    false,
                    LEFT,
                );
                u.icon(r(b.right() - 35, y, 27, b.h), "refresh-cw", c.muted, 15);
                y += 45;
            }
        } else {
            u.round(r(X, y, W, 38), 4, c.layer);
            u.icon(r(X + 10, y, 24, 38), "lock", c.muted, 15);
            u.tx(
                r(X + 41, y, W - 216, 38),
                &self.fields[1],
                12,
                c.muted,
                false,
                LEFT,
            );
            u.tx(
                r(RIGHT_X - 176, y, 162, 38),
                cfg.protocol.label(),
                12,
                c.ink,
                true,
                RIGHT,
            );
            y += 51;
        }
        if !local {
            let saved = cfg.has_key() || cfg.uses_legacy();
            let hint = if self.key_typed {
                "填写后请保存"
            } else if cfg.has_key() {
                "已加密保存 · 留空沿用"
            } else if cfg.uses_legacy() {
                "沿用旧版环境变量"
            } else if custom {
                "可选 · 以服务要求为准"
            } else {
                "只需填写该服务的 Key"
            };
            u.tx(r(X, y, 102, 40), "API Key", 14, c.ink, true, LEFT);
            edit!(3, r(X + 106, y, W - 106, 40), "", "粘贴 API Key");
            y += 43;
            u.icon(r(X + 106, y, 22, 26), "shield-check", c.ink, 15);
            u.tx(r(X + 131, y, W - 217, 26), hint, 12, c.muted, false, LEFT);
            if saved {
                let b = r(RIGHT_X - 83, y, 83, 26);
                let hot = u.reg(Forget, b);
                u.tx(
                    b,
                    "移除 Key",
                    12,
                    if hot { c.danger } else { c.muted },
                    false,
                    RIGHT,
                );
            }
            y += 34;
        }
        u.tx(r(X, y, 102, 40), "模型名称", 14, c.ink, false, LEFT);
        let changed_model = !custom && self.fields[2] != provider.preset().model;
        edit!(
            2,
            r(
                X + 106,
                y,
                W - 106 - if changed_model { 126 } else { 0 },
                40
            ),
            &self.fields[2],
            "填写视觉模型名"
        );
        if changed_model {
            u.button(
                DefaultModel,
                r(RIGHT_X - 116, y, 116, 40),
                "",
                "恢复推荐",
                false,
            )
        }
        y += 51;
        let help = match provider {
            Provider::OpenCode => "使用 OpenCode 按量计费接口。有 Go 订阅可选「OpenCode Go」。",
            Provider::OpenCodeGo => "Go 订阅适用于编程代理，普通请求可能受限。不会改走按量接口。",
            Provider::Ollama => "请先在本机启动 Ollama 并安装所选视觉模型，无需填写 Key。",
            Provider::Custom => "支持基础地址或完整路径。更换地址、协议或认证方式需重新填写 Key。",
            _ => "Key 由当前 Windows 账户加密保存。每次发送图片前都会请你确认。",
        };
        u.tx(r(X, y, W, 30), help, 13, c.muted, false, LEFT);
        y += 39;
        u.button(Check, r(X, y, 162, 40), "sparkles", "测试看图", false);
        u.button(
            Save,
            r(RIGHT_X - 176, y, 176, 40),
            "check",
            "保存并启用",
            true,
        );
        y += 56;
        u.rect(r(X, y, W, 1), c.line);
        y + 10
    }
    fn sync_status(&mut self) {
        self.links = [links::status(true), links::status(false)];
        let h = find("HigloCaptureResident");
        self.running = !h.is_null();
        self.hot =
            self.running && !read_edit(h).contains("已占用") && !read_edit(h).contains("未注册");
    }
    fn go(&mut self, page: usize) {
        self.page = page.min(8);
        self.focus = None;
        self.record = None;
        self.scroll = 0;
        self.notice.clear();
        if page == 0 {
            self.sync_status()
        }
    }
    fn step(&self) -> i32 {
        (self.cfg.size * self.cfg.spacing / 100 - 22).max(0)
    }
    // Recessed status panel. The paired rows separate the readout from the tray key.
    fn status_plate(u: &mut Ui<'_, Act>, b: R, end: i32) {
        u.border(b, 5, 0x10110f, u.c.display);
        let cy = b.mid().y;
        for i in 0..18 {
            let x = end - i * 7 - if i >= 9 { 6 } else { 0 };
            for j in -3..=3 {
                let hole = r(x, cy + j * 7 - 2, 4, 4);
                u.d.ellipse(u.k.b(hole.by(0, 1)), 0x3c3d39, 0.);
                u.d.ellipse(u.k.b(hole), 0x11120f, 0.);
            }
        }
    }

    fn draw(&mut self, d: &mut Dib, k: Scale) -> Vec<(Act, R)> {
        let a = &self.cfg;
        let mut u = Ui::new(d, k, a, self.mouse, self.focus);
        let c = u.c;
        let more = self.step();
        u.rect(r(0, 0, WIDTH, HEIGHT), c.paper);
        u.rect(r(0, 54, 211, HEIGHT - 54), c.layer);
        u.rect(r(210, 54, 1, HEIGHT - 54), c.edge);
        for (i, (title, name)) in PAGES.iter().enumerate() {
            let b = r(13, 73 + i as i32 * 48, 185, 43);
            let sel = i == self.page;
            let hover = u.reg(Page(i), b);
            if sel || hover {
                u.round(b, 4, if sel { c.active } else { c.hover })
            }
            if sel {
                u.rect(r(b.right() - 15, b.mid().y - 7, 3, 14), c.needle);
            }
            let color = if sel { c.on_active } else { c.text };
            u.icon(r(22, b.y, 27, b.h), name, color, 17);
            u.tx(r(57, b.y, 122, b.h), title, 14, color, sel, LEFT)
        }
        u.rect(r(22, 639, 165, 1), c.edge);
        u.lamp(
            p(31, 664),
            if self.running && self.hot {
                c.running
            } else {
                c.quiet
            },
            c.line,
        );
        u.tx(
            r(43, 650, 156, 28),
            if !self.running {
                "未在托盘运行"
            } else if self.hot {
                "快捷键已启用"
            } else {
                "快捷键未启用"
            },
            12,
            c.muted,
            false,
            LEFT,
        );
        u.legend(
            r(27, 679, 175, 24),
            &format!("Higlo Capture   {}", env!("CARGO_PKG_VERSION")),
            12,
            c.quiet,
            false,
        );
        let mut y = 125 - self.scroll;
        let row = if self.page == 7 { 44 } else { 53 } + more;
        let detail = 65 + more;
        let mut boxes = [None; 4];
        macro_rules! section {
            ($s:expr) => {{
                u.rect(r(X, y + 9, 3, 12), c.accent);
                u.tx(r(X + 12, y, W - 12, 30), $s, 14, c.ink, true, LEFT);
                y += 34;
            }};
        }
        macro_rules! entry {
            ($title:expr,$note:expr,$width:expr) => {{
                let note: &str = $note;
                let h = if note.is_empty() { row } else { detail };
                let yy = y;
                y += h;
                if !note.is_empty() {
                    let mid = yy + h / 2;
                    u.tx(
                        r(X, mid - 27, W - $width - 14, 27),
                        $title,
                        14,
                        c.ink,
                        false,
                        LEFT,
                    );
                    u.tx(
                        r(X, mid + 1, W - $width - 14, 26 + more / 2),
                        note,
                        13,
                        c.muted,
                        false,
                        LEFT,
                    )
                } else {
                    u.tx(r(X, yy, W - $width - 14, h), $title, 14, c.ink, false, LEFT)
                }
                u.rect(r(X, y - 1, W, 1), c.line);
                r(RIGHT_X - $width, yy + (h - 34) / 2, $width, 34)
            }};
        }
        macro_rules! toggle {
            ($id:expr,$title:expr,$note:expr,$on:expr,$enabled:expr) => {{
                let z = entry!($title, $note, 40);
                u.toggle($id, r(z.x, z.y + 6, 40, 22), $on, $enabled)
            }};
            ($id:expr,$title:expr,$note:expr,$on:expr) => {
                toggle!($id, $title, $note, $on, true)
            };
        }
        macro_rules! pick {
            ($id:expr,$title:expr,$value:expr,$note:expr) => {{
                let b = entry!($title, $note, 164);
                let hot = u.reg($id, b);
                u.key(
                    b,
                    if hot {
                        KeyState::Hover
                    } else {
                        KeyState::Plain
                    },
                );
                u.tx(
                    r(b.x + 12, b.y, b.w - 40, b.h),
                    $value,
                    14,
                    c.text,
                    false,
                    LEFT,
                );
                u.icon(r(b.right() - 28, b.y, 25, b.h), "chevron-down", c.muted, 15)
            }};
            ($id:expr,$title:expr,$value:expr) => {
                pick!($id, $title, $value, "")
            };
        }
        macro_rules! range {
            ($id:expr,$title:expr,$n:expr,$lo:expr,$hi:expr,$value:expr) => {{
                let b = entry!($title, "", 258);
                u.slider(
                    $id,
                    r(b.x, b.y, 168, 34),
                    ($n - $lo) as f32 / ($hi - $lo) as f32,
                );
                u.tx(r(b.x + 175, b.y, 83, 34), $value, 14, c.ink, true, RIGHT)
            }};
        }
        macro_rules! colors {
            () => {{
                let b = entry!("标注颜色", "", 248);
                for i in 0..8 {
                    u.swatch(
                        Color(i),
                        r(b.x + i as i32 * 31, b.y + 2, 30, 30),
                        i,
                        i == a.color,
                    )
                }
            }};
        }
        macro_rules! value {
            ($title:expr,$s:expr) => {{
                let b = entry!($title, "", 340);
                u.tx(b, $s, 14, c.muted, false, RIGHT)
            }};
        }
        macro_rules! input {
            ($n:expr,$label:expr) => {{
                u.tx(r(X, y, W, 30), $label, 14, c.ink, false, LEFT);
                y += 34;
                let b = r(X, y, W, 42);
                u.border(b, 8, c.edge, c.paper);
                let height = 21 + more.min(10);
                let field = r(X + 12, y + (42 - height) / 2, W - 24, height);
                if field.y >= 58 && field.bottom() < HEIGHT - 3 {
                    boxes[$n] = Some(k.b(field));
                    u.reg(Field($n), b);
                }
                u.tx(field, &self.fields[$n], 14, c.text, false, LEFT);
                y += 56;
            }};
        }
        macro_rules! hint {
            ($s:expr) => {{
                u.icon(r(X, y, 20, 35), "info", c.muted, 16);
                u.tx(r(X + 28, y, W - 28, 35), $s, 13, c.muted, false, LEFT);
                y += 42;
            }};
        }
        match self.page {
            0 => {
                let b = r(X, y, W, 98);
                Self::status_plate(&mut u, b, RIGHT_X - 196);
                u.d.logo(k.b(r(X + 20, y + 19, 60, 60)));
                u.tx(
                    r(X + 98, y + 18, 280, 32),
                    crate::APP_NAME,
                    19,
                    READING,
                    true,
                    LEFT,
                );
                u.lamp(
                    p(X + 103, y + 65),
                    if self.running { LIVE } else { 0x888982 },
                    0x11120f,
                );
                u.tx(
                    r(X + 116, y + 50, 204, 30),
                    if self.running {
                        "正在托盘运行"
                    } else {
                        "仅打开了设置窗口"
                    },
                    13,
                    0xc9cbc1,
                    false,
                    LEFT,
                );
                if self.running {
                    u.button(
                        Tray,
                        r(RIGHT_X - 162, y + 30, 142, 38),
                        "monitor",
                        "查看托盘",
                        false,
                    )
                }
                y += 115;
                section!("启动方式");
                for (i, (id, title, note)) in [
                    (
                        Startup,
                        "登录 Windows 时自动启动",
                        "跟随当前账户登录，启动后常驻托盘。",
                    ),
                    (
                        Shortcut,
                        "在桌面显示启动图标",
                        "程序运行时，双击桌面图标即可截图。",
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let st = self.links[i];
                    toggle!(
                        id,
                        title,
                        if st == State::Foreign {
                            "同名快捷方式指向其他位置，已保留。"
                        } else {
                            note
                        },
                        st == State::On,
                        st != State::Foreign
                    );
                }
                toggle!(
                    Quiet,
                    "安静启动",
                    "登录后不弹出欢迎提示。",
                    a.quiet,
                    self.links[0] == State::On
                );
                y += 18;
                section!("快捷操作");
                let b = entry!(
                    "截图快捷键",
                    if self.running && !self.hot {
                        "快捷键未注册，可以点托盘图标截图。"
                    } else {
                        "也可以单击托盘图标截图。"
                    },
                    163
                );
                u.button(Help, b, "keyboard", &a.keys[0], false);
                pick!(Delay, "延时截图", &format!("{} 秒", a.delay));
                y += 8;
                hint!("偏好自动保存在这台电脑上。");
            }
            1 => {
                section!("选择区域");
                toggle!(
                    Lens,
                    "像素放大镜",
                    "重新框选时，在指针旁显示局部细节。",
                    a.lens
                );
                toggle!(Coords, "显示坐标和色值", "", a.coords, a.lens);
                toggle!(
                    Handles,
                    "显示八个调节手柄",
                    "隐藏后仍可拖动边角调整选区。",
                    a.handles
                );
                range!(Dim, "选区外暗度", a.dim, 15, 80, &format!("{}%", a.dim));
                y += 17;
                section!("绘图默认值");
                let b = entry!("线条粗细", "", 174);
                u.round(b, 5, c.wash);
                for (i, label) in ["细", "中", "粗"].iter().enumerate() {
                    let z = r(b.x + 3 + 56 * i as i32, b.y + 3, 55, 28);
                    if u.reg(Line(i), z) || a.line == i {
                        u.round(z, 3, if a.line == i { c.active } else { c.hover })
                    }
                    u.tx(
                        z,
                        label,
                        14,
                        if a.line == i { c.on_active } else { c.text },
                        a.line == i,
                        CENTER,
                    )
                }
                colors!();
                toggle!(Repeat, "重新框选后保留工具", "", a.repeat);
                let b = entry!("文字样式", "", 150);
                u.button(FontTab(true), b, "type", "设置字体", false);
                y += 21;
                u.button(Try, r(X, y, 155, 40), "scan", "立即截图", true);
                y += 50;
            }
            2 => {
                section!("外观模式");
                for (i, (label, name)) in
                    [("浅色", "sun"), ("深色", "moon"), ("跟随系统", "monitor")]
                        .iter()
                        .enumerate()
                {
                    let x = X + 227 * i as i32;
                    let b = r(x, y, 210, 80);
                    let sel = i == a.theme;
                    let hot = u.reg(Theme(i), r(x, y, 210, 113));
                    let t = Colors::new(i == 1);
                    let other = Colors::new(i != 0);
                    u.round(
                        b,
                        5,
                        if sel {
                            c.focus
                        } else if hot {
                            c.quiet
                        } else {
                            c.edge
                        },
                    );
                    u.round(b.grow(if sel { -2 } else { -1 }), 4, other.paper);
                    u.rect(r(x + 6, y + 5, 54, 70), t.layer);
                    u.round(r(x + 11, y + 13, 44, 10), 2, t.active);
                    u.rect(r(x + 49, y + 16, 2, 4), t.accent);
                    for dy in [31, 44, 57] {
                        u.rect(r(x + 14, y + dy, 31, 3), t.edge);
                    }
                    u.round(r(x + 69, y + 13, 127, 19), 2, other.display);
                    u.d.dot(k.pt(p(x + 79, y + 22)), k.n(3), LIVE);
                    u.rect(r(x + 88, y + 21, 41, 3), READING);
                    for (dy, len) in [(43, 71), (58, 51)] {
                        u.rect(r(x + 70, y + dy, len, 4), other.muted);
                        u.round(
                            r(x + 178, y + dy - 2, 17, 8),
                            2,
                            if dy == 43 { c.accent } else { other.edge },
                        );
                        u.rect(
                            r(x + if dy == 43 { 188 } else { 179 }, y + dy - 1, 6, 6),
                            READING,
                        );
                    }
                    let ink = if sel { c.ink } else { c.text };
                    let off = (label.chars().count() as i32 * a.size) / 2;
                    u.icon(r(x + 76 - off, y + 83, 20, 30), name, ink, 15);
                    u.tx(
                        r(x + 102 - off, y + 83, off * 2 + 6, 30),
                        label,
                        14,
                        ink,
                        sel,
                        LEFT,
                    );
                    if sel {
                        u.icon(r(x + 108 + off, y + 83, 18, 30), "check", c.ink, 15)
                    }
                }
                y += 121;
                u.rect(r(X, y + 12, 3, 12), c.accent);
                u.tx(r(X + 12, y, 148, 36), "字体设置", 14, c.ink, true, LEFT);
                u.round(r(RIGHT_X - 202, y, 202, 36), 5, c.wash);
                for (i, title) in ["界面文字", "图片标注"].iter().enumerate() {
                    let z = r(RIGHT_X - 199 + i as i32 * 98, y + 3, 98, 30);
                    let active = self.text == (i == 1);
                    if u.reg(FontTab(i == 1), z) || active {
                        u.round(z, 3, if active { c.active } else { c.hover })
                    }
                    u.tx(
                        z,
                        title,
                        13,
                        if active { c.on_active } else { c.ink },
                        active,
                        CENTER,
                    )
                }
                y += 44;
                let t = a.text;
                if !self.text {
                    u.border(r(X, y, W, 98), 11, c.line, c.layer);
                    let dy = a.size * a.spacing / 100;
                    u.tx(
                        r(X + 21, y + 33 - dy / 2, W - 122, 32),
                        crate::APP_NAME,
                        17,
                        c.ink,
                        true,
                        LEFT,
                    );
                    u.tx(
                        r(X + 21, y + 36 + dy / 2, W - 115, 28),
                        "拖动边缘调整选区，也可以按方向键微调。",
                        13,
                        c.muted,
                        false,
                        LEFT,
                    );
                    u.tx(
                        r(RIGHT_X - 95, y + 30, 73, 38),
                        &format!("{} px", a.size),
                        14,
                        c.ink,
                        true,
                        RIGHT,
                    );
                    y += 100;
                    pick!(Typeface, "界面字体", FONT_NAMES[a.font]);
                    range!(Size, "字号", a.size, 12, 20, &format!("{} px", a.size));
                    pick!(Weight, "字重", WEIGHTS[((a.weight - 400) / 100) as usize]);
                    range!(
                        Spacing,
                        "行高",
                        a.spacing,
                        125,
                        200,
                        &format!("{:.2} 倍", a.spacing as f32 / 100.)
                    );
                    toggle!(
                        Motion,
                        "界面过渡动画",
                        "系统要求减少动态效果时自动关闭。",
                        a.motion
                    );
                } else {
                    let b = r(X, y, W, 112);
                    u.border(
                        b,
                        11,
                        c.line,
                        if t.bg || a.color == 7 {
                            0x243830
                        } else {
                            c.layer
                        },
                    );
                    let px = t.size.min(64);
                    let face = t.face(k.n(px));
                    let field = k.b(b.grow(-16));
                    if t.shadow {
                        u.d.shadow_text(
                            field.by(k.n(1), k.n(2)),
                            "此处需要确认",
                            &face,
                            t.flags() | DT_SINGLELINE | DT_VCENTER,
                        )
                    }
                    u.d.text_font(
                        field,
                        "此处需要确认",
                        &face,
                        COLORS[a.color],
                        t.flags() | DT_SINGLELINE | DT_VCENTER,
                    );
                    y += 117;
                    pick!(Typeface, "标注字体", FONT_NAMES[t.font]);
                    pick!(Size, "标注字号", &format!("{} px", t.size));
                    pick!(
                        Weight,
                        "标注字重",
                        WEIGHTS[((t.weight - 400) / 100) as usize]
                    );
                    colors!();
                    range!(
                        Spacing,
                        "标注行高",
                        t.spacing,
                        110,
                        200,
                        &format!("{:.2} 倍", t.spacing as f32 / 100.)
                    );
                    pick!(Align, "对齐方式", ALIGN[t.align]);
                    toggle!(Italic, "斜体", "", t.italic);
                    toggle!(Underline, "下划线", "", t.underline);
                    toggle!(Bg, "深色文字底板", "", t.bg);
                    toggle!(Shadow, "文字投影", "", t.shadow);
                    y += 18;
                    u.button(Try, r(X, y, 160, 40), "type", "试写标注", true);
                    y += 48;
                }
            }

            3 => {
                section!("可以更改的按键");
                for (i, label) in NAMES.iter().enumerate() {
                    let b = entry!(
                        label,
                        if i == 0 {
                            "登录后在任意应用中使用。"
                        } else {
                            ""
                        },
                        248
                    );
                    let listening = self.record == Some(i);
                    u.button(
                        Key(i),
                        b,
                        "keyboard",
                        if listening {
                            "请按下新的组合键"
                        } else {
                            &a.keys[i]
                        },
                        listening,
                    );
                }
                y += 18;
                section!("截图时可用");
                value!("完成截图", "Enter  /  双击选区");
                value!("直接复制", "Ctrl + C");
                value!("另存为", "Ctrl + S");
                value!("撤销与重做", "Ctrl + Z   /   Ctrl + Y");
                value!("调整选区位置", "方向键");
                value!("取消", "Esc");
                y += 10;
                hint!("在文字输入框中，快捷键优先用于编辑。");
            }
            4 => {
                section!("保存图片");
                pick!(Format, "默认格式", FORMAT_NAMES[a.format]);
                if a.format == 1 {
                    range!(
                        Quality,
                        "JPEG 图片质量",
                        a.quality,
                        45,
                        100,
                        &format!("{}%", a.quality)
                    )
                }
                y += 14;
                input!(0, "文件名前缀");
                u.round(r(X, y, W, 48), 4, c.layer);
                u.icon(r(X + 14, y, 22, 48), "file-image", c.muted, 18);
                u.tx(
                    r(X + 46, y, W - 60, 48),
                    &format!("{}_20261230_073020.{}", self.fields[0], FORMATS[a.format]),
                    14,
                    c.muted,
                    false,
                    LEFT,
                );
                y += 60;
                hint!("保存时可以在 Windows 文件窗口里更改位置和格式。");
                y += 13;
                section!("完成截图");
                toggle!(
                    CopyDone,
                    "点完成时直接复制",
                    "关闭后先预览，再选择复制、保存或贴图。",
                    a.copy_done
                );
                value!("直接复制图片", "Ctrl + C");
                y += 10;
                hint!("图片以 Windows 位图格式复制，可直接粘贴到聊天窗口。");
                y += 18;
                u.button(Try, r(X, y, 155, 40), "scan", "立即截图", true);
                y += 49;
            }
            5 => {
                section!("贴图窗口");
                toggle!(
                    PinTop,
                    "默认置顶",
                    "让新贴图保持在其他窗口上方。",
                    a.pin_top
                );
                toggle!(PinShadow, "显示边缘投影", "", a.pin_shadow);
                range!(
                    Opacity,
                    "默认不透明度",
                    a.pin_opacity,
                    15,
                    100,
                    &format!("{}%", a.pin_opacity)
                );
                range!(
                    Zoom,
                    "初始缩放",
                    a.pin_zoom,
                    40,
                    160,
                    &format!("{}%", a.pin_zoom)
                );
                y += 16;
                section!("鼠标操作");
                value!("拖动图片", "移动贴图");
                value!("滚动鼠标滚轮", "调整大小");
                value!("双击图片", "还原大小和位置");
                value!("右键图片", "更多操作");
                y += 15;
                u.button(Try, r(X, y, 184, 40), "pin", "选区并贴图", true);
                y += 50;
            }
            6 => {
                y = self.draw_ai(&mut u, &mut boxes, k, y);
                section!("本机识字");
                pick!(
                    Lang,
                    "识字语言",
                    LANG[a.lang],
                    "需要相应的 Windows 识字语言包。"
                );
                toggle!(
                    Protect,
                    "提示检查敏感信息",
                    "识别出邮箱、电话号码等内容时提示检查。",
                    a.protect
                );
            }
            7 => {
                section!("连接到 MCP 客户端");
                hint!("本机标准输入输出（stdio），不监听网络端口。");
                u.border(r(X, y, W, 135), 5, c.edge, c.display);
                let mono = crate::win::Font::styled(k.n(14), "Cascadia Mono", 400, false, false);
                for (i, s) in mcp_config(true).lines().enumerate() {
                    u.d.text_font(
                        k.b(r(X + 16, y + 10 + i as i32 * 38, W - 32, 39)),
                        s,
                        &mono,
                        if i == 0 { 0xff9b61 } else { READING },
                        LEFT | DT_PATH_ELLIPSIS,
                    )
                }
                y += 150;
                u.button(Json, r(X, y, 185, 40), "copy", "复制 JSON", true);
                u.button(Toml, r(X + 196, y, 186, 40), "copy", "复制 TOML", false);
                y += 64;
                section!("六个工具");
                for (name, note) in MAPPING {
                    u.tx(r(X, y, 223, row), name, 14, c.ink, true, LEFT);
                    u.tx(r(X + 224, y, W - 224, row), note, 13, c.muted, false, LEFT);
                    y += row;
                    u.rect(r(X, y - 1, W, 1), c.line);
                }
            }
            _ => {
                let b = r(X, y, W, 144);
                Self::status_plate(&mut u, b, RIGHT_X - 29);
                u.d.logo(k.b(r(X + 24, y + 28, 88, 88)));
                u.tx(
                    r(X + 135, y + 27, W - 164, 48),
                    crate::APP_NAME,
                    25,
                    READING,
                    true,
                    LEFT,
                );
                u.legend(
                    r(X + 135, y + 74, W - 306, 34),
                    &format!(
                        "Higlo Capture   {}     ·     Windows  x64",
                        env!("CARGO_PKG_VERSION")
                    ),
                    14,
                    0xc9cbc1,
                    false,
                );
                y += 169;
                section!("开始截图");
                value!("截图快捷键", &a.keys[0]);
                value!("选择窗口", "移动鼠标后单击");
                value!("选择区域", "按住左键并拖动");
                value!("重新框选", "右键单击选区");
                y += 17;
                section!("隐私与开源");
                hint!("截图、标注、识字和二维码解析均可在本机完成。");
                hint!("图标来自 Lucide。第三方组件许可随程序提供。");
                y += 14;
                u.button(Help, r(X, y, 179, 40), "keyboard", "查看快捷键", false);
                u.button(Try, r(X + 191, y, 154, 40), "scan", "立即截图", true);
                y += 50;
            }
        }
        self.limit = (y + self.scroll + 8 - HEIGHT).max(0);
        self.boxes = boxes;
        u.hits.retain(|(_, b)| b.y >= 57 && b.y < HEIGHT - 8);
        if self.limit > 0 {
            let range = HEIGHT - 78;
            let size = ((range * range) / (range + self.limit)).max(36);
            let top = 65 + (range - size) * self.scroll / self.limit;
            let active = u.reg(Scroll, r(WIDTH - 15, 61, 15, HEIGHT - 64));
            u.round(
                r(WIDTH - 9, top, 5, size),
                3,
                if active { c.quiet } else { c.edge },
            );
        }
        if self.scroll < 74 {
            let yy = 76 - self.scroll;
            u.tx(r(X, yy, 410, 40), PAGES[self.page].0, 22, c.ink, true, LEFT);
            let reset = match self.page {
                2 => Some((ResetFonts, "还原字体")),
                3 => Some((ResetKeys, "还原快捷键")),
                _ => None,
            };
            if let Some((act, label)) = reset {
                let b = r(RIGHT_X - 146, yy, 146, 38);
                if u.reg(act, b) {
                    u.round(b, 4, c.hover)
                }
                u.icon(r(b.x + 8, b.y, 29, b.h), "rotate-ccw", c.ink, 16);
                u.tx(r(b.x + 40, b.y, 104, b.h), label, 13, c.ink, false, LEFT)
            }
        }
        u.hits.retain(|(_, b)| b.y >= 54);
        u.rect(r(0, 0, WIDTH, 54), c.paper);
        u.rect(r(0, 54, WIDTH, 1), c.line);
        u.d.logo(k.b(r(21, 17, 20, 20)));
        u.tx(r(51, 0, 310, 54), app_title!("设置"), 15, c.ink, true, LEFT);
        if !self.notice.is_empty() {
            u.tx(
                r(270, 0, 578, 54),
                &self.notice,
                13,
                if self.problem { c.danger } else { c.ink },
                false,
                RIGHT,
            )
        } else if self.record.is_some() {
            u.tx(
                r(300, 0, 548, 54),
                "按 Esc 取消记录",
                13,
                c.muted,
                false,
                RIGHT,
            )
        } else {
            u.grip(p(WIDTH / 2, 27));
        }
        u.ib(Reset, r(864, 9, 36, 36), "rotate-ccw", false);
        u.ib(Close, r(908, 9, 36, 36), "x", false);
        if u.mouse.x >= 864
            && u.mouse.x < 900
            && u.mouse.y >= 9
            && u.mouse.y < 45
            && self.notice.is_empty()
        {
            u.tx(
                r(630, 0, 220, 54),
                "还原偏好设置",
                13,
                c.muted,
                false,
                RIGHT,
            )
        }
        u.hits
    }
    fn slider(&mut self, act: Act, x: i32, y: i32) {
        let frac = ((x - (RIGHT_X - 258)) as f32 / 168.0).clamp(0., 1.);
        let val = |lo: i32, hi: i32, step: i32| {
            lo + ((hi - lo) as f32 * frac / step as f32).round() as i32 * step
        };
        let a = &mut self.cfg;
        match act {
            Dim => a.dim = val(15, 80, 1),
            Quality => a.quality = val(45, 100, 1),
            Size => a.size = val(12, 20, 1),
            Spacing if self.text => a.text.spacing = val(110, 200, 5),
            Spacing => a.spacing = val(125, 200, 5),
            Opacity => a.pin_opacity = val(15, 100, 5),
            Zoom => a.pin_zoom = val(40, 160, 10),
            Scroll => {
                let range = HEIGHT - 78;
                let size = ((range * range) / (range + self.limit)).max(36);
                self.scroll =
                    ((y - 65 - size / 2) * self.limit / (range - size).max(1)).clamp(0, self.limit)
            }
            _ => (),
        }
    }
    fn is_slider(&self, a: Act) -> bool {
        matches!(a, Dim | Quality | Spacing | Opacity | Zoom | Scroll) || a == Size && !self.text
    }
    fn change_keys(&mut self, h: HWND, keys: [String; 4]) -> Res<()> {
        if keys[0] != self.cfg.keys[0] {
            crate::tray::request_key(h, &keys[0])?;
        }
        self.cfg.keys = keys;
        Ok(())
    }
    fn record_key(&mut self, h: HWND, i: usize, v: u16) -> Res<()> {
        if v == VK_ESCAPE {
            self.record = None;
            self.notice.clear();
            return Ok(());
        }
        if matches!(v, VK_CONTROL | VK_SHIFT | VK_MENU) {
            return Ok(());
        }
        let s = key_name(v, mods()).ok_or("请用字母、数字或功能键。")?;
        if !valid_key(&self.cfg.keys, i, &s) {
            return Err("按键有冲突。全局截图请加 Ctrl 或 Alt，或使用功能键。".into());
        }
        let mut keys = self.cfg.keys.clone();
        keys[i] = s;
        self.change_keys(h, keys)?;
        self.record = None;
        self.notice = "快捷键已更新".into();
        Ok(())
    }
    fn act(&mut self, h: HWND, id: Act, at: P) -> Res<bool> {
        self.notice.clear();
        self.problem = false;
        self.record = None;
        let popup = |list: &[&str], active: usize| choose(h, list, active, at).unwrap_or(active);
        let a = &mut self.cfg;
        match id {
            Close => return Ok(true),
            Field(i) => unsafe {
                SetFocus(GetDlgItem(h, 200 + i as i32));
            },
            Page(i) => self.go(i),
            Help => self.go(3),
            Reset => {
                if confirm(
                    h,
                    "还原截图、字体、保存和快捷键偏好？\n桌面图标、登录启动和视觉模型配置将保留。",
                ) {
                    self.change_keys(h, KEYS.map(str::to_string))?;
                    self.cfg = Prefs::default();
                    self.fields[0] = self.cfg.prefix.clone();
                    self.notice = "已恢复默认偏好".into();
                    self.scroll = 0;
                }
            }
            ResetFonts => {
                let d = Prefs::default();
                a.font = d.font;
                a.size = d.size;
                a.weight = d.weight;
                a.spacing = d.spacing;
                a.text = d.text;
                self.notice = "已还原字体".into()
            }
            ResetKeys => self.change_keys(h, KEYS.map(str::to_string))?,
            Startup | Shortcut => {
                let i = (id == Shortcut) as usize;
                self.links[i] = links::toggle(i == 0, self.links[i] != State::On)?;
                self.notice = "已更新 Windows 快捷方式".into()
            }
            Quiet => a.quiet = !a.quiet,
            Delay => {
                let ds = [1, 3, 5, 10];
                a.delay = ds[popup(&DELAYS, ds.iter().position(|v| *v == a.delay).unwrap_or(1))]
            }
            Lens => a.lens = !a.lens,
            Coords => a.coords = !a.coords,
            Handles => a.handles = !a.handles,
            Line(i) => a.line = i,
            Color(i) => a.color = i,
            Repeat => a.repeat = !a.repeat,
            Theme(i) => a.theme = i,
            FontTab(t) => {
                self.text = t;
                self.go(2)
            }
            Typeface => {
                if self.text {
                    a.text.font = popup(&FONT_NAMES, a.text.font)
                } else {
                    a.font = popup(&FONT_NAMES, a.font)
                }
            }
            Size if self.text => {
                let labels = SIZES.map(|s| format!("{s} px"));
                let options: Vec<_> = labels.iter().map(String::as_str).collect();
                a.text.size = SIZES[popup(
                    &options,
                    SIZES.iter().position(|v| *v == a.text.size).unwrap_or(6),
                )]
            }
            Weight => {
                if self.text {
                    a.text.weight =
                        400 + 100 * popup(&WEIGHTS, ((a.text.weight - 400) / 100) as usize) as i32
                } else {
                    a.weight =
                        400 + 100 * popup(&WEIGHTS[..3], ((a.weight - 400) / 100) as usize) as i32
                }
            }
            Motion => a.motion = !a.motion,
            Align => a.text.align = popup(&ALIGN, a.text.align),
            Italic => a.text.italic = !a.text.italic,
            Underline => a.text.underline = !a.text.underline,
            Bg => a.text.bg = !a.text.bg,
            Shadow => a.text.shadow = !a.text.shadow,
            Key(i) => self.record = Some(i),
            Format => a.format = popup(&FORMAT_NAMES, a.format),
            CopyDone => a.copy_done = !a.copy_done,
            PinTop => a.pin_top = !a.pin_top,
            PinShadow => a.pin_shadow = !a.pin_shadow,
            Lang => a.lang = popup(&LANG, a.lang),
            Protect => a.protect = !a.protect,
            Service(provider) => {
                if provider != self.draft.provider
                    && (!self.dirty() || confirm(h, "切换服务会清除未保存的改动，仍要切换吗？"))
                {
                    self.select_profile(h, provider);
                    self.scroll = 0;
                }
            }
            Wire(next) => {
                let prev = self.draft.protocol;
                if next != prev {
                    self.draft.protocol = next;
                    self.draft.claude_bearer = false;
                    if let Some(base) = self.fields[1].trim().strip_suffix(prev.suffix()) {
                        self.fields[1] = format!("{base}{}", next.suffix());
                        self.set_field(h, 1);
                    }
                    self.notice = "协议已更改，保存后生效".into()
                }
            }
            Auth => {
                self.draft.claude_bearer = !self.draft.claude_bearer;
            }
            DefaultModel => {
                self.fields[2] = self.draft.provider.preset().model;
                self.set_field(h, 2);
                self.notice = "已填入推荐模型，保存后生效".into();
            }
            Forget => {
                let p = self.draft.provider;
                if confirm(
                    h,
                    &format!(
                        "移除 {} 的本机 Key？\n此操作会清空当前输入，其他服务不受影响。",
                        p.label()
                    ),
                ) {
                    self.profiles = Profiles::forget(p)?;
                    self.select_profile(h, p);
                    self.notice = "已移除该服务的本机 Key".into()
                }
            }
            Check | Save => {
                let candidate = self.candidate(h)?;
                if id == Save {
                    let p = candidate.provider;
                    self.profiles = Profiles::save(candidate)?;
                    self.select_profile(h, p);
                    self.notice = format!("已启用 {} · 保存时未发送图片", p.label());
                } else {
                    unsafe {
                        EnableWindow(h, 0);
                    }
                    let result = crate::dialog::probe(candidate);
                    unsafe {
                        EnableWindow(h, 1);
                        SetForegroundWindow(h);
                    }
                    self.notice = result?;
                }
            }
            Json | Toml => {
                copy_text(h, &mcp_config(id == Toml))?;
                self.notice = "已复制连接配置".into()
            }
            Try => {
                unsafe {
                    ShowWindow(h, SW_HIDE);
                }
                return Ok(true);
            }
            Tray => crate::tray::show_menu(point_screen(h, at))?,
            _ => (),
        }
        Ok(false)
    }
}

pub fn open(page: usize) -> Res<()> {
    let other = find(CLASS);
    if !other.is_null() {
        unsafe {
            PostMessageW(other, SET_PAGE, page, 0);
            ShowWindow(other, SW_RESTORE);
            SetForegroundWindow(other);
        }
        return Ok(());
    }
    let pos = cursor();
    let k = Scale::at(pos, WIDTH, HEIGHT);
    let area = k.centered(pos, WIDTH, HEIGHT);
    let mut model = Model::new(page, Prefs::load());
    let mut saved = model.cfg.clone();
    let mut db = Dib::new(area.w, area.h)?;
    let mut font = crate::win::Font::styled(
        k.n(model.cfg.size),
        FAMILIES[model.cfg.font],
        model.cfg.weight,
        false,
        false,
    );
    let win = panel(CLASS, app_title!("设置"), area, k.n(9), false)?;
    let h = win.0;
    dark(h, model.cfg.dark());
    let mut fields = [null_mut(); 4];
    for (i, field) in fields.iter_mut().enumerate() {
        let v = model.fields.get(i).map(String::as_str).unwrap_or_default();
        *field = child(
            h,
            "EDIT",
            v,
            r(0, 0, 1, 1),
            (ES_AUTOHSCROLL | if i == 3 { ES_PASSWORD } else { 0 }) as u32,
            200 + i,
            font.handle(),
        );
        if field.is_null() {
            return Err(fail("无法创建设置输入框"));
        }
        unsafe {
            SendMessageW(*field, 0x00c5, [50, 2048, 256, 4097][i], 0);
            if i > 0 {
                let cue = [
                    "",
                    "https://example.com/v1",
                    "填写视觉模型名",
                    "粘贴 API Key",
                ][i];
                SendMessageW(*field, 0x1501, 0, wide(cue).as_ptr() as _); // EM_SETCUEBANNER
            }
            ShowWindow(*field, SW_HIDE);
        }
    }
    let mut hits = model.draw(&mut db, k);
    let mut old_boxes = [None; 4];
    let mut slider = None;
    let mut pending = None;
    let mut try_capture = false;
    let mut changed = true;
    loop {
        if changed {
            if model.scroll > model.limit {
                model.scroll = model.limit;
            }
            hits = model.draw(&mut db, k);
            if model.scroll > model.limit {
                model.scroll = model.limit;
                hits = model.draw(&mut db, k);
            }
            for (i, &field) in fields.iter().enumerate() {
                if model.boxes[i] != old_boxes[i] {
                    if model.boxes[i].is_none() && unsafe { GetFocus() } == field {
                        unsafe {
                            SetFocus(h);
                        }
                    }
                    place_edit(
                        field,
                        model.boxes[i].unwrap_or_default(),
                        model.boxes[i].is_some(),
                    )
                }
            }
            old_boxes = model.boxes;
            if unsafe { IsWindowVisible(h) } == 0 {
                show_panel(&win, model.cfg.motion)
            }
            db.present(h);
            changed = false;
        }
        let Some(m) = next() else { break };
        let key = m.wParam as u16;
        let mut action = None;
        let mut closing = false;
        let mut error = None;
        let is_child = fields.contains(&m.hwnd);
        match m.message {
            REPAINT => {
                db.present(h);
                continue;
            }
            SET_PAGE => {
                model.go(m.wParam);
                changed = true
            }
            CLOSE => closing = true,
            COMMAND if (m.wParam >> 16) == EN_CHANGE as usize => {
                let i = (m.wParam & 0xffff).wrapping_sub(200);
                if i >= fields.len() {
                    continue;
                }
                if i == 3 {
                    let typed = unsafe { GetWindowTextLengthW(fields[i]) > 0 };
                    if model.key_typed != typed {
                        model.problem = false;
                        model.key_typed = typed;
                        model.notice = if typed {
                            "新 Key 尚未保存".into()
                        } else {
                            String::new()
                        };
                        changed = true
                    }
                    continue;
                }
                let value = read_edit(fields[i]);
                if model.fields[i] == value {
                    continue;
                }
                model.fields[i] = value;
                model.problem = false;
                if i == 0 {
                    if valid_prefix(&model.fields[0]) {
                        model.cfg.prefix = model.fields[0].clone();
                        model.notice.clear()
                    } else {
                        model.problem = true;
                        model.notice = "文件名无效，保留上次有效的前缀".into()
                    }
                } else {
                    model.notice = "模型配置尚未保存".into()
                }
                changed = true;
            }
            WM_MOUSEWHEEL => {
                let delta = (m.wParam >> 16) as i16 as i32;
                model.scroll = (model.scroll - delta * 3 / 5).clamp(0, model.limit);
                model.mouse = p(-1, -1);
                model.focus = None;
                changed = true;
            }
            WM_MOUSEMOVE if !is_child => {
                let pt = k.logical(point(m.lParam));
                let old = hit(&hits, model.mouse);
                if let Some(id) = slider {
                    model.slider(id, pt.x, pt.y);
                    changed = true;
                }
                let new = hit(&hits, pt);
                changed |= old != new || model.focus.is_some();
                model.mouse = pt;
                model.focus = None;
                pointer(if new.is_some() { IDC_HAND } else { IDC_ARROW });
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if !is_child => {
                unsafe {
                    SetFocus(h);
                }
                let pt = k.logical(point(m.lParam));
                model.mouse = pt;
                model.focus = None;
                pending = hit(&hits, pt);
                if let Some(a) = pending {
                    if model.is_slider(a) {
                        slider = Some(a);
                        model.slider(a, pt.x, pt.y);
                        pending = None;
                    }
                    unsafe {
                        SetCapture(h);
                    }
                } else if pt.y < 54 {
                    drag(h)
                }
                changed = true;
            }
            WM_LBUTTONUP if !is_child => {
                let pt = k.logical(point(m.lParam));
                if let Some(id) = slider.take() {
                    model.slider(id, pt.x, pt.y);
                } else if pending.is_some() && pending == hit(&hits, pt) {
                    action = pending;
                }
                pending = None;
                unsafe {
                    ReleaseCapture();
                }
                changed = true;
            }
            WM_CAPTURECHANGED if !is_child => {
                pending = None;
                slider = None;
            }
            WM_KEYDOWN | WM_SYSKEYDOWN if model.record.is_some() => {
                if let Err(e) = model.record_key(h, model.record.unwrap(), key) {
                    error = Some(e)
                }
                changed = true;
            }
            WM_KEYDOWN if key == VK_ESCAPE => closing = true,
            WM_KEYDOWN if key == VK_TAB => {
                let selected = fields
                    .iter()
                    .position(|f| *f == m.hwnd)
                    .map(Field)
                    .or(model.focus);
                model.focus = next_focus(&hits, selected, down(VK_SHIFT));
                unsafe {
                    SetFocus(match model.focus {
                        Some(Field(i)) => fields[i],
                        _ => h,
                    });
                }
                changed = true;
            }
            WM_KEYDOWN if !is_child && matches!(key, VK_SPACE | VK_RETURN) => action = model.focus,
            WM_KEYDOWN
                if !is_child
                    && matches!(key, VK_LEFT | VK_RIGHT)
                    && model.focus.is_some_and(|a| model.is_slider(a)) =>
            {
                let id = model.focus.unwrap();
                let sign = if key == VK_RIGHT { 1 } else { -1 };
                let a = &mut model.cfg;
                match id {
                    Dim => a.dim = (a.dim + sign).clamp(15, 80),
                    Size => a.size = (a.size + sign).clamp(12, 20),
                    Spacing if model.text => {
                        a.text.spacing = (a.text.spacing + sign * 5).clamp(110, 200)
                    }
                    Spacing => a.spacing = (a.spacing + sign * 5).clamp(125, 200),
                    Opacity => a.pin_opacity = (a.pin_opacity + sign * 5).clamp(15, 100),
                    Zoom => a.pin_zoom = (a.pin_zoom + sign * 10).clamp(40, 160),
                    Quality => a.quality = (a.quality + sign).clamp(45, 100),
                    _ => (),
                }
                changed = true;
            }
            WM_KEYDOWN
                if !is_child
                    && matches!(key, VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END) =>
            {
                model.scroll = (match key {
                    VK_UP => model.scroll - 52,
                    VK_DOWN => model.scroll + 52,
                    VK_PRIOR => model.scroll - 450,
                    VK_NEXT => model.scroll + 450,
                    VK_HOME => 0,
                    _ => model.limit,
                })
                .clamp(0, model.limit);
                changed = true;
            }
            WM_KEYDOWN if is_child && key == VK_RETURN => {
                if m.hwnd != fields[0] {
                    action = Some(Save)
                } else {
                    unsafe {
                        SetFocus(h);
                    }
                }
            }
            WM_KEYDOWN if is_child && key == VK_A && down(VK_CONTROL) => unsafe {
                SendMessageW(m.hwnd, 0x00b1, 0, -1);
            },
            _ => {
                dispatch(&m);
                continue;
            }
        }
        if let Some(id) = action {
            let z = hits
                .iter()
                .find(|(k, _)| *k == id)
                .map(|(_, b)| k.pt(p(b.x, b.bottom())))
                .unwrap_or_default();
            match model.act(h, id, z) {
                Ok(close) => {
                    closing = close;
                    try_capture = id == Try
                }
                Err(e) => error = Some(e),
            }
            if id == Reset && model.fields[0] != read_edit(fields[0]) {
                unsafe {
                    SetWindowTextW(fields[0], wide(&model.fields[0]).as_ptr());
                }
            }
            changed = true;
        }
        if saved != model.cfg && slider.is_none() {
            let theme_change = model.cfg.theme != saved.theme;
            let font_change = model.cfg.font != saved.font
                || model.cfg.size != saved.size
                || model.cfg.weight != saved.weight;
            match model.cfg.store() {
                Ok(()) => {
                    if model.cfg.keys[0] != saved.keys[0] {
                        crate::tray::reload();
                    }
                    saved = model.cfg.clone()
                }
                Err(e) => {
                    model.cfg = saved.clone();
                    error = Some(e)
                }
            }
            if theme_change {
                dark(h, model.cfg.dark())
            }
            if font_change || theme_change {
                let fresh = crate::win::Font::styled(
                    k.n(model.cfg.size),
                    FAMILIES[model.cfg.font],
                    model.cfg.weight,
                    false,
                    false,
                );
                for &field in &fields {
                    unsafe {
                        SendMessageW(field, WM_SETFONT, fresh.handle() as _, 1);
                    }
                }
                font = fresh;
            }
        }
        if let Some(e) = error {
            model.notice = e;
            model.problem = true;
            changed = true;
        }
        if closing {
            if model.dirty() && !confirm(h, "视觉模型配置尚未保存，放弃这些改动并关闭设置？")
            {
                win.show();
                try_capture = false;
                continue;
            }
            break;
        }
    }
    drop(win);
    drop(font);
    if try_capture {
        crate::editor::snip_mode(
            None,
            match model.page {
                2 => Some(crate::paint::Tool::Text),
                5 => Some(crate::paint::Tool::Pin),
                _ => None,
            },
        )?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panels_are_interactive() {
        for i in 0..11 {
            let cfg = Prefs {
                theme: usize::from(i == 9),
                ..Prefs::default()
            };
            let mut m = Model::new(if i >= 9 { 2 } else { i }, cfg);
            m.text = i == 10;
            m.running = true;
            m.hot = true;
            m.links = [State::On; 2];
            let mut d = Dib::new(WIDTH, HEIGHT).unwrap();
            let hits = m.draw(&mut d, Scale(1.));
            assert!(hits.len() >= 11);
            assert_eq!(hit(&hits, p(922, 26)), Some(Close));
            assert_eq!(hit(&hits, p(70, 184)), Some(Page(2)));
            crate::verification::write(&format!("settings-{i}.png"), &d.extract(d.area()).unwrap());
            if m.limit > 0 {
                m.scroll = m.limit;
                let last = m.draw(&mut d, Scale(1.));
                assert!(last.iter().all(|(_, b)| b.y >= 0));
            }
        }
    }
    #[test]
    fn ai_presets_and_custom_protocols_fit() {
        for (provider, protocol, theme, size) in [
            (Provider::DeepSeek, Protocol::Chat, 0, 14),
            (Provider::OpenDesign, Protocol::Responses, 1, 16),
            (Provider::OpenCodeGo, Protocol::Chat, 0, 20),
            (Provider::Custom, Protocol::Messages, 1, 14),
            (Provider::Custom, Protocol::Responses, 0, 20),
            (Provider::Ollama, Protocol::Chat, 1, 14),
        ] {
            let mut m = Model::new(
                6,
                Prefs {
                    theme,
                    size,
                    ..Prefs::default()
                },
            );
            m.profiles = Profiles::default();
            m.draft = provider.preset();
            m.draft.protocol = protocol;
            m.fields[1] = m.draft.url.clone();
            m.fields[2] = m.draft.model.clone();
            m.notice.clear();
            m.running = true;
            m.hot = true;
            let mut d = Dib::new(WIDTH, HEIGHT).unwrap();
            let hits = m.draw(&mut d, Scale(1.));
            for p in Provider::ALL {
                assert!(hits.iter().any(|(v, _)| *v == Service(p)))
            }
            assert_eq!(m.boxes[1].is_some(), provider == Provider::Custom);
            assert_eq!(m.boxes[3].is_some(), provider != Provider::Ollama);
            assert!(m.boxes[2].is_some());
            assert!(hits.iter().any(|(v, b)| *v == Save && b.bottom() < HEIGHT));
            assert!(hits.iter().any(|(v, b)| *v == Check && b.bottom() < HEIGHT));
            if provider == Provider::DeepSeek {
                assert_eq!(m.limit, 0)
            }
            crate::verification::write(
                &format!("ai-{provider:?}-{protocol:?}.png"),
                &d.extract(d.area()).unwrap(),
            );
        }
    }

    #[test]
    fn json_config_is_real_exe() {
        let v: serde_json::Value = serde_json::from_str(&mcp_config(false)).unwrap();
        assert_eq!(
            v["mcpServers"]["higlo-capture"]["command"],
            std::env::current_exe().unwrap().to_string_lossy().as_ref()
        );
        assert!(mcp_config(true).contains("--mcp"))
    }
}
