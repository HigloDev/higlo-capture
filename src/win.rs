#[cfg(test)]
pub use crate::clipboard::image_dib;
pub use crate::clipboard::{copy_image, copy_text};
use crate::{geom::*, native::OwnedHandle, Frame, Res};
pub use std::ptr::{null, null_mut};
pub use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows_sys::Win32::{
    Graphics::Dwm::*,
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
    UI::Controls::Dialogs::*,
};

pub const DEACTIVATE: u32 = WM_APP + 23;
pub const REPAINT: u32 = WM_APP + 20;
pub const CLOSE: u32 = WM_APP + 21;
pub const COMMAND: u32 = WM_APP + 22;
/// Convert user-visible text without letting an embedded NUL hide the rest.
pub fn wide(s: &str) -> Vec<u16> {
    let mut units = Vec::with_capacity(s.len() + 1);
    units.extend(s.encode_utf16().map(|u| if u == 0 { 0xfffd } else { u }));
    units.push(0);
    units
}

// OPENFILENAMEW uses pairs of strings terminated by an extra zero.
fn save_filters(text: bool) -> Vec<u16> {
    let pairs: &[(&str, &str)] = if text {
        &[("文本文件 (*.txt)", "*.txt")]
    } else {
        &[
            ("PNG 图片 (*.png)", "*.png"),
            ("JPEG 图片 (*.jpg;*.jpeg)", "*.jpg;*.jpeg"),
            ("WebP 图片 (*.webp)", "*.webp"),
        ]
    };
    let mut data = Vec::new();
    for (label, pattern) in pairs {
        data.extend(wide(label));
        data.extend(wide(pattern));
    }
    data.push(0);
    data
}
pub fn string(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|x| *x == 0).unwrap_or(buf.len())])
}
pub fn fail(what: &str) -> String {
    format!("{what}（{}）", std::io::Error::last_os_error())
}
pub fn msg(h: HWND, text: &str) {
    unsafe {
        MessageBoxW(
            h,
            wide(text).as_ptr(),
            wide(crate::APP_NAME).as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_TOPMOST,
        );
    }
}
pub fn confirm(h: HWND, text: &str) -> bool {
    unsafe {
        MessageBoxW(
            h,
            wide(text).as_ptr(),
            wide(app_title!("确认")).as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_TOPMOST | MB_SETFOREGROUND,
        ) == IDYES
    }
}
pub fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(null()) }
}
pub fn icon() -> HICON {
    unsafe { LoadIconW(instance(), 1usize as _) }
}
pub fn screen() -> R {
    unsafe {
        r(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}
pub fn monitor(pos: P) -> R {
    monitor_bounds(pos, false)
}
pub fn workarea(pos: P) -> R {
    monitor_bounds(pos, true)
}
pub fn dpi_at(pos: P) -> i32 {
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        let h = MonitorFromPoint(POINT { x: pos.x, y: pos.y }, MONITOR_DEFAULTTONEAREST);
        let (mut x, mut y) = (96, 96);
        if GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y) < 0 {
            x = GetDpiForSystem()
        }
        (x as i32).clamp(96, 480)
    }
}
fn monitor_bounds(pos: P, work: bool) -> R {
    unsafe {
        let h = MonitorFromPoint(POINT { x: pos.x, y: pos.y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        if GetMonitorInfoW(h, &mut mi) == 0 {
            return screen();
        }
        let b = if work { mi.rcWork } else { mi.rcMonitor };
        r(b.left, b.top, b.right - b.left, b.bottom - b.top)
    }
}
pub fn cursor() -> P {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        p(pt.x, pt.y)
    }
}
pub fn point(l: LPARAM) -> P {
    p(l as i16 as i32, (l >> 16) as i16 as i32)
}
pub fn down(v: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(v as i32) < 0 }
}
pub fn pointer(kind: *const u16) {
    unsafe {
        SetCursor(LoadCursorW(null_mut(), kind));
    }
}
pub fn find(class: &str) -> HWND {
    unsafe { FindWindowW(wide(class).as_ptr(), null()) }
}
pub fn dispatch(m: &MSG) {
    unsafe {
        TranslateMessage(m);
        DispatchMessageW(m);
    }
}
pub fn next() -> Option<MSG> {
    unsafe {
        let mut m = MSG::default();
        (GetMessageW(&mut m, null_mut(), 0, 0) > 0).then_some(m)
    }
}
unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == crate::tray::RESTART.load(std::sync::atomic::Ordering::Relaxed) {
        PostMessageW(h, crate::tray::RESTORE, 0, 0);
        return 0;
    }
    match m {
        crate::tray::TRAY => {
            PostMessageW(h, crate::tray::TRAY_EVENT, w, l);
            0
        }
        WM_ACTIVATE if (w & 0xffff) == WA_INACTIVE as usize => {
            PostMessageW(h, DEACTIVATE, 0, 0);
            DefWindowProcW(h, m, w, l)
        }
        WM_ERASEBKGND => 1,
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => crate::ui::control_color(h, w as HDC, l as HWND),
        WM_PAINT => {
            ValidateRect(h, null());
            PostMessageW(h, REPAINT, 0, 0);
            0
        }
        WM_CLOSE => {
            PostMessageW(h, CLOSE, 0, 0);
            0
        }
        WM_COMMAND => {
            PostMessageW(h, COMMAND, w, l);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
pub struct Window(pub HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
impl Window {
    pub fn new(class: &str, title: &str, b: R, style: u32, ex: u32) -> Res<Self> {
        unsafe {
            let name = wide(class);
            let wc = WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(procedure),
                hInstance: instance(),
                hIcon: icon(),
                lpszClassName: name.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let h = CreateWindowExW(
                ex,
                name.as_ptr(),
                wide(title).as_ptr(),
                style,
                b.x,
                b.y,
                b.w,
                b.h,
                null_mut(),
                null_mut(),
                instance(),
                null(),
            );
            if h.is_null() {
                Err(fail("无法创建窗口"))
            } else {
                Ok(Self(h))
            }
        }
    }
    pub fn show(&self) {
        unsafe {
            ShowWindow(self.0, SW_SHOW);
            SetForegroundWindow(self.0);
            SetFocus(self.0);
        }
    }
    pub fn hide(&self) {
        unsafe {
            ShowWindow(self.0, SW_HIDE);
        }
    }
    pub fn title(&self, s: &str) {
        unsafe {
            SetWindowTextW(self.0, wide(s).as_ptr());
        }
    }
}
pub fn child(
    parent: HWND,
    class: &str,
    text: &str,
    b: R,
    style: u32,
    id: usize,
    font: HFONT,
) -> HWND {
    unsafe {
        let h = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
            b.x,
            b.y,
            b.w,
            b.h,
            parent,
            id as _,
            instance(),
            null(),
        );
        SendMessageW(h, WM_SETFONT, font as usize, 1);
        h
    }
}
pub fn read_edit(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h) + 1;
        let mut buf = vec![0; n as usize];
        GetWindowTextW(h, buf.as_mut_ptr(), n);
        string(&buf)
    }
}
pub struct Font(Option<OwnedHandle>);
impl Font {
    pub fn handle(&self) -> HFONT {
        self.0.as_ref().map_or(null_mut(), OwnedHandle::raw)
    }
    pub fn new(px: i32, bold: bool) -> Self {
        Self::styled(
            px,
            "Microsoft YaHei UI",
            if bold { 600 } else { 400 },
            false,
            false,
        )
    }
    pub fn styled(px: i32, face: &str, weight: i32, italic: bool, underline: bool) -> Self {
        unsafe {
            let handle = CreateFontW(
                -px,
                0,
                0,
                0,
                weight,
                italic as u32,
                underline as u32,
                0,
                DEFAULT_CHARSET as _,
                0,
                0,
                ANTIALIASED_QUALITY as _,
                0,
                wide(face).as_ptr(),
            );
            // A null handle leaves the default system font in use.
            Self(OwnedHandle::take(handle, DeleteObject, "无法创建字体").ok())
        }
    }
}
pub fn windows(area: R) -> Vec<R> {
    unsafe extern "system" fn visit(h: HWND, l: LPARAM) -> i32 {
        let (out, b) = &mut *(l as *mut (Vec<R>, R));
        if IsWindowVisible(h) == 0
            || IsIconic(h) != 0
            || h == GetShellWindow()
            || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0
        {
            return 1;
        }
        let mut hidden = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&mut hidden as *mut u32).cast(), 4);
        if hidden != 0 {
            return 1;
        }
        let mut rc = RECT::default();
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut rc as *mut RECT).cast(),
            size_of::<RECT>() as _,
        ) < 0
            && GetWindowRect(h, &mut rc) == 0
        {
            return 1;
        }
        let v = r(rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top).clip(*b);
        if v.w > 16 && v.h > 16 {
            out.push(v.by(-b.x, -b.y));
        }
        1
    }
    let mut ctx = (Vec::<R>::new(), area);
    unsafe {
        EnumWindows(Some(visit), &mut ctx as *mut _ as isize);
    }
    ctx.0
}
pub fn header(w: i32, h: i32) -> BITMAPINFOHEADER {
    BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as _,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..Default::default()
    }
}
/// One owner for the selected surface. Fields drop in declaration order:
/// restore the stock bitmap, release our bitmap, then close its memory DC.
pub struct Dib {
    pub dc: HDC,
    previous: HGDIOBJ,
    _bitmap: OwnedHandle,
    _memory_dc: OwnedHandle,
    ptr: std::ptr::NonNull<u8>,
    pub w: i32,
    pub h: i32,
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
        }
    }
}
impl Dib {
    pub fn new(w: i32, h: i32) -> Res<Self> {
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 100_000_000 {
            return Err("图像尺寸超限".into());
        }
        let info = BITMAPINFO {
            bmiHeader: header(w, h),
            ..Default::default()
        };
        unsafe {
            let surface =
                OwnedHandle::take(CreateCompatibleDC(null_mut()), DeleteDC, "无法创建画布")?;
            let dc = surface.raw();
            let mut data = null_mut();
            let handle = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
            let bitmap = OwnedHandle::take(handle, DeleteObject, "无法分配图像")?;
            let ptr = std::ptr::NonNull::new(data.cast::<u8>()).ok_or("无法访问画布像素")?;
            let previous = SelectObject(dc, bitmap.raw());
            if previous.is_null() {
                return Err(fail("无法载入图像"));
            }
            Ok(Self {
                dc,
                previous,
                _bitmap: bitmap,
                _memory_dc: surface,
                ptr,
                w,
                h,
            })
        }
    }
    pub fn area(&self) -> R {
        r(0, 0, self.w, self.h)
    }
    pub fn pixels(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.ptr.as_ptr(), (self.w * self.h * 4) as usize)
        }
    }
    pub fn present(&self, h: HWND) {
        unsafe {
            let dst = GetDC(h);
            BitBlt(dst, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
            ReleaseDC(h, dst);
        }
    }
    pub fn blit(&self, src: &Dib, b: R) {
        unsafe {
            BitBlt(self.dc, b.x, b.y, b.w, b.h, src.dc, b.x, b.y, SRCCOPY);
        }
    }
    pub fn stretch(&self, src: &Dib, from: R, to: R, smooth: bool) {
        unsafe {
            SetStretchBltMode(self.dc, if smooth { HALFTONE } else { COLORONCOLOR });
            StretchBlt(
                self.dc, to.x, to.y, to.w, to.h, src.dc, from.x, from.y, from.w, from.h, SRCCOPY,
            );
        }
    }
    pub fn from_frame(frame: &Frame) -> Res<Self> {
        let mut d = Self::new(frame.width() as i32, frame.height() as i32)?;
        d.pixels().copy_from_slice(&frame.bgra);
        Ok(d)
    }
    pub fn extract(&mut self, b: R) -> Res<Frame> {
        if b != b.clip(self.area()) || b.w <= 0 || b.h <= 0 {
            return Err("选区超出画面".into());
        }
        let stride = self.w as usize * 4;
        let mut out = Vec::with_capacity((b.w * b.h * 4) as usize);
        let data = self.pixels();
        for i in b.y..b.bottom() {
            let offset = i as usize * stride + b.x as usize * 4;
            out.extend_from_slice(&data[offset..offset + b.w as usize * 4]);
        }
        for px in out.as_chunks_mut::<4>().0 {
            px[3] = 255
        }
        Frame::from_dib(b.w, b.h, out)
    }
}
pub fn capture(b: R) -> Res<Dib> {
    unsafe {
        let mut d = Dib::new(b.w, b.h)?;
        let src = GetDC(null_mut());
        if src.is_null() {
            return Err(fail("无法读取屏幕"));
        }
        let ok = BitBlt(d.dc, 0, 0, b.w, b.h, src, b.x, b.y, SRCCOPY | CAPTUREBLT);
        ReleaseDC(null_mut(), src);
        if ok == 0 {
            return Err(fail("屏幕捕获失败"));
        }
        for px in d.pixels().as_chunks_mut::<4>().0 {
            px[3] = 255
        }
        Ok(d)
    }
}
pub fn encode(f: &Frame, ext: &str, quality: i32) -> Res<Vec<u8>> {
    let mut buf = Vec::new();
    match ext.to_ascii_lowercase().as_str() {
        "png" => return f.encode_png(),
        "jpg" | "jpeg" => {
            let bound =
                |n: u32| u16::try_from(n).map_err(|_| "JPEG 单边不能超过 65535 像素，请改用 PNG。");
            jpeg_encoder::Encoder::new(&mut buf, quality.clamp(45, 100) as u8)
                .encode(
                    &f.bgra,
                    bound(f.width())?,
                    bound(f.height())?,
                    jpeg_encoder::ColorType::Bgra,
                )
                .map_err(|e| e.to_string())?
        }
        "webp" => {
            if f.width() > 16383 || f.height() > 16383 {
                return Err("WebP 单边不能超过 16383 像素，请改用 PNG。".into());
            }
            image_webp::WebPEncoder::new(&mut buf)
                .encode(&f.rgb(), f.width(), f.height(), image_webp::ColorType::Rgb8)
                .map_err(|e| e.to_string())?
        }
        _ => return Err("请使用 .png、.jpg 或 .webp 图片扩展名。".into()),
    }
    Ok(buf)
}
fn save_file(owner: HWND, text: Option<&str>, frame: Option<&Frame>) -> Res<bool> {
    use crate::prefs::{Prefs, FORMATS};
    let cfg = Prefs::load();
    unsafe {
        let mut time = SYSTEMTIME::default();
        GetLocalTime(&mut time);
        let plain = text.is_some();
        let default = if plain { "txt" } else { FORMATS[cfg.format] };
        let mut name = wide(&format!(
            "{}_{:04}{:02}{:02}_{:02}{:02}{:02}.{}",
            cfg.prefix,
            time.wYear,
            time.wMonth,
            time.wDay,
            time.wHour,
            time.wMinute,
            time.wSecond,
            default
        ));
        name.resize(32768, 0);
        let filter = save_filters(plain);
        let ext = wide(default);
        let mut dlg = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as _,
            hwndOwner: owner,
            lpstrFilter: filter.as_ptr(),
            nFilterIndex: if plain { 1 } else { cfg.format as u32 + 1 },
            lpstrFile: name.as_mut_ptr(),
            nMaxFile: name.len() as _,
            lpstrDefExt: ext.as_ptr(),
            Flags: OFN_OVERWRITEPROMPT | OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        if GetSaveFileNameW(&mut dlg) == 0 {
            let code = CommDlgExtendedError();
            return if code == 0 {
                Ok(false)
            } else {
                Err(format!("无法打开保存窗口（{code}）"))
            };
        }
        let mut path = std::path::PathBuf::from(string(&name));
        if path.extension().is_none() {
            let suffix = if plain {
                "txt"
            } else {
                FORMATS[(dlg.nFilterIndex.saturating_sub(1) as usize).min(2)]
            };
            path.set_extension(suffix);
            if path.exists() && !confirm(owner, &format!("覆盖已有文件 {}？", path.display()))
            {
                return Ok(false);
            }
        }
        let suffix = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let data = match (text, frame) {
            (Some(s), _) if suffix.eq_ignore_ascii_case("txt") => s.as_bytes().to_vec(),
            (_, Some(f)) => encode(f, suffix, cfg.quality)?,
            _ => return Err("请使用 .txt 文件扩展名。".into()),
        };
        std::fs::write(path, data).map_err(|e| format!("保存失败，{e}"))?;
        Ok(true)
    }
}
pub fn save(owner: HWND, f: &Frame) -> Res<bool> {
    save_file(owner, None, Some(f))
}
pub fn save_text(owner: HWND, s: &str) -> Res<bool> {
    save_file(owner, Some(s), None)
}
#[cfg(test)]
mod lifetime_tests {
    use super::*;
    #[test]
    fn user_text_preserves_surrogate_pairs_and_shows_interior_nul() {
        assert_eq!(wide(""), [0]);
        let text = wide("截📷\0图");
        assert_eq!(text.last(), Some(&0));
        assert_eq!(string(&text), "截📷�图");
    }

