//! AI profiles. The active profile is shared by the editor and the stdio MCP process.
//! Credentials are bound to the current Windows user and the exact receiving endpoint.
use crate::{prefs::atomic_write, Res};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[serde(rename = "deepseek")]
    DeepSeek,
    #[serde(rename = "opendesign")]
    OpenDesign,
    #[serde(rename = "opencode")]
    OpenCode,
    #[serde(rename = "opencode_go")]
    OpenCodeGo,
    #[serde(rename = "openai")]
    OpenAI,
    Anthropic,
    Ollama,
    Custom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Chat,
    Responses,
    Messages,
}
impl Protocol {
    pub const ALL: [Self; 3] = [Self::Chat, Self::Responses, Self::Messages];
    pub fn label(self) -> &'static str {
        match self {
            Self::Chat => "OpenAI Chat",
            Self::Responses => "OpenAI Responses",
            Self::Messages => "Claude Messages",
        }
    }
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Chat => "/chat/completions",
            Self::Responses => "/responses",
            Self::Messages => "/messages",
        }
    }
    /// Accept an origin, a versioned base URL or an already complete endpoint.
    pub fn complete(self, raw: &str) -> String {
        let s = raw.trim().trim_end_matches('/');
        if s.is_empty() {
            return String::new();
        }
        if s.split_once("://")
            .is_some_and(|(_, host)| !host.contains('/'))
        {
            return format!("{s}/v1{}", self.suffix());
        }
        if matches!(
            s.rsplit('/').next(),
            Some("v1" | "v1beta" | "v2" | "v3" | "v4")
        ) || raw.trim().ends_with('/') && !Self::ALL.iter().any(|p| s.ends_with(p.suffix()))
        {
            return format!("{s}{}", self.suffix());
        }
        s.into()
    }
}

#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Config {
    pub provider: Provider,
    pub protocol: Protocol,
    pub url: String,
    pub model: String,
    #[serde(default)]
    pub claude_bearer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    protected_key: Option<String>,
    // For a legacy profile, restrict the environment variable to its original destination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    legacy_url: Option<String>,
}
struct Service {
    title: &'static str,
    protocol: Protocol,
    address: &'static str,
    model: &'static str,
}

impl Provider {
    pub const ALL: [Self; 8] = [
        Self::DeepSeek,
        Self::OpenDesign,
        Self::OpenCode,
        Self::OpenCodeGo,
        Self::OpenAI,
        Self::Anthropic,
        Self::Ollama,
        Self::Custom,
    ];

    // Keep the label the user approves beside the exact destination and protocol.
    fn service(self) -> Service {
        use Protocol::*;
        let (title, protocol, address, model) = match self {
            Self::DeepSeek => (
                "DeepSeek",
                Chat,
                "https://api.deepseek.com/chat/completions",
                "deepseek-flash",
            ),
            Self::OpenDesign => (
                "OpenDesign",
                Responses,
                "https://amr-link.open-design.ai/v1/responses",
                "deepseek-v4.1-flash-1214",
            ),
            Self::OpenCode => (
                "OpenCode",
                Chat,
                "https://opencode.ai/inference/openai/v1/chat/completions",
                "deepseek-v4.1-flash",
            ),
            Self::OpenCodeGo => (
                "OpenCode Go",
                Chat,
                "https://opencode.ai/inference/go/openai/v1/chat/completions",
                "deepseek-v4.1-flash",
            ),
            Self::OpenAI => (
                "OpenAI",
                Responses,
                "https://api.openai.com/v1/responses",
                "gpt-5.4-mini",
            ),
            Self::Anthropic => (
                "Claude",
                Messages,
                "https://api.anthropic.com/v1/messages",
                "claude-haiku-5-5",
            ),
            Self::Ollama => (
                "本机 Ollama",
                Chat,
                "http://127.0.0.1:11434/v1/chat/completions",
                "qwen2.5vl:3b",
            ),
            Self::Custom => ("自定义", Chat, "", ""),
        };
        Service {
            title,
            protocol,
            address,
            model,
        }
    }

