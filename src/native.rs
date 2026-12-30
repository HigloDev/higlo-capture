//! Ownership for Win32 resources whose close routine takes one handle.
//! No cloning and no thread transfer. A failed acquisition creates no owner.
use crate::{win::fail, Res};
use std::{ffi::c_void, ptr::NonNull};

type Close = unsafe extern "system" fn(*mut c_void) -> i32;

pub(crate) struct OwnedHandle {
    value: NonNull<c_void>,
    close: Close,
}

impl OwnedHandle {
    /// # Safety
    /// A non-null value must be newly owned and released exactly once by close.
    /// Never adopt a borrowed handle, a pseudo-handle or INVALID_HANDLE_VALUE.
    pub(crate) unsafe fn take(raw: *mut c_void, close: Close, context: &str) -> Res<Self> {
        let value = NonNull::new(raw).ok_or_else(|| fail(context))?;
        Ok(Self { value, close })
    }

    pub(crate) fn raw(&self) -> *mut c_void {
        self.value.as_ptr()
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // The acquiring module supplies the matching OS release function.
        unsafe {
            (self.close)(self.raw());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "system" fn record(raw: *mut c_void) -> i32 {
        let count = unsafe { &mut *raw.cast::<u32>() };
        *count += 1;
        1
    }

    #[test]
    fn partial_acquisition_releases_only_valid_handles() {
        fn early_exit(counter: &mut u32) -> Res<()> {
            unsafe {
                let _first =
                    OwnedHandle::take(std::ptr::from_mut(counter).cast(), record, "first")?;
                let _missing = OwnedHandle::take(std::ptr::null_mut(), record, "second")?;
            }
            Ok(())
        }
        let mut n = 0;
        assert!(early_exit(&mut n).unwrap_err().contains("second"));
        assert_eq!(n, 1);
    }

    #[test]
    fn moving_a_handle_transfers_one_cleanup() {
        let mut n = 0u32;
        let addr = std::ptr::from_mut(&mut n).cast();
        let h = unsafe { OwnedHandle::take(addr, record, "test") }.unwrap();
        let moved = Some(h);
        assert_eq!(moved.as_ref().unwrap().raw(), addr);
        drop(moved);
        assert_eq!(n, 1);
    }
}
