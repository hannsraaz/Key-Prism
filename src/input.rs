//! The GUI owns the hook and pumps Windows messages on the installing thread.
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

thread_local! {
    static SIGNAL: RefCell<Option<Arc<AtomicBool>>> = const {RefCell::new(None)};
}
unsafe extern "system" fn notify(code: i32, message: WPARAM, payload: LPARAM) -> LRESULT {
    if code == 0 && matches!(message as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        SIGNAL.with_borrow(|s| {
            if let Some(bit) = s {
                bit.store(true, Ordering::Release);
            }
        });
    }
    // Forward the original opaque pointer unchanged. Never read its contents.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, message, payload) }
}
pub struct TypingHook(HHOOK);
impl TypingHook {
    pub fn start(signal: Arc<AtomicBool>) -> Result<Self, String> {
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(notify),
                GetModuleHandleW(std::ptr::null()),
                0,
            )
        };
        if hook.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        SIGNAL.set(Some(signal));
        Ok(Self(hook))
    }
}
impl Drop for TypingHook {
    fn drop(&mut self) {
        unsafe {
            UnhookWindowsHookEx(self.0);
        }
        SIGNAL.set(None);
    }
}
