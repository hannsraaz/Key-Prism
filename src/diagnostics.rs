use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

const LIMIT: u64 = 256 * 1024;

pub(crate) struct Log {
    queue: Option<mpsc::SyncSender<String>>,
    worker: Option<thread::JoinHandle<()>>,
    live: bool,
    failed: Arc<AtomicBool>,
    path: PathBuf,
}

impl Log {
    pub fn new(live: bool, path: PathBuf, failed: Arc<AtomicBool>) -> Self {
        Self {
            queue: None,
            worker: None,
            live,
            failed,
            path,
        }
    }
    pub fn enable(&mut self, enabled: bool) {
        if enabled == self.queue.is_some() {
            return;
        }
        if !enabled {
            self.close();
            return;
        }
        let (tx, rx) = mpsc::sync_channel::<String>(64);
        let path = self.path.clone();
        let failed = self.failed.clone();
        self.failed.store(false, Ordering::Relaxed);
        match thread::Builder::new()
            .name("KeyPrism diagnostics".into())
            .spawn(move || {
                for line in rx {
                    if append(&path, &line).is_err() {
                        failed.store(true, Ordering::Relaxed);
                    }
                }
            }) {
            Ok(worker) => {
                self.worker = Some(worker);
                self.queue = Some(tx);
                self.event("diagnostics enabled");
            }
            Err(_) => self.failed.store(true, Ordering::Relaxed),
        }
    }
    pub fn event(&self, msg: &str) {
        let Some(tx) = &self.queue else { return };
        let mut t = windows_sys::Win32::Foundation::SYSTEMTIME::default();
        unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
        let mode = if self.live { "keyboard" } else { "preview" };
        let line = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} [{mode}] {msg}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
        if tx.try_send(line).is_err() {
            self.failed.store(true, Ordering::Relaxed);
        }
    }
    fn close(&mut self) {
        self.event("diagnostics ended");
        self.queue.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl Drop for Log {
    fn drop(&mut self) {
        self.close();
    }
}

fn append(path: &Path, line: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    if fs::metadata(path).is_ok_and(|m| m.len() + line.len() as u64 + 1 > LIMIT) {
        fs::rename(path, path.with_extension("previous.log"))?;
    }
    writeln!(
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?,
        "{line}"
    )
}

#[test]
fn rotates_local_log() {
    let path = std::env::temp_dir().join(format!("prism-rotation-{}.log", std::process::id()));
    fs::write(&path, vec![0; LIMIT as usize]).unwrap();
    append(&path, "resume").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "resume\n");
    fs::remove_file(path.with_extension("previous.log")).unwrap();
    fs::remove_file(path).unwrap();
}
