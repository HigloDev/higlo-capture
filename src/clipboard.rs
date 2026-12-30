//! Build a complete payload before requesting the Windows clipboard.
//! Until Windows accepts the handle, every exit path keeps ownership here.
use crate::{
    win::{fail, wide},
    Frame, Res,
};
use std::{ffi::c_void, ptr::NonNull, time::Duration};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND},
    },
    UI::WindowsAndMessaging::IsWindow,
};

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;
const HEADER: usize = 40;

enum Payload<'a> {
    Words(&'a [u16]),
    Picture(&'a Frame),
}

impl Payload<'_> {
    fn format(&self) -> u32 {
        match self {
            Self::Words(_) => CF_UNICODETEXT,
            Self::Picture(_) => CF_DIB,
        }
    }

    fn size(&self) -> usize {
        match self {
            Self::Words(units) => std::mem::size_of_val(*units),
            Self::Picture(image) => HEADER + image.bgra.len(),
        }
    }

    fn render(&self, storage: &mut [u8]) {
        match self {
            Self::Words(words) => {
                for (out, value) in storage.as_chunks_mut::<2>().0.iter_mut().zip(*words) {
                    *out = value.to_le_bytes();
                }
            }
            Self::Picture(image) => {
                // CF_DIB begins at BITMAPINFOHEADER, without a BMP file header.
                let (info, bits) = storage.split_at_mut(HEADER);
                info.fill(0);
                info[..4].copy_from_slice(&(HEADER as u32).to_le_bytes());
                info[4..8].copy_from_slice(&image.width().to_le_bytes());
                info[8..12].copy_from_slice(&image.height().to_le_bytes());
                info[12..14].copy_from_slice(&1u16.to_le_bytes());
                info[14..16].copy_from_slice(&32u16.to_le_bytes());
                info[20..24].copy_from_slice(&(bits.len() as u32).to_le_bytes());
                // Positive height denotes bottom-up rows. No second frame allocation.
                let pitch = image.stride();
                let rows = image.bgra.rchunks_exact(pitch);
                for (dst, src) in bits.chunks_exact_mut(pitch).zip(rows) {
                    dst.copy_from_slice(src);
                }
            }
        }
    }
}

struct Block(NonNull<c_void>);
struct Locked<'a>(&'a Block);
struct Access;

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        unsafe {
            GlobalUnlock(self.0.raw());
        }
    }
}
impl Drop for Block {
    fn drop(&mut self) {
        unsafe {
            GlobalFree(self.raw());
        }
    }
}
impl Drop for Access {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

impl Block {
    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    fn prepare(payload: &Payload<'_>) -> Res<Self> {
        let len = payload.size();
        // GHND supplies movable, zeroed backing storage before a slice is formed.
        let mem = unsafe { GlobalAlloc(GHND, len) };
        let block = Self(NonNull::new(mem).ok_or_else(|| fail("无法分配剪贴板内存"))?);
        let addr = unsafe { GlobalLock(block.raw()) };
        let bytes = NonNull::new(addr.cast::<u8>()).ok_or_else(|| fail("无法访问剪贴板内存"))?;
        {
            let _lock = Locked(&block);
            // Only this block owns the initialized bytes. No pointer survives the lock.
            payload.render(unsafe { std::slice::from_raw_parts_mut(bytes.as_ptr(), len) });
        }
        Ok(block)
    }
}

impl Access {
    fn acquire(owner: HWND) -> Res<Self> {
        if owner.is_null() || unsafe { IsWindow(owner) } == 0 {
            return Err("当前窗口已关闭，无法复制。".into());
        }
        for delay in [0, 5, 10, 20, 40, 75] {
            if delay > 0 {
                std::thread::sleep(Duration::from_millis(delay));
            }
            if unsafe { OpenClipboard(owner) } != 0 {
                return Ok(Self);
            }
        }
        Err("剪贴板正忙，请再试一次。".into())
    }

    fn publish(self, format: u32, block: Block) -> Res<()> {
        if unsafe { EmptyClipboard() } == 0 {
            return Err(fail("无法清空剪贴板"));
        }
        let accepted = unsafe { SetClipboardData(format, block.raw()) };
        if accepted.is_null() {
            return Err(fail("无法提交剪贴板内容"));
        }
        // The OS now owns the allocation. Access still closes when we return.
        std::mem::forget(block);
        Ok(())
    }
}

fn transfer(owner: HWND, content: Payload<'_>) -> Res<()> {
    let ready = Block::prepare(&content)?;
    Access::acquire(owner)?.publish(content.format(), ready)
}

pub fn copy_text(owner: HWND, text: &str) -> Res<()> {
    transfer(owner, Payload::Words(&wide(text)))
}

pub fn copy_image(owner: HWND, frame: &Frame) -> Res<()> {
    transfer(owner, Payload::Picture(frame))
}

#[cfg(test)]
pub fn image_dib(frame: &Frame) -> Vec<u8> {
    let plan = Payload::Picture(frame);
    let mut dest = vec![0; plan.size()];
    plan.render(&mut dest);
    dest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_has_a_positive_height_and_reversed_rows() {
        let image = Frame::from_dib(1, 2, vec![10, 20, 30, 255, 40, 50, 60, 255]).unwrap();
        let data = image_dib(&image);
        assert_eq!(data.len(), 48);
        assert_eq!(
            &data[..16],
            &[40, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0]
        );
        assert_eq!(&data[16..24], &[0, 0, 0, 0, 8, 0, 0, 0]);
        assert!(data[24..40].iter().all(|&b| b == 0));
        assert_eq!(&data[40..], &[40, 50, 60, 255, 10, 20, 30, 255]);
    }

    #[test]
    fn text_block_contains_terminated_utf16_and_can_be_freed() {
        let text = wide("图📷文");
        let words = Payload::Words(&text);
        let block = Block::prepare(&words).unwrap();
        assert_eq!(words.format(), 13);
        // Only look at the test's own memory, never at the OS clipboard.
        let ptr = unsafe { GlobalLock(block.raw()) }.cast::<u16>();
        assert!(!ptr.is_null());
        let _guard = Locked(&block);
        assert_eq!(
            unsafe { std::slice::from_raw_parts(ptr, text.len()) },
            &[0x56fe, 0xd83d, 0xdcf7, 0x6587, 0]
        );
    }

    #[test]
    fn invalid_owner_stops_before_access() {
        assert!(copy_text(std::ptr::null_mut(), "test").is_err());
    }
}
