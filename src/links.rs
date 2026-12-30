//! Only manage this installation's own shortcuts. Do not rewrite a foreign .lnk.
use crate::{
    win::{null_mut, string, wide},
    Res,
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::{Interface, PCWSTR},
    Win32::{
        System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ},
        UI::Shell::{IShellLinkW, ShellLink},
    },
};
use windows_sys::Win32::{
    System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
    UI::Shell::{SHGetFolderPathW, CSIDL_DESKTOPDIRECTORY, CSIDL_STARTUP},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    Foreign,
}
struct Apartment(bool);
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
fn shortcut_name() -> String {
    format!("{}.lnk", crate::APP_NAME)
}
fn folder(login: bool) -> Res<PathBuf> {
    let mut name = [0u16; 260];
    if unsafe {
        SHGetFolderPathW(
            null_mut(),
            if login {
                CSIDL_STARTUP
            } else {
                CSIDL_DESKTOPDIRECTORY
            } as _,
            null_mut(),
            0,
            name.as_mut_ptr(),
        )
    } < 0
    {
        return Err("无法打开当前用户的快捷方式目录。".into());
    }
    Ok(PathBuf::from(string(&name)).join(shortcut_name()))
}
pub fn status(login: bool) -> State {
    folder(login)
        .and_then(|f| manage(&f, None))
        .unwrap_or(State::Foreign)
}
pub fn toggle(login: bool, want: bool) -> Res<State> {
    manage(&folder(login)?, Some(want))
}
fn manage(file: &Path, want: Option<bool>) -> Res<State> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let _apt = Apartment(unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as _) >= 0 });
    let path = wide(&file.to_string_lossy());
    let locate = |e: windows::core::Error| format!("无法处理快捷方式，{e}");
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(locate)?;
        let persist: IPersistFile = link.cast().map_err(locate)?;
        let state = if file.try_exists().map_err(|e| e.to_string())? {
            let mut target = vec![0u16; 32768];
            let mut args = vec![0u16; 32768];
            if persist.Load(PCWSTR(path.as_ptr()), STGM_READ).is_err()
                || link.GetPath(&mut target, null_mut(), 0).is_err()
                || link.GetArguments(&mut args).is_err()
                || !string(&target).eq_ignore_ascii_case(&exe.to_string_lossy())
                || !string(&args).is_empty()
            {
                State::Foreign
            } else {
                State::On
            }
        } else {
            State::Off
        };
        match (state, want) {
            (State::Foreign, Some(_)) => Err("这里已有其他同名快捷方式，已保留原文件。".into()),
            (State::On, Some(false)) => {
                drop(persist);
                drop(link);
                fs::remove_file(file).map_err(|e| e.to_string())?;
                Ok(State::Off)
            }
            (State::Off, Some(true)) => {
                let target = wide(&exe.to_string_lossy());
                link.SetPath(PCWSTR(target.as_ptr())).map_err(locate)?;
                link.SetDescription(PCWSTR(wide(app_title!("截图与标注")).as_ptr()))
                    .map_err(locate)?;
                link.SetWorkingDirectory(PCWSTR(
                    wide(&exe.parent().ok_or("程序目录不可用")?.to_string_lossy()).as_ptr(),
                ))
                .map_err(locate)?;
                link.SetIconLocation(PCWSTR(target.as_ptr()), 0)
                    .map_err(locate)?;
                // Use a sibling then rename without replacement to preserve a concurrently created link.
                let tmp = file.with_file_name(format!(
                    ".higlo-capture-{}-{:?}.lnk",
                    std::process::id(),
                    std::thread::current().id()
                ));
                if tmp.exists() {
                    return Err("已有临时快捷方式，请稍后重试。".into());
                }
                persist
                    .Save(PCWSTR(wide(&tmp.to_string_lossy()).as_ptr()), true)
                    .map_err(locate)?;
                drop(persist);
                drop(link);
                if windows_sys::Win32::Storage::FileSystem::MoveFileW(
                    wide(&tmp.to_string_lossy()).as_ptr(),
                    path.as_ptr(),
                ) == 0
                {
                    let e = std::io::Error::last_os_error();
                    let _ = fs::remove_file(&tmp);
                    return Err(e.to_string());
                }
                Ok(State::On)
            }
            _ => Ok(state),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_roundtrip() {
        let dir = std::env::temp_dir().join(format!("higlo-shortcut-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let link = dir.join(shortcut_name());
        assert_eq!(link.file_name().unwrap(), "框个图.lnk");
        assert_eq!(manage(&link, Some(true)).unwrap(), State::On);
        assert_eq!(manage(&link, None).unwrap(), State::On);
        assert_eq!(manage(&link, Some(false)).unwrap(), State::Off);
        fs::write(&link, b"foreign").unwrap();
        assert_eq!(manage(&link, None).unwrap(), State::Foreign);
        assert!(manage(&link, Some(false)).is_err());
        assert!(manage(&link, Some(true)).is_err());
        assert_eq!(fs::read(&link).unwrap(), b"foreign");
        fs::remove_file(&link).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
