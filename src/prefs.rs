use crate::{win::*, Res};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH},
    System::Registry::*,
};

pub const FAMILIES: [&str; 6] = [
    "Microsoft YaHei UI",
    "DengXian",
    "SimSun",
    "KaiTi",
    "Noto Sans SC",
    "Segoe UI",
];
pub const FONT_NAMES: [&str; 6] = [
    "微软雅黑 UI",
    "等线",
    "宋体",
    "楷体",
    "Noto Sans SC",
    "Segoe UI",
];
pub const SIZES: [i32; 15] = [14, 16, 18, 20, 22, 24, 26, 28, 32, 36, 40, 48, 56, 64, 72];
pub const KEYS: [&str; 4] = ["Alt+A", "F3", "L", "T"];
pub const FORMATS: [&str; 3] = ["png", "jpg", "webp"];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TextStyle {
    pub font: usize,
    pub size: i32,
    pub weight: i32,
    pub italic: bool,
    pub underline: bool,
    pub bg: bool,
    pub shadow: bool,
    pub spacing: i32,
    pub align: usize,
}
impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font: 0,
            size: 26,
            weight: 600,
            italic: false,
            underline: false,
            bg: false,
            shadow: true,
            spacing: 145,
            align: 0,
        }
    }
}
impl TextStyle {
    pub fn face(self, px: i32) -> Font {
        Font::styled(
            px,
            FAMILIES[self.font],
            self.weight,
            self.italic,
            self.underline,
        )
    }
    pub fn flags(self) -> u32 {
        [DT_LEFT, DT_CENTER, DT_RIGHT][self.align]
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub quiet: bool,
    pub delay: u64,
    pub lens: bool,
    pub coords: bool,
    pub handles: bool,
    pub dim: i32,
    pub line: usize,
    pub color: usize,
    pub repeat: bool,
    pub theme: usize,
    pub font: usize,
    pub size: i32,
    pub weight: i32,
    pub spacing: i32,
    pub motion: bool,
    pub text: TextStyle,
    pub keys: [String; 4],
    pub format: usize,
    pub quality: i32,
    pub prefix: String,
    pub copy_done: bool,
    pub pin_top: bool,
    pub pin_shadow: bool,
    pub pin_opacity: i32,
    pub pin_zoom: i32,
    pub lang: usize,
    pub protect: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            quiet: true,
            delay: 3,
            lens: true,
            coords: true,
            handles: true,
            dim: 48,
            line: 1,
            color: 0,
            repeat: false,
            theme: 0,
            font: 0,
            size: 14,
            weight: 400,
            spacing: 155,
            motion: true,
            text: TextStyle::default(),
            keys: KEYS.map(str::to_string),
            format: 0,
            quality: 92,
            prefix: crate::APP_NAME.into(),
            copy_done: true,
            pin_top: true,
            pin_shadow: true,
            pin_opacity: 100,
            pin_zoom: 100,
            lang: 2,
            protect: true,
        }
    }
}
fn path() -> Res<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("找不到用户目录")?)
            .join("HigloCapture/preferences.json"),
    )
}
pub fn atomic_write(f: &Path, data: &[u8]) -> Res<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(f.parent().ok_or("缺少配置路径")?).map_err(|e| e.to_string())?;
    let tmp = f.with_extension(format!(
        "{}-{}.tmp",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        out.write_all(data)?;
        out.sync_all()?;
        drop(out);
        let a = wide(&tmp.to_string_lossy());
        let b = wide(&f.to_string_lossy());
        for i in 0..4 {
            if unsafe {
                MoveFileExW(
                    a.as_ptr(),
                    b.as_ptr(),
                    MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
                )
            } != 0
            {
                return Ok(());
            }
            let e = std::io::Error::last_os_error();
            if i == 3 || !matches!(e.raw_os_error(), Some(5 | 32 | 33)) {
                return Err(e);
            }
            std::thread::sleep(std::time::Duration::from_millis(12 * (i + 1)));
        }
        unreachable!()
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result.map_err(|e| format!("无法保存设置，{e}"))
}
pub fn valid_prefix(s: &str) -> bool {
    !s.trim().is_empty()
        && s.encode_utf16().count() <= 50
        && !s
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
}
impl Prefs {
    pub fn load() -> Self {
        path()
            .ok()
            .and_then(|f| fs::read(f).ok())
            .and_then(|s| serde_json::from_slice::<Self>(&s).ok())
            .unwrap_or_default()
            .normalized()
    }
    pub fn store(&self) -> Res<()> {
        atomic_write(
            &path()?,
            &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
        )
    }
    fn normalized(mut self) -> Self {
        if ![1, 3, 5, 10].contains(&self.delay) {
            self.delay = 3
        }
        self.dim = self.dim.clamp(15, 80);
        self.line = self.line.min(2);
        self.color = self.color.min(7);
        self.theme = self.theme.min(2);
        self.font = self.font.min(5);
        self.size = self.size.clamp(12, 20);
        self.weight = self.weight.clamp(400, 600);
        self.spacing = self.spacing.clamp(125, 200);
        let t = &mut self.text;
        t.font = t.font.min(5);
        t.size = t.size.clamp(14, 72);
        t.weight = t.weight.clamp(400, 700);
        t.spacing = t.spacing.clamp(110, 200);
        t.align = t.align.min(2);
        self.format = self.format.min(2);
        self.quality = self.quality.clamp(45, 100);
        if !valid_prefix(&self.prefix) {
            self.prefix = Self::default().prefix
        }
        self.pin_opacity = self.pin_opacity.clamp(15, 100);
        self.pin_zoom = self.pin_zoom.clamp(40, 160);
        self.lang = self.lang.min(2);
        if self
            .keys
            .iter()
            .enumerate()
            .any(|(i, k)| !valid_key(&self.keys, i, k))
        {
            self.keys = KEYS.map(str::to_string)
        }
        self
    }
    pub fn dark(&self) -> bool {
        self.theme == 1 || self.theme == 2 && system_dark()
    }
}
fn system_dark() -> bool {
    let mut n = 1u32;
    let mut size = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut n as *mut u32).cast(),
            &mut size,
        ) == 0
            && n == 0
    }
}
pub fn key_name(vk: u16, mods: u32) -> Option<String> {
    let mut s = String::new();
    for (m, label) in [
        (MOD_CONTROL, "Ctrl+"),
        (MOD_ALT, "Alt+"),
        (MOD_SHIFT, "Shift+"),
    ] {
        if mods & m != 0 {
            s += label
        }
    }
    match vk {
        VK_A..=VK_Z | VK_0..=VK_9 => s.push(vk as u8 as char),
        VK_F1..=VK_F12 => s += &format!("F{}", vk - VK_F1 + 1),
        _ => return None,
    }
    Some(s)
}
pub fn mods() -> u32 {
    [
        (VK_CONTROL, MOD_CONTROL),
        (VK_MENU, MOD_ALT),
        (VK_SHIFT, MOD_SHIFT),
    ]
    .iter()
    .filter(|(v, _)| down(*v))
    .fold(0, |n, (_, m)| n | *m)
}
pub fn parse(s: &str) -> Option<(u32, u32)> {
    let mut m = 0;
    let mut parts = s.split('+');
    let key = parts.next_back()?;
    for k in parts {
        m |= match k {
            "Ctrl" => MOD_CONTROL,
            "Shift" => MOD_SHIFT,
            "Alt" => MOD_ALT,
            _ => return None,
        }
    }
    let v = if key.len() == 1 {
        key.as_bytes()[0] as u16
    } else {
        VK_F1
            + key
                .strip_prefix('F')?
                .parse::<u16>()
                .ok()?
                .checked_sub(1)?
                .min(12)
    };
    (key_name(v, m)?.as_str() == s).then_some((m, v as u32))
}
pub fn valid_key(keys: &[String; 4], idx: usize, k: &str) -> bool {
    let Some((m, v)) = parse(k) else { return false };
    (idx != 0 || m & (MOD_CONTROL | MOD_ALT) != 0 || v >= VK_F1 as u32)
        && !matches!(
            k,
            "Ctrl+C"
                | "Ctrl+S"
                | "Ctrl+Z"
                | "Ctrl+Y"
                | "Ctrl+A"
                | "Ctrl+Shift+Z"
                | "Alt+F4"
                | "Ctrl+V"
                | "F12"
        )
        && !keys.iter().enumerate().any(|(i, s)| i != idx && k == s)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validation() {
        let mut p = Prefs::default();
        assert_eq!(parse(&p.keys[0]), Some((MOD_ALT, 65)));
        assert!(!valid_key(&p.keys, 0, "A"));
        assert!(!valid_key(&p.keys, 2, "Ctrl+C"));
        assert!(!valid_key(&p.keys, 2, "T"));
        assert!(valid_key(&p.keys, 0, "Ctrl+Shift+F7"));
        assert_eq!(parse("F65535"), None);
        assert!(!valid_prefix("../secret"));
        p.text.font = 99;
        p.dim = -60;
        p.prefix = "\\".into();
        let q = p.normalized();
        assert_eq!(q.text.font, 5);
        assert_eq!(q.dim, 15);
        assert!(valid_prefix(&q.prefix))
    }
    #[test]
    fn settings_round_trip() {
        let d = std::env::temp_dir().join(format!("higlo-capture-settings-{}", std::process::id()));
        let f = d.join("prefs.json");
        let mut p = Prefs::default();
        atomic_write(&f, b"old").unwrap();
        p.text.italic = true;
        p.keys[0] = "Ctrl+Alt+Z".into();
        atomic_write(&f, &serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(
            serde_json::from_slice::<Prefs>(&fs::read(&f).unwrap())
                .unwrap()
                .normalized(),
            p
        );
        fs::remove_file(f).unwrap();
        fs::remove_dir(d).unwrap()
    }
}