    pub fn label(self) -> &'static str {
        self.service().title
    }

    pub fn requires_key(self) -> bool {
        !matches!(self, Self::Custom | Self::Ollama)
    }

    pub fn preset(self) -> Config {
        let template = self.service();
        Config {
            provider: self,
            protocol: template.protocol,
            url: template.address.into(),
            model: template.model.into(),
            claude_bearer: false,
            protected_key: None,
            legacy_url: None,
        }
    }
}
impl Config {
    pub fn load() -> Res<Self> {
        let store = Profiles::read()?;
        let cfg = store
            .active
            .and_then(|p| store.entries.get(&p))
            .ok_or("请先打开「识字与 AI」，选择服务并保存。")?;
        cfg.validate()?;
        if cfg.provider.requires_key() && !cfg.has_key() {
            return Err("请先在「识字与 AI」填写 API Key。".into());
        }
        Ok(cfg.clone())
    }
    pub fn validate(&self) -> Res<()> {
        if self.provider != Provider::Custom {
            let fixed = self.provider.preset();
            if self.url != fixed.url || self.protocol != fixed.protocol || self.claude_bearer {
                return Err("预设地址或协议已更改，请重新选择服务。".into());
            }
        } else if self.claude_bearer && self.protocol != Protocol::Messages {
            return Err("仅 Claude Messages 可切换认证方式。".into());
        }
        crate::ai::validate_url(&self.url)?;
        if self.model.trim().is_empty()
            || self.model.len() > 256
            || self.model.chars().any(char::is_control)
        {
            return Err("请填写有效的视觉模型名。".into());
        }
        Ok(())
    }
    fn binding(&self) -> String {
        format!(
            "HigloCapture/vision/v1/{:?}/{:?}/{}/{}",
            self.provider, self.protocol, self.claude_bearer, self.url
        )
    }
    pub fn has_key(&self) -> bool {
        self.protected_key.is_some()
    }
    pub fn uses_legacy(&self) -> bool {
        self.provider == Provider::Custom
            && self.protocol == Protocol::Chat
            && self.legacy_url.as_ref() == Some(&self.url)
    }
    pub fn key(&self) -> Res<Zeroizing<String>> {
        self.validate()?;
        let key = if let Some(text) = &self.protected_key {
            let bytes = STANDARD
                .decode(text)
                .map_err(|_| "Key 密文损坏，请重新填写。")?;
            let plain = dpapi(&bytes, &self.binding(), false)?;
            Zeroizing::new(
                std::str::from_utf8(&plain)
                    .map_err(|_| "Key 无法读取，请重新填写。")?
                    .to_owned(),
            )
        } else if self.uses_legacy() {
            Zeroizing::new(std::env::var("HIGLO_CAPTURE_API_KEY").unwrap_or_default())
        } else {
            Zeroizing::new(String::new())
        };
        check_key(&key)?;
        if key.is_empty() && self.provider.requires_key() {
            return Err("请先填写该服务的 API Key。".into());
        }
        Ok(key)
    }
    /// Prepare a request without writing a candidate (possibly incorrect) key to disk.
    pub fn prepared(&self, input: &str) -> Res<Self> {
        self.validate()?;
        let input = input.trim();
        let mut cfg = self.clone();
        if !input.is_empty() {
            check_key(input)?;
            cfg.protected_key =
                Some(STANDARD.encode(dpapi(input.as_bytes(), &self.binding(), true)?));
            cfg.legacy_url = None;
        } else if cfg.has_key() || cfg.provider.requires_key() {
            cfg.key()?;
        }
        if !cfg.uses_legacy() {
            cfg.legacy_url = None
        }
        Ok(cfg)
    }
    pub fn summary(&self) -> String {
        format!("{} · {}", self.provider.label(), self.model)
    }
}

fn check_key(input: &str) -> Res<()> {
    if input.len() > 4096 || !input.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("请只粘贴 Key 本身，不要包含空格、换行或 Bearer 前缀。".into());
    }
    Ok(())
}

