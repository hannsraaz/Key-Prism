use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use libloading::Library;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum HardwareError {
    #[error("{0}")]
    Session(#[from] std::io::Error),
    #[error("the vendor DLL could not be located")]
    MissingDll,
    #[error("could not load InsydeDCHU.dll: {0}")]
    Load(#[from] libloading::Error),
    #[error("unexpected SetDCHU_Data result: 0x{0:08X}")]
    UnexpectedResult(u32),
}

type SetDchuData = unsafe extern "system" fn(u32, *const u8, u32) -> u32;
type WriteAppSettings = unsafe extern "system" fn(u32, u32, u32, *const u8) -> u32;

struct LiveDriver {
    _guard: Session,
    _library: Library,
    set_dchu_data: SetDchuData,
    write_app_settings: WriteAppSettings,
}

enum Driver {
    DryRun,
    Live(LiveDriver),
}

struct Session(usize);
impl Session {
    fn claim() -> std::io::Result<Self> {
        use windows_sys::Win32::{
            Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
            System::Threading::CreateMutexW,
        };
        let name: Vec<u16> = r"Local\AcerRGB.SingleZone"
            .encode_utf16()
            .chain([0])
            .collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let session = Self(handle as usize);
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            return Err(std::io::Error::other(
                "AcerRGB is already controlling the keyboard",
            ));
        }
        Ok(session)
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0 as _);
        }
    }
}
fn packets([r, g, b]: [u8; 3]) -> ([u8; 4], [u8; 3], [u8; 1]) {
    ([g, r, b, 0xf0], [g, r, 0], [8])
}

#[derive(Debug, Clone, Default)]
pub struct HardwareStats {
    pub failed_writes: u64,
    pub last_results: Option<[u32; 3]>,
    pub max_latency_ms: f32,
    pub min_spacing_ms: Option<f64>,
    last_start: Option<std::time::Instant>,
    pub writes: u64,
    pub duplicate_writes_skipped: u64,
    pub last_latency_ms: f32,
    pub last_rgb: Option<[u8; 3]>,
    pub last_packet: Option<[u8; 4]>,
}

/// Serializes the complete vendor transaction. The type exposes no raw EC or
/// arbitrary command surface: only verified full-keyboard RGB writes exist.
pub struct Hardware {
    driver: Mutex<Driver>,
    stats: Mutex<HardwareStats>,
}

impl Hardware {
    pub fn new(live: bool) -> Result<Self, HardwareError> {
        let driver = if live {
            Driver::Live(load_driver()?)
        } else {
            Driver::DryRun
        };
        Ok(Self {
            driver: Mutex::new(driver),
            stats: Mutex::new(HardwareStats::default()),
        })
    }

    pub fn apply(&self, rgb: [u8; 3]) -> Result<(), HardwareError> {
        self.submit(rgb, false)
    }

    pub(crate) fn is_live(&self) -> bool {
        matches!(*self.driver.lock().unwrap(), Driver::Live(_))
    }

    pub(crate) fn submit(&self, rgb: [u8; 3], refresh: bool) -> Result<(), HardwareError> {
        let started = std::time::Instant::now();
        let mut stats = self.stats.lock().expect("hardware stats lock poisoned");
        if !refresh && stats.last_rgb == Some(rgb) {
            stats.duplicate_writes_skipped += 1;
            return Ok(());
        }

        let driver = self.driver.lock().expect("hardware driver lock poisoned");
        let (packet, settings_colour, mode) = packets(rgb);
        if let Driver::Live(live) = &*driver {
            // Verified Acer Aspire 7 A715-79G full-keyboard sequence only.
            let result =
                unsafe { (live.set_dchu_data)(0x67, packet.as_ptr(), packet.len() as u32) };
            if result != 0x67 {
                stats.failed_writes += 1;
                return Err(HardwareError::UnexpectedResult(result));
            }
            stats.last_results = Some(unsafe {
                let colour_result = (live.write_app_settings)(
                    2,
                    0x51,
                    settings_colour.len() as u32,
                    settings_colour.as_ptr(),
                );
                let mode_result = (live.write_app_settings)(2, 0x20, 1, mode.as_ptr());
                [result, colour_result, mode_result]
            });
        }
        stats.last_rgb = Some(rgb);
        stats.last_packet = Some(packet);
        stats.writes += 1;
        stats.last_latency_ms = started.elapsed().as_secs_f32() * 1000.0;
        stats.max_latency_ms = stats.max_latency_ms.max(stats.last_latency_ms);
        if let Some(previous) = stats.last_start.replace(started) {
            let gap = started.duration_since(previous).as_secs_f64() * 1000.0;
            stats.min_spacing_ms = Some(stats.min_spacing_ms.unwrap_or(gap).min(gap));
        }
        Ok(())
    }

    pub fn stats(&self) -> HardwareStats {
        self.stats
            .lock()
            .expect("hardware stats lock poisoned")
            .clone()
    }
}

fn load_driver() -> Result<LiveDriver, HardwareError> {
    let path = dll_candidates()
        .into_iter()
        .find(|path| path.exists())
        .ok_or(HardwareError::MissingDll)?;
    // `Library` stays in the struct so these copied function pointers remain valid.
    let library = unsafe { Library::new(path) }?;
    let set_dchu_data = unsafe { *library.get::<SetDchuData>(b"SetDCHU_Data\0")? };
    let write_app_settings = unsafe { *library.get::<WriteAppSettings>(b"WriteAppSettings\0")? };
    Ok(LiveDriver {
        _guard: Session::claim()?,
        _library: library,
        set_dchu_data,
        write_app_settings,
    })
}

fn dll_candidates() -> Vec<PathBuf> {
    let mut candidates = vec![];
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("vendor/InsydeDCHU.dll"));
        if dir.parent().and_then(Path::file_name) == Some(std::ffi::OsStr::new("target")) {
            candidates.push(dir.join("../../vendor/InsydeDCHU.dll"));
        }
    }
    if let Ok(root) = std::env::var("WINDIR") {
        candidates.push(Path::new(&root).join("System32/DriverStore/FileRepository/acpibridge1.inf_amd64_2a0208b3676c8a9c/InsydeDCHU.dll"));
        candidates.push(Path::new(&root).join("System32/DriverStore/FileRepository/acpibridge1.inf_amd64_6172acb3e289f51f/InsydeDCHU.dll"));
    }
    candidates.push(PathBuf::from(
        r"C:\Program Files (x86)\ControlCenter\InsydeDCHU.dll",
    ));
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dry_run_deduplicates_without_loading_vendor_dll() {
        let hardware = Hardware::new(false).unwrap();
        hardware.apply([10, 20, 30]).unwrap();
        hardware.apply([10, 20, 30]).unwrap();
        assert_eq!(hardware.stats().writes, 1);
        assert_eq!(hardware.stats().last_packet, Some([20, 10, 30, 240]));
        assert_eq!(packets([10, 20, 30]), ([20, 10, 30, 240], [20, 10, 0], [8]));
        assert_eq!(hardware.stats().duplicate_writes_skipped, 1);
    }
}
