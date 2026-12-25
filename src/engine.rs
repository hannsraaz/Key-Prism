use std::{
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    audio::{AudioSnapshot, Loopback},
    color::Color,
    effects::{Effect, EffectState},
    hardware::{Hardware, HardwareStats},
    settings::SleepTimers,
};

#[derive(Clone, Debug)]
pub struct AnimationSettings {
    pub brightness: f32,
    pub gamma: f32,
    pub transition_secs: f32,
}
impl Default for AnimationSettings {
    fn default() -> Self {
        Self {
            brightness: 0.7,
            gamma: 2.2,
            transition_secs: 0.35,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct EngineStatus {
    pub asleep: bool,
    pub active_effect: String,
    pub frames: u64,
    pub error: Option<String>,
    pub hardware: HardwareStats,
    pub audio_status: String,
    pub refreshes: u64,
    pub log_failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerEvent {
    Suspend,
    Resume,
    Source(bool),
}

fn refresh_interval(battery: bool) -> Duration {
    Duration::from_secs(if battery { 25 } else { 15 })
}

enum Command {
    Timers(SleepTimers),
    #[cfg(test)]
    Idle(Duration),
    Configure(bool, bool),
    Power(PowerEvent),
    Select(Effect, AnimationSettings),
    Stop,
    Shutdown,
}

// The session's last input timestamp contains no key codes or pointer positions.
fn input_idle() -> Duration {
    use windows_sys::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return Duration::ZERO;
    }
    let ms = unsafe { GetTickCount() }.wrapping_sub(info.dwTime);
    Duration::from_millis(ms as u64)
}

/// One worker is the sole owner of frame timing and DLL transaction submission.
/// UI, hook and audio threads only publish intent; none ever call the DLL.
pub struct Engine {
    command: Sender<Command>,
    pressed: Arc<AtomicBool>,
    status: Arc<RwLock<EngineStatus>>,
    worker: Option<thread::JoinHandle<()>>,
    log_failed: Arc<AtomicBool>,
}

impl Engine {
    pub fn start(hardware: Hardware) -> Self {
        Self::with_interval(hardware, Duration::from_millis(100))
    }
    fn with_interval(hardware: Hardware, interval: Duration) -> Self {
        Self::spawn(
            hardware,
            interval,
            crate::settings::Settings::path().with_file_name("lighting.log"),
            None,
        )
    }
    fn spawn(
        hardware: Hardware,
        interval: Duration,
        log_path: std::path::PathBuf,
        test_period: Option<Duration>,
    ) -> Self {
        let log_failed = Arc::new(AtomicBool::new(false));
        let mut log =
            crate::diagnostics::Log::new(hardware.is_live(), log_path, log_failed.clone());
        let (sender, receiver) = mpsc::channel();
        let pressed = Arc::new(AtomicBool::new(false));
        let status = Arc::new(RwLock::new(EngineStatus::default()));
        let thread_pressed = pressed.clone();
        let thread_status = status.clone();
        let worker = thread::Builder::new()
            .name("Acer RGB scheduler".into())
            .spawn(move || {
                let started = Instant::now();
                let previous = hardware.stats().last_rgb;
                let mut state: Option<EffectState> = None;
                let mut settings = AnimationSettings::default();
                let mut last_output = Color::BLACK;
                let mut transition_origin = Color::BLACK;
                let mut transition_at = started;
                let mut next_frame = Instant::now();
                let mut last_frame = Instant::now();
                let mut audio: Option<Loopback> = None;
                let mut failures = 0;
                let mut keep = false;
                let mut battery = false;
                let mut suspended = false;
                let mut settled = false;
                let mut stopping = false;
                let mut refresh_at = None;
                let mut reason = "idle";
                let mut timers = SleepTimers::default();
                let mut asleep = false;
                let mut check_idle = started;
                // Windows may already have accumulated idle time when lighting starts.
                // Only count inactivity since the current lighting session began.
                let mut awake_since = started;
                #[cfg(test)]
                let mut fake_idle = None;
                loop {
                    let mut deadline = if suspended || state.is_none() {
                        None
                    } else if settled {
                        refresh_at.map(|t: Instant| t.max(next_frame))
                    } else {
                        Some(next_frame)
                    };
                    if !suspended
                        && !stopping
                        && state.is_some()
                        && (asleep || timers.seconds(battery) > 0)
                    {
                        let check = check_idle.max(next_frame);
                        deadline = Some(deadline.map_or(check, |d| d.min(check)));
                    }
                    let wait = deadline
                        .map(|t| t.saturating_duration_since(Instant::now()))
                        .unwrap_or(Duration::from_secs(3600));
                    match receiver.recv_timeout(wait) {
                        Ok(Command::Timers(value)) => {
                            if timers.seconds(battery) != value.seconds(battery) {
                                awake_since = Instant::now();
                            }
                            timers = value;
                            check_idle = Instant::now();
                        }
                        #[cfg(test)]
                        Ok(Command::Idle(d)) => {
                            // Simulate the passage of d seconds since activity.
                            fake_idle = Some((Instant::now(), d));
                            check_idle = Instant::now();
                            awake_since = check_idle - d;
                        }
                        Ok(Command::Configure(enabled, logging)) => {
                            log.enable(logging);
                            log.event(if enabled {
                                "keep active on"
                            } else {
                                "keep active off"
                            });
                            if enabled != keep {
                                keep = enabled;
                                refresh_at =
                                    (keep && !stopping && state.is_some()).then(Instant::now);
                                reason = "enabled";
                            }
                        }
                        Ok(Command::Power(event)) => {
                            check_idle = Instant::now();
                            match event {
                                PowerEvent::Suspend => {
                                    suspended = true;
                                    log.event("suspend");
                                    continue;
                                }
                                PowerEvent::Resume => {
                                    suspended = false;
                                    if !asleep {
                                        awake_since = Instant::now();
                                    }
                                    log.event("resume");
                                    next_frame =
                                        next_frame.max(Instant::now() + Duration::from_millis(750));
                                    reason = "resume";
                                }
                                PowerEvent::Source(on_battery) => {
                                    if battery == on_battery {
                                        continue;
                                    }
                                    battery = on_battery;
                                    awake_since = Instant::now();
                                    log.event(if battery {
                                        "source battery"
                                    } else {
                                        "source AC"
                                    });
                                    reason = "power change";
                                }
                            }
                            if keep && !stopping && state.is_some() {
                                refresh_at = Some(Instant::now() + Duration::from_millis(750));
                            }
                        }
                        Ok(Command::Select(effect, new_settings)) => {
                            asleep = false;
                            check_idle = Instant::now();
                            log.event(&format!(
                                "selected {} on {}",
                                effect_name(&effect),
                                if battery { "battery" } else { "AC" }
                            ));
                            settled = false;
                            stopping = false;
                            refresh_at = keep.then(Instant::now);
                            reason = "apply";
                            if matches!(effect, Effect::Music { .. }) && audio.is_none() {
                                audio = Some(Loopback::start());
                            }
                            if !matches!(effect, Effect::Music { .. }) {
                                audio = None;
                            }
                            let now = started.elapsed().as_secs_f64();
                            transition_origin = last_output;
                            transition_at = Instant::now();
                            awake_since = transition_at;
                            state = Some(EffectState::new(effect.clone(), now));
                            settings = new_settings;
                            let mut status = thread_status.write().expect("status lock poisoned");
                            status.active_effect = effect_name(&effect).into();
                            status.error = None;
                        }
                        Ok(Command::Stop) => {
                            asleep = false;
                            log.event("stop");
                            stopping = true;
                            settled = false;
                            refresh_at = None;
                            audio = None;
                            state = Some(EffectState::new(
                                Effect::Static {
                                    color: Color::BLACK,
                                },
                                started.elapsed().as_secs_f64(),
                            ));
                            transition_origin = last_output;
                            transition_at = Instant::now();
                            thread_status
                                .write()
                                .expect("status lock poisoned")
                                .active_effect = "Stopping".into();
                        }
                        Ok(Command::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    let now = Instant::now();
                    if suspended || now < next_frame {
                        continue;
                    }
                    let seconds = timers.seconds(battery);
                    if !stopping && state.is_some() && (asleep || seconds != 0) && now >= check_idle
                    {
                        #[cfg(test)]
                        let idle = fake_idle
                            .map(|(at, prior)| now.saturating_duration_since(at) + prior)
                            .unwrap_or_else(input_idle);
                        #[cfg(not(test))]
                        let idle = input_idle();
                        let idle = idle.min(now.saturating_duration_since(awake_since));
                        let limit = Duration::from_secs(seconds.into());
                        let sleep = seconds != 0 && idle >= limit;
                        check_idle = now
                            + if sleep {
                                Duration::from_millis(250)
                            } else {
                                limit.saturating_sub(idle)
                            };
                        if asleep != sleep {
                            asleep = sleep;
                            settled = false;
                            refresh_at = None;
                            transition_origin = Color::BLACK;
                            transition_at = now;
                            if sleep {
                                audio = None;
                                log.event(&format!(
                                    "backlight sleep after {:.3}s idle (timer {seconds}s)",
                                    idle.as_secs_f64()
                                ));
                            } else {
                                awake_since = now;
                                if matches!(
                                    state.as_ref().map(|s| &s.effect),
                                    Some(Effect::Music { .. })
                                ) {
                                    audio = Some(Loopback::start());
                                }
                                log.event("backlight awake");
                            }
                        }
                    }
                    if asleep {
                        refresh_at = None;
                    }
                    let due = refresh_at.is_some_and(|t| t <= now);
                    if settled && !due {
                        continue;
                    }
                    let dt = now
                        .saturating_duration_since(last_frame)
                        .as_secs_f32()
                        .min(0.25);
                    last_frame = now;
                    if let Some(effect_state) = state.as_mut() {
                        let audio_frame: Option<AudioSnapshot> =
                            audio.as_ref().and_then(Loopback::snapshot);
                        let target = if asleep {
                            Color::BLACK
                        } else {
                            effect_state.frame(
                                started.elapsed().as_secs_f64(),
                                dt,
                                thread_pressed.swap(false, Ordering::AcqRel),
                                audio_frame.map(|frame| (frame.bands, frame.beat)),
                            )
                        };
                        let transition =
                            (now.saturating_duration_since(transition_at).as_secs_f32()
                                / settings.transition_secs.max(0.01))
                            .clamp(0.0, 1.0);
                        let eased = transition * transition * (3.0 - 2.0 * transition);
                        let [r, g, b] = target
                            .encode(settings.brightness, settings.gamma)
                            .map(|v| v as f32 / 255.0);
                        last_output = transition_origin.mix(Color { r, g, b }, eased);
                        let rgb = last_output.encode(1.0, 1.0);
                        let changed = hardware.stats().last_rgb != Some(rgb);
                        // A changing frame is a normal write, even on a refresh deadline.
                        let force = due && !changed && rgb != [0; 3];
                        match hardware.submit(rgb, force) {
                            Ok(()) => {
                                failures = 0;
                                let stats = hardware.stats();
                                if force
                                    || (changed
                                        && matches!(effect_state.effect, Effect::Static { .. })
                                        && transition >= 1.)
                                {
                                    let result = if !hardware.is_live() {
                                        "simulated"
                                    } else if stats.last_results == Some([0x67, 1, 1]) {
                                        "vendor acknowledged"
                                    } else {
                                        "unexpected vendor response"
                                    };
                                    let event = if force { reason } else { "solid" };
                                    log.event(&format!(
                                        "{event} output #{:02X}{:02X}{:02X} {result}",
                                        rgb[0], rgb[1], rgb[2]
                                    ));
                                }
                                if keep && !stopping && (due || changed) {
                                    refresh_at = (rgb != [0; 3]).then(|| {
                                        Instant::now()
                                            + test_period
                                                .unwrap_or_else(|| refresh_interval(battery))
                                    });
                                    reason = "idle";
                                }
                            }
                            Err(error) => {
                                log.event(&format!("write failed {error}"));
                                failures += 1;
                                if failures >= 3 {
                                    thread_status.write().expect("status lock poisoned").error =
                                        Some(format!(
                                            "Hardware stopped after three failures: {error}"
                                        ));
                                    break;
                                }
                            }
                        }
                        let mut status = thread_status.write().expect("status lock poisoned");
                        status.asleep = asleep;
                        status.frames += 1;
                        if force && failures == 0 {
                            status.refreshes += 1;
                        }
                        status.hardware = hardware.stats();
                        status.audio_status =
                            audio.as_ref().map(Loopback::status).unwrap_or_default();
                        if asleep && failures == 0 {
                            settled = true;
                        } else if failures == 0
                            && transition >= 1.0
                            && matches!(effect_state.effect, Effect::Static { .. })
                        {
                            if status.active_effect == "Stopping" {
                                status.active_effect = "Stopped".into();
                                state = None;
                            } else {
                                settled = true;
                            }
                        }
                    }
                    // A delayed transaction never causes a catch-up burst.
                    next_frame = Instant::now() + interval;
                }
                if failures < 3
                    && let Some(rgb) = previous
                {
                    thread::sleep(next_frame.saturating_duration_since(Instant::now()));
                    if let Err(err) = hardware.apply(rgb) {
                        thread_status.write().unwrap().error = Some(err.to_string());
                    }
                }
            })
            .expect("could not start animation worker");
        Self {
            command: sender,
            pressed,
            status,
            worker: Some(worker),
            log_failed,
        }
    }
    pub fn select(&self, effect: Effect, settings: AnimationSettings) {
        self.pressed.store(false, Ordering::Release);
        let _ = self.command.send(Command::Select(effect, settings));
    }
    pub fn stop(&self) {
        let _ = self.command.send(Command::Stop);
    }
    pub fn set_sleep_timers(&self, timers: SleepTimers) {
        let _ = self.command.send(Command::Timers(timers));
    }
    pub fn configure(&self, keep: bool, logging: bool) {
        let _ = self.command.send(Command::Configure(keep, logging));
    }
    pub fn power_event(&self, event: PowerEvent) {
        let _ = self.command.send(Command::Power(event));
    }
    pub fn typing_signal(&self) -> Arc<AtomicBool> {
        self.pressed.clone()
    }
    pub fn status(&self) -> EngineStatus {
        let mut status = self.status.read().expect("status lock poisoned").clone();
        status.log_failed = self.log_failed.load(Ordering::Relaxed);
        status
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.command.send(Command::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn effect_name(effect: &Effect) -> &'static str {
    match effect {
        Effect::Static { .. } => "Static",
        Effect::Rainbow { .. } => "Rainbow",
        Effect::Breathing { .. } => "Breathing",
        Effect::Music { .. } => "Music",
        Effect::Typing { .. } => "Typing",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wait_for(mut ready: impl FnMut() -> bool) {
        let start = Instant::now();
        while !ready() {
            assert!(
                start.elapsed() < Duration::from_secs(4),
                "worker did not reach expected state"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    #[ignore = "full 15-second battery countdown in preview"]
    fn breathing_gets_full_battery_timer_after_prior_idle() {
        let engine = Engine::start(Hardware::new(false).unwrap());
        engine.power_event(PowerEvent::Source(true));
        engine.configure(true, false);
        engine.set_sleep_timers(SleepTimers {
            battery: 15,
            plugged_in: 0,
        });
        engine
            .command
            .send(Command::Idle(Duration::from_secs(7)))
            .unwrap();
        let start = Instant::now();
        engine.select(
            Effect::Breathing {
                color: Color::parse("e265f9").unwrap(),
                period_secs: 5.,
                minimum: 0.4,
            },
            AnimationSettings {
                brightness: 1.,
                gamma: 3.,
                ..Default::default()
            },
        );
        while !engine.status().asleep {
            let elapsed = start.elapsed();
            assert!(elapsed < Duration::from_secs(17));
            let status = engine.status();
            if elapsed > Duration::from_millis(550) && !status.asleep {
                assert_ne!(status.hardware.last_rgb, Some([0; 3]));
            }
            thread::sleep(Duration::from_millis(10));
        }
        println!(
            "Breathing slept after {:?} with seven seconds of earlier idle",
            start.elapsed()
        );
        assert!(start.elapsed() >= Duration::from_secs(15));
        assert_eq!(engine.status().hardware.last_rgb, Some([0; 3]));
        engine.command.send(Command::Idle(Duration::ZERO)).unwrap();
        wait_for(|| !engine.status().asleep && engine.status().hardware.last_rgb != Some([0; 3]));
    }
    #[test]
    fn backlight_sleep_overrides_refresh_and_wakes_on_input_or_policy_change() {
        let engine = Engine::start(Hardware::new(false).unwrap());
        let idle = |seconds| {
            engine
                .command
                .send(Command::Idle(Duration::from_secs(seconds)))
                .unwrap()
        };
        idle(20);
        engine.configure(true, false);
        engine.set_sleep_timers(SleepTimers {
            plugged_in: 60,
            battery: 15,
        });
        engine.select(
            Effect::Static {
                color: Color::parse("00ff00").unwrap(),
            },
            AnimationSettings {
                brightness: 1.,
                ..Default::default()
            },
        );
        let green = || engine.status().hardware.last_rgb == Some([0, 255, 0]);
        wait_for(green);
        engine.power_event(PowerEvent::Source(true));
        thread::sleep(Duration::from_millis(250));
        assert!(!engine.status().asleep);
        idle(15);
        wait_for(|| engine.status().asleep);
        assert_eq!(engine.status().hardware.last_rgb, Some([0; 3]));
        let writes = engine.status().hardware.writes;
        engine.power_event(PowerEvent::Resume);
        thread::sleep(Duration::from_millis(1100));
        assert_eq!(engine.status().hardware.writes, writes);
        idle(0);
        wait_for(green);
        idle(15);
        wait_for(|| engine.status().asleep);
        engine.set_sleep_timers(SleepTimers::default());
        wait_for(green);
        engine.set_sleep_timers(SleepTimers {
            plugged_in: 0,
            battery: 15,
        });
        idle(15);
        wait_for(|| engine.status().asleep);
        engine.stop();
        wait_for(|| engine.status().active_effect == "Stopped");
        idle(0);
        thread::sleep(Duration::from_millis(350));
        assert_eq!(engine.status().hardware.last_rgb, Some([0; 3]));
        assert!(!engine.status().asleep);
    }
    #[test]
    fn animated_sleep_stops_frames_and_restores_animation() {
        let engine = Engine::start(Hardware::new(false).unwrap());
        engine.command.send(Command::Idle(Duration::ZERO)).unwrap();
        engine.set_sleep_timers(SleepTimers {
            plugged_in: 15,
            battery: 15,
        });
        engine.select(
            Effect::Rainbow {
                period_secs: 4.,
                saturation: 1.,
            },
            AnimationSettings::default(),
        );
        wait_for(|| engine.status().frames >= 4);
        engine
            .command
            .send(Command::Idle(Duration::from_secs(16)))
            .unwrap();
        wait_for(|| engine.status().asleep);
        let n = engine.status().frames;
        thread::sleep(Duration::from_millis(550));
        assert_eq!(engine.status().frames, n);
        engine.command.send(Command::Idle(Duration::ZERO)).unwrap();
        wait_for(|| engine.status().frames >= n + 4);
        assert_ne!(engine.status().hardware.last_rgb, Some([0; 3]));
    }
    #[test]
    #[ignore = "full AC and battery timers, dry output only"]
    fn full_idle_intervals() {
        let engine = Engine::start(Hardware::new(false).unwrap());
        engine.configure(true, false);
        engine.select(
            Effect::Static {
                color: Color::parse("00ff00").unwrap(),
            },
            AnimationSettings {
                brightness: 1.,
                ..Default::default()
            },
        );
        wait_for(|| engine.status().hardware.last_rgb == Some([0, 255, 0]));
        for seconds in [15, 25] {
            if seconds == 25 {
                let before = engine.status().hardware.writes;
                engine.power_event(PowerEvent::Source(true));
                wait_for(|| engine.status().hardware.writes > before);
            }
            let n = engine.status().hardware.writes;
            let start = Instant::now();
            thread::sleep(Duration::from_secs(seconds - 1));
            assert_eq!(engine.status().hardware.writes, n);
            wait_for(|| engine.status().hardware.writes > n);
            let h = engine.status().hardware;
            println!(
                "expected {seconds}s, measured {:?}, writes {}, RGB {:?}",
                start.elapsed(),
                h.writes - n,
                h.last_rgb
            );
            assert_eq!(h.writes, n + 1);
            assert_eq!(h.last_rgb, Some([0, 255, 0]));
            assert!(h.last_results.is_none());
        }
    }
    #[test]
    fn idle_refresh_suspend_resume_power_and_stop() {
        let path = std::env::temp_dir().join(format!("keyprism-dry-{}.log", std::process::id()));
        let engine = Engine::spawn(
            Hardware::new(false).unwrap(),
            Duration::from_millis(100),
            path.clone(),
            Some(Duration::from_millis(350)),
        );
        let green = Effect::Static {
            color: Color::parse("00ff00").unwrap(),
        };
        engine.configure(true, true);
        engine.select(
            green,
            AnimationSettings {
                brightness: 1.,
                ..Default::default()
            },
        );
        wait_for(|| engine.status().hardware.last_rgb == Some([0, 255, 0]));
        let writes = engine.status().hardware.writes;
        wait_for(|| engine.status().hardware.writes > writes);
        assert_eq!(engine.status().hardware.last_packet, Some([255, 0, 0, 240]));
        engine.power_event(PowerEvent::Suspend);
        let n = engine.status().hardware.writes;
        thread::sleep(Duration::from_millis(520));
        assert_eq!(engine.status().hardware.writes, n);
        engine.power_event(PowerEvent::Resume);
        engine.power_event(PowerEvent::Resume);
        wait_for(|| engine.status().hardware.writes > n);
        assert_eq!(engine.status().hardware.writes, n + 1);
        engine.power_event(PowerEvent::Source(true));
        wait_for(|| engine.status().hardware.writes > n + 1);
        assert_eq!(engine.status().hardware.last_rgb, Some([0, 255, 0]));
        engine.configure(false, true);
        let n = engine.status().hardware.writes;
        engine.power_event(PowerEvent::Resume);
        thread::sleep(Duration::from_millis(950));
        assert_eq!(engine.status().hardware.writes, n);
        engine.configure(true, true);
        wait_for(|| engine.status().hardware.writes > n);
        engine.stop();
        wait_for(|| engine.status().active_effect == "Stopped");
        let h = engine.status().hardware;
        assert_eq!(h.last_rgb, Some([0; 3]));
        assert!(h.last_results.is_none());
        assert!(h.min_spacing_ms.unwrap() >= 99.);
        engine.power_event(PowerEvent::Resume);
        thread::sleep(Duration::from_millis(960));
        assert_eq!(engine.status().hardware.writes, h.writes);
        drop(engine);
        let log = std::fs::read_to_string(&path).unwrap();
        for event in [
            "idle output #00FF00 simulated",
            "suspend",
            "resume output #00FF00 simulated",
            "source battery",
            "power change output",
            "stop",
            "diagnostics ended",
        ] {
            assert!(log.contains(event), "{log}");
        }
        assert!(log.lines().all(|line| line.contains("[preview]")));
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn no_refresh_of_black_or_unrequested_log() {
        let path = std::env::temp_dir().join(format!("keyprism-off-{}.log", std::process::id()));
        let engine = Engine::spawn(
            Hardware::new(false).unwrap(),
            Duration::from_millis(100),
            path.clone(),
            Some(Duration::from_millis(200)),
        );
        engine.configure(true, false);
        engine.select(
            Effect::Static {
                color: Color::BLACK,
            },
            AnimationSettings::default(),
        );
        wait_for(|| engine.status().hardware.last_rgb == Some([0; 3]));
        thread::sleep(Duration::from_millis(800));
        assert_eq!(engine.status().hardware.writes, 1);
        assert_eq!(engine.status().refreshes, 0);
        assert!(!path.exists());
    }
    #[test]
    #[ignore = "timed software benchmark, dry output only"]
    fn benchmark_preview() {
        for fps in [10, 15, 20, 30] {
            let engine = Engine::with_interval(
                Hardware::new(false).unwrap(),
                Duration::from_secs_f64(1. / fps as f64),
            );
            let start = Instant::now();
            engine.select(
                Effect::Rainbow {
                    period_secs: 4.,
                    saturation: 1.,
                },
                AnimationSettings::default(),
            );
            thread::sleep(Duration::from_secs(2));
            let status = engine.status();
            let seconds = start.elapsed().as_secs_f64();
            println!(
                "target {fps}, measured {:.2} frames/s, {} writes",
                status.frames as f64 / seconds,
                status.hardware.writes
            );
            assert!(
                status.error.is_none()
                    && status.frames > 0
                    && status.frames as f64 <= seconds * fps as f64 + 1.
            );
        }
    }
    #[test]
    fn dry_run_stays_at_or_below_ten_fps() {
        let engine = Engine::start(Hardware::new(false).unwrap());
        engine.select(
            Effect::Rainbow {
                period_secs: 2.0,
                saturation: 1.0,
            },
            AnimationSettings::default(),
        );
        thread::sleep(Duration::from_millis(360));
        assert!((2..=5).contains(&engine.status().frames));
    }
}
