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
    pub active_effect: String,
    pub frames: u64,
    pub error: Option<String>,
    pub hardware: HardwareStats,
    pub audio_status: String,
}

enum Command {
    Select(Effect, AnimationSettings),
    Stop,
    Shutdown,
}

/// One worker is the sole owner of frame timing and DLL transaction submission.
/// UI, hook and audio threads only publish intent; none ever call the DLL.
pub struct Engine {
    command: Sender<Command>,
    pressed: Arc<AtomicBool>,
    status: Arc<RwLock<EngineStatus>>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Engine {
    pub fn start(hardware: Hardware) -> Self {
        Self::with_interval(hardware, Duration::from_millis(100))
    }
    fn with_interval(hardware: Hardware, interval: Duration) -> Self {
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
                loop {
                    let wait = if state.is_none() {
                        Duration::from_secs(3600)
                    } else {
                        next_frame.saturating_duration_since(Instant::now())
                    };
                    match receiver.recv_timeout(wait) {
                        Ok(Command::Select(effect, new_settings)) => {
                            if matches!(effect, Effect::Music { .. }) && audio.is_none() {
                                audio = Some(Loopback::start());
                            }
                            if !matches!(effect, Effect::Music { .. }) {
                                audio = None;
                            }
                            let now = started.elapsed().as_secs_f64();
                            transition_origin = last_output;
                            transition_at = Instant::now();
                            state = Some(EffectState::new(effect.clone(), now));
                            settings = new_settings;
                            let mut status = thread_status.write().expect("status lock poisoned");
                            status.active_effect = effect_name(&effect).into();
                            status.error = None;
                        }
                        Ok(Command::Stop) => {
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
                    if now < next_frame {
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
                        let target = effect_state.frame(
                            started.elapsed().as_secs_f64(),
                            dt,
                            thread_pressed.swap(false, Ordering::AcqRel),
                            audio_frame.map(|frame| (frame.bands, frame.beat)),
                        );
                        let transition =
                            (now.saturating_duration_since(transition_at).as_secs_f32()
                                / settings.transition_secs.max(0.01))
                            .clamp(0.0, 1.0);
                        let eased = transition * transition * (3.0 - 2.0 * transition);
                        let [r, g, b] = target
                            .encode(settings.brightness, settings.gamma)
                            .map(|v| v as f32 / 255.0);
                        last_output = transition_origin.mix(Color { r, g, b }, eased);
                        match hardware.apply(last_output.encode(1.0, 1.0)) {
                            Ok(()) => failures = 0,
                            Err(error) => {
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
                        status.frames += 1;
                        status.hardware = hardware.stats();
                        status.audio_status =
                            audio.as_ref().map(Loopback::status).unwrap_or_default();
                        if failures == 0
                            && transition >= 1.0
                            && matches!(effect_state.effect, Effect::Static { .. })
                        {
                            if status.active_effect == "Stopping" {
                                status.active_effect = "Stopped".into();
                            }
                            state = None;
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
        }
    }
    pub fn select(&self, effect: Effect, settings: AnimationSettings) {
        self.pressed.store(false, Ordering::Release);
        let _ = self.command.send(Command::Select(effect, settings));
    }
    pub fn stop(&self) {
        let _ = self.command.send(Command::Stop);
    }
    pub fn typing_signal(&self) -> Arc<AtomicBool> {
        self.pressed.clone()
    }
    pub fn status(&self) -> EngineStatus {
        self.status.read().expect("status lock poisoned").clone()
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