fn dpapi(bytes: &[u8], context: &str, encrypt: bool) -> Res<Zeroizing<Vec<u8>>> {
    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_ptr().cast_mut(),
        }
    }
    if bytes.is_empty() || bytes.len() > 16384 {
        return Err("Key 长度或密文异常，请重新填写。".into());
    }
    let mut out = CRYPT_INTEGER_BLOB::default();
    let data = blob(bytes);
    let entropy = blob(context.as_bytes());
    // No CRYPTPROTECT_LOCAL_MACHINE: only the current Windows account can decrypt.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &data,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(if encrypt {
                "Windows 无法加密 Key，设置未保存。"
            } else {
                "Key 与账户或接口不匹配，请重新填写或移除。"
            }
            .into());
        }
        let data = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = Zeroizing::new(data.to_vec());
        data.zeroize();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Profiles {
    schema: u8,
    pub active: Option<Provider>,
    entries: BTreeMap<Provider, Config>,
}
impl Default for Profiles {
    fn default() -> Self {
        Self {
            schema: 1,
            active: None,
            entries: BTreeMap::new(),
        }
    }
}
impl Profiles {
    fn path() -> Res<PathBuf> {
        Ok(
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("缺少用户应用目录")?)
                .join("HigloCapture")
                .join("vision.json"),
        )
    }
    fn parse(data: &[u8]) -> Res<Self> {
        let bad = "AI 设置文件异常，已保留原文件，请检查 vision.json。";
        let value: serde_json::Value = serde_json::from_slice(data).map_err(|_| bad)?;
        if value.get("schema").is_none() {
            let mut cfg = Provider::Custom.preset();
            cfg.url = value["url"].as_str().ok_or(bad)?.to_owned();
            cfg.model = value["model"].as_str().ok_or(bad)?.to_owned();
            cfg.validate()?;
            cfg.legacy_url = Some(cfg.url.clone());
            let mut state = Self::default();
            state.activate(cfg);
            return Ok(state);
        }
        let state: Self = serde_json::from_value(value).map_err(|_| bad)?;
        if state.schema != 1
            || state
                .active
                .is_some_and(|p| !state.entries.contains_key(&p))
            || state
                .entries
                .iter()
                .any(|(p, c)| *p != c.provider || c.validate().is_err())
        {
            return Err(bad.into());
        }
        Ok(state)
    }
    pub fn read() -> Res<Self> {
        Self::read_path(&Self::path()?)
    }
    fn read_path(path: &std::path::Path) -> Res<Self> {
        use std::io::Read;
        const MAX: u64 = 256 * 1024;
        // A reader can briefly lose the race against a Windows ReplaceFile/MoveFileEx.
        // Do not treat a sharing violation as an empty profile or overwrite that file.
        for attempt in 0..5 {
            match std::fs::File::open(path) {
                Ok(file) => {
                    let mut bytes = Vec::new();
                    file.take(MAX + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|_| "AI 设置读取失败。")?;
                    if bytes.len() as u64 > MAX {
                        return Err("AI 设置文件过大，原文件已保留。".into());
                    }
                    return Self::parse(&bytes);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
                Err(e) if attempt < 4 && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                    std::thread::sleep(std::time::Duration::from_millis(15 * (attempt + 1)))
                }
                _ => return Err("AI 设置暂时无法读取，原文件已保留。请稍后重试。".into()),
            }
        }
        unreachable!()
    }
    pub fn get(&self, p: Provider) -> Config {
        self.entries.get(&p).cloned().unwrap_or_else(|| p.preset())
    }
    fn activate(&mut self, cfg: Config) {
        self.active = Some(cfg.provider);
        self.entries.insert(cfg.provider, cfg);
    }
    fn store(self) -> Res<Self> {
        let data = serde_json::to_vec_pretty(&self).map_err(|_| "无法生成设置")?;
        atomic_write(&Self::path()?, &data)?;
        Ok(self)
    }
    pub fn save(cfg: Config) -> Res<Self> {
        cfg.validate()?;
        let _ = cfg.key()?;
        let mut state = Self::read()?;
        state.activate(cfg);
        state.store()
    }
    pub fn forget(p: Provider) -> Res<Self> {
        let mut state = Self::read()?;
        if let Some(cfg) = state.entries.get_mut(&p) {
            cfg.protected_key = None;
            cfg.legacy_url = None;
            if state.active == Some(p) {
                state.active = None
            }
        }
        state.store()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn templates_work_with_one_key_and_no_other_fields() {
        for p in Provider::ALL {
            let cfg = p.preset();
            if p == Provider::Custom {
                continue;
            }
            cfg.validate().unwrap();
            if p.requires_key() {
                assert!(cfg.prepared("").is_err());
                let saved = cfg.prepared("test-only-key").unwrap();
                let mut profiles = Profiles::default();
                profiles.activate(saved);
                let json = serde_json::to_string(&profiles).unwrap();
                assert!(!json.contains("test-only-key"));
                let restored = Profiles::parse(json.as_bytes()).unwrap().get(p);
                assert_eq!(&**restored.key().unwrap(), "test-only-key");
                assert_eq!(
                    &**restored.prepared("").unwrap().key().unwrap(),
                    "test-only-key"
                );
                let mut other = restored.clone();
                other.url.push_str("/other");
                assert!(other.key().is_err());
            } else {
                assert!(cfg.prepared("").is_ok())
            }
        }
    }
    #[test]
    fn independent_profiles_and_custom_destination_binding() {
        let mut state = Profiles::default();
        let mut cfg = Provider::Custom.preset();
        cfg.model = "vision".into();
        cfg.url = "https://example.org/v1/messages".into();
        cfg.protocol = Protocol::Messages;
        let cfg = cfg.prepared("demo-key").unwrap();
        for i in 0..3 {
            let mut altered = cfg.clone();
            match i {
                0 => altered.url.push_str("-elsewhere"),
                1 => altered.protocol = Protocol::Chat,
                _ => altered.claude_bearer = true,
            }
            assert!(altered.prepared("").is_err());
            assert_eq!(
                &**altered.prepared("new-key").unwrap().key().unwrap(),
                "new-key"
            );
        }
        state.activate(cfg);
        state.activate(Provider::DeepSeek.preset().prepared("other-key").unwrap());
        assert_eq!(&**state.get(Provider::Custom).key().unwrap(), "demo-key");
        assert!(!state.get(Provider::OpenCode).has_key());
        assert_eq!(state.active, Some(Provider::DeepSeek));
    }
    #[test]
    fn legacy_only_on_original_destination() {
        let state = Profiles::parse(
            br#"{"url":"http://localhost:8912/v1/chat/completions","model":"local"}"#,
        )
        .unwrap();
        let mut c = state.get(Provider::Custom);
        assert!(c.uses_legacy());
        c.url = "https://example.com/v1/chat/completions".into();
        assert!(!c.uses_legacy());
        assert!(!c.has_key());
        assert!(Profiles::parse(br#"{"schema":999,"active":null,"entries":{}}"#).is_err());
        assert!(Profiles::parse(b"broken").is_err());
    }
    #[test]
    fn read_vision_retries_locked_profile_and_bounds_input() {
        use std::{io::Write, os::windows::fs::OpenOptionsExt};
        let tmp = std::env::temp_dir().join(format!(
            "higlo-capture-vision-{:?}.json",
            windows::core::GUID::new().unwrap()
        ));
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .share_mode(0)
            .open(&tmp)
            .unwrap();
        f.write_all(br#"{"url":"http://localhost:1010/v1/chat/completions","model":"lock-check"}"#)
            .unwrap();
        let task = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(35));
            drop(f);
        });
        let result = Profiles::read_path(&tmp).unwrap();
        task.join().unwrap();
        assert_eq!(result.get(Provider::Custom).model, "lock-check");
        std::fs::write(&tmp, vec![b' '; 256 * 1024 + 1]).unwrap();
        assert!(Profiles::read_path(&tmp).is_err());
        std::fs::remove_file(tmp).unwrap();
    }
    #[test]
    fn flexible_base_url_and_header_validation() {
        assert_eq!(
            Protocol::Chat.complete("https://example.com"),
            "https://example.com/v1/chat/completions"
        );
        assert_eq!(
            Protocol::Responses.complete("https://example.org/api/v1/"),
            "https://example.org/api/v1/responses"
        );
        assert_eq!(
            Protocol::Messages.complete("https://example.org/v1/messages"),
            "https://example.org/v1/messages"
        );
        assert_eq!(
            Protocol::Chat.complete("https://example.com/api/custom"),
            "https://example.com/api/custom"
        );
        for bad in ["bad\r\nX-Foo: 1", "Bearer foo", "🦊"] {
            assert!(check_key(bad).is_err())
        }
    }
}
