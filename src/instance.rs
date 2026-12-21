use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0},
    System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
};

// An auto-reset event remembers a launch even while the first window is starting.
// The caller supplies a NUL-terminated UTF-16 name.
pub fn claim(name: &[u16]) -> std::io::Result<Option<OwnedHandle>> {
    assert_eq!(name.last(), Some(&0));
    let raw = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let existing = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    if existing {
        if unsafe { SetEvent(raw) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        return Ok(None);
    }
    Ok(Some(event))
}

// Windows can suppress redraws entirely while the viewport is hidden.
pub fn restore(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SW_SHOW, ShowWindowAsync,
    };
    unsafe {
        let cmd = if IsIconic(hwnd as _) != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        ShowWindowAsync(hwnd as _, cmd);
    }
}

// The listener lives for the GUI process lifetime and sleeps without polling.
pub fn listen(event: OwnedHandle, ctx: eframe::egui::Context, hwnd: isize) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("reopen".into())
        .spawn(move || {
            while unsafe { WaitForSingleObject(event.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
                super::REOPEN.store(true, std::sync::atomic::Ordering::Release);
                restore(hwnd);
                ctx.request_repaint();
            }
        })?;
    Ok(())
}

#[test]
fn relaunch_signals_existing_instance_and_exit_releases_name() {
    use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
    let name = format!("Local\\KeyPrism.Test.{}\0", std::process::id())
        .encode_utf16()
        .collect::<Vec<_>>();
    let owner = claim(&name).unwrap().unwrap();
    for _ in 0..2 {
        assert!(claim(&name).unwrap().is_none());
        assert_eq!(
            unsafe { WaitForSingleObject(owner.as_raw_handle(), 0) },
            WAIT_OBJECT_0
        );
        assert_eq!(
            unsafe { WaitForSingleObject(owner.as_raw_handle(), 0) },
            WAIT_TIMEOUT
        );
    }
    drop(owner);
    assert!(claim(&name).unwrap().is_some());
}
