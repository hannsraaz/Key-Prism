//! Bounded checks for the three reactive/single-colour modes. Dry by default.
use acer_rgb_single_zone::{
    color::Color,
    effects::Effect,
    engine::{AnimationSettings, Engine},
    hardware::Hardware,
    input::TypingHook,
};
use std::{
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW};

#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u8, module: *mut std::ffi::c_void, flags: u32) -> i32;
}

fn tones() -> bool {
    // 48 kHz mono PCM, soft edges and a short rest between notes.
    let mut wav=b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\0\0\0\0".to_vec();
    for hz in [110., 660., 3300., 110., 660., 3300.] {
        for i in 0..43200 {
            let t = i as f32 / 48000.;
            let gain = (t.min(0.62 - t) * 25.).clamp(0., 1.);
            let sample = (1500. * gain * (std::f32::consts::TAU * hz * t).sin()) as i16;
            wav.extend(sample.to_le_bytes());
        }
    }
    let n = wav.len() as u32;
    wav[4..8].copy_from_slice(&(n - 8).to_le_bytes());
    wav[40..44].copy_from_slice(&(n - 44).to_le_bytes());
    // SND_MEMORY | SND_NODEFAULT, synchronous so the buffer stays alive.
    unsafe { PlaySoundW(wav.as_ptr(), std::ptr::null_mut(), 6) != 0 }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let live = args.len() == 2 && args[1] == "--live";
    if args.len() != 1 && !live {
        return Err("Expected breathing, music or typing and optional --live".into());
    }
    let name = args[0].as_str();
    let (effect, seconds) = match name {
        "breathing" => (
            Effect::Breathing {
                color: Color::parse("00bfff")?,
                period_secs: 3.,
                minimum: 0.2,
            },
            6.,
        ),
        "music" => (Effect::Music { sensitivity: 1.25 }, 8.),
        "typing" => (
            Effect::Typing {
                idle: Color::parse("000080")?,
                flash: Color::parse("ffffff")?,
                intensity: 1.,
                decay_secs: 0.9,
            },
            if live { 30. } else { 5. },
        ),
        _ => return Err("Unknown effect".into()),
    };
    let engine = Engine::start(Hardware::new(live)?);
    let signal = engine.typing_signal();
    let mut hook = if name == "typing" {
        Some(TypingHook::start(signal.clone())?)
    } else {
        None
    };
    let settings = AnimationSettings {
        brightness: 0.55,
        ..Default::default()
    };
    engine.select(effect, settings.clone());
    let start = Instant::now();
    let mut player = None;
    let mut peaks = [0u8; 3];
    let mut dominant = [false; 3];
    let mut flashes = [1., 2.5].into_iter().peekable();
    let mut tail = None;
    let mut finishing = false;
    let mut actual = false;
    loop {
        thread::sleep(Duration::from_millis(15));
        let t = start.elapsed().as_secs_f32();
        let status = engine.status();
        if let Some(err) = status.error {
            return Err(err.into());
        }
        let stats = status.hardware;
        if stats.failed_writes != 0 || stats.min_spacing_ms.is_some_and(|gap| gap < 99.99) {
            return Err("Transaction failure or spacing violation".into());
        }
        if live && stats.last_results.is_some_and(|r| r != [0x67, 1, 1]) {
            return Err(format!("Unexpected DLL response {:?}", stats.last_results).into());
        }
        if !finishing {
            if name == "music" && t >= 0.8 && player.is_none() {
                player = Some(thread::spawn(tones));
            }
            if hook.is_some() {
                let mut msg = MSG::default();
                unsafe {
                    PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE);
                }
                if !live && flashes.peek().is_some_and(|&when| t >= when) {
                    flashes.next();
                    signal.store(true, Ordering::Release);
                }
            }
            if let Some(rgb) = stats.last_rgb {
                for i in 0..3 {
                    peaks[i] = peaks[i].max(rgb[i]);
                    if rgb[i] > 8 && rgb[i] > rgb[(i + 1) % 3] + 4 && rgb[i] > rgb[(i + 2) % 3] + 4
                    {
                        dominant[i] = true;
                    }
                }
                if name == "typing" && live && rgb == [68; 3] {
                    actual = true;
                }
            }
            if t >= seconds {
                drop(hook.take());
                tail = stats.last_rgb;
                println!(
                    "{name} live={live} frames={} writes={} peaks={peaks:?} dominant={dominant:?} end={tail:?} {} hook_flash={actual}",
                    status.frames, stats.writes, status.audio_status
                );
                engine.select(
                    Effect::Static {
                        color: Color::parse("ff0000")?,
                    },
                    settings.clone(),
                );
                finishing = true;
            }
        } else if t >= seconds + 1. {
            println!(
                "total writes={} skipped={} errors={} min_gap_ms={:?} max_ms={:.2} final={:?} DLL={:?}",
                stats.writes,
                stats.duplicate_writes_skipped,
                stats.failed_writes,
                stats.min_spacing_ms,
                stats.max_latency_ms,
                stats.last_rgb,
                stats.last_results
            );
            if stats.last_rgb != Some([68, 0, 0]) || live != stats.last_results.is_some() {
                return Err("Final colour check failed".into());
            }
            let passed = match name {
                "breathing" => peaks[2] >= 60 && tail.is_some_and(|rgb| rgb[2] < 10),
                "typing" => peaks == [68; 3],
                _ => player.unwrap().join().unwrap_or(false) && dominant == [true; 3],
            };
            return if passed {
                Ok(())
            } else {
                Err("Effect response incomplete".into())
            };
        }
    }
}
