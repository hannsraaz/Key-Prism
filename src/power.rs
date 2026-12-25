use acer_rgb_single_zone::engine::{Engine, PowerEvent};
use std::sync::{Arc, Mutex, Weak};
use windows_sys::Win32::{
    Foundation::HWND,
    System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
    UI::{
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

static TARGET: Mutex<Weak<Engine>> = Mutex::new(Weak::new());

fn source(engine: &Engine) {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) } != 0 && status.ACLineStatus <= 1 {
        engine.power_event(PowerEvent::Source(status.ACLineStatus == 0));
    }
}

pub fn target(engine: &Arc<Engine>) {
    *TARGET.lock().unwrap() = Arc::downgrade(engine);
    source(engine);
}

pub fn install(hwnd: isize) -> bool {
    unsafe { SetWindowSubclass(hwnd as _, Some(window_proc), 1, 0) != 0 }
}

// Windows sends these even while the main window is hidden in the tray.
// Never open the DLL or wait on a lighting transaction in the window procedure.
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _id: usize,
    _data: usize,
) -> isize {
    if msg == WM_POWERBROADCAST
        && let Some(engine) = TARGET.lock().ok().and_then(|t| t.upgrade())
    {
        match w as u32 {
            PBT_APMSUSPEND => engine.power_event(PowerEvent::Suspend),
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL => {
                source(&engine);
                engine.power_event(PowerEvent::Resume);
            }
            PBT_APMPOWERSTATUSCHANGE => source(&engine),
            _ => {}
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}