    #[test]
    fn file_dialog_uses_double_terminator_only_at_end() {
        for (is_text, expected) in [
            (true, vec!["*.txt"]),
            (false, vec!["*.png", "*.jpg;*.jpeg", "*.webp"]),
        ] {
            let filter = save_filters(is_text);
            assert!(filter.ends_with(&[0, 0]));
            let parts: Vec<_> = filter[..filter.len() - 2]
                .split(|&u| u == 0)
                .map(|s| String::from_utf16(s).unwrap())
                .collect();
            assert_eq!(parts.len(), expected.len() * 2);
            for (pair, mask) in parts.as_chunks::<2>().0.iter().zip(expected) {
                assert!(pair[0].contains(pair[1].as_str()));
                assert_eq!(pair[1], mask);
            }
        }
    }

    #[test]
    fn drawing_objects_are_released_after_the_surface() {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS,
        };
        // GDI counts are process-wide. Run in isolation even if Cargo runs tests in parallel.
        const RUN: &str = "HIGLO_TEST_GDI_CHILD";
        if std::env::var_os(RUN).is_none() {
            let check = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "win::lifetime_tests::drawing_objects_are_released_after_the_surface",
                    "--nocapture",
                ])
                .env(RUN, "1")
                .output()
                .unwrap();
            assert!(
                check.status.success()
                    && String::from_utf8_lossy(&check.stdout).contains("1 passed"),
                "{}\n{}",
                String::from_utf8_lossy(&check.stdout),
                String::from_utf8_lossy(&check.stderr)
            );
            eprint!("{}", String::from_utf8_lossy(&check.stderr));
            return;
        }
        let used = || unsafe {
            GdiFlush();
            GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS)
        };
        let before = used();
        for step in 0..100 {
            let mut surface = Dib::new(14 + step, 9).unwrap();
            let face = Font::new(18, step % 2 == 0);
            assert_eq!(surface.pixels().len(), (14 + step as usize) * 9 * 4);
            assert_eq!(
                unsafe { GetCurrentObject(surface.dc, OBJ_BITMAP as u32) },
                surface._bitmap.raw()
            );
            assert!(!face.handle().is_null());
            assert!(used() >= before + 3);
        }
        let after = used();
        eprintln!("100 GDI cycles, live objects before={before}, after={after}");
        assert_eq!(after, before);
    }
}
