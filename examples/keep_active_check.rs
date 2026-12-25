//! One minute of steady green. Preview by default, never persists settings.
use acer_rgb_single_zone::{
    color::Color,
    effects::Effect,
    engine::{AnimationSettings, Engine, PowerEvent},
    hardware::Hardware,
};
use std::{
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let live = std::env::args().skip(1).eq(["--live"]);
    let mut power = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut power) } == 0 || power.ACLineStatus > 1 {
        return Err("Unknown power source".into());
    }
    let battery = power.ACLineStatus == 0;
    let engine = Engine::start(Hardware::new(live)?);
    engine.power_event(PowerEvent::Source(battery));
    engine.configure(true, true);
    engine.select(
        Effect::Static {
            color: Color::parse("00ff00")?,
        },
        AnimationSettings {
            brightness: 1.,
            gamma: 1.,
            transition_secs: 0.2,
        },
    );
    let start = Instant::now();
    let mut steady = None;
    let mut count = 0;
    loop {
        thread::sleep(Duration::from_millis(100));
        let status = engine.status();
        if let Some(err) = status.error {
            return Err(err.into());
        }
        if status.log_failed {
            return Err("Diagnostic log unavailable".into());
        }
        let h = status.hardware;
        if count != h.writes {
            count = h.writes;
            println!(
                "live={live} battery={battery} elapsed={:.2}s writes={count} rgb={:?} results={:?}",
                start.elapsed().as_secs_f32(),
                h.last_rgb,
                h.last_results
            );
            if h.last_results != live.then_some([0x67, 1, 1]) {
                return Err("Unexpected transaction result".into());
            }
        }
        if let Some(since) = steady {
            if h.last_rgb != Some([0, 255, 0]) {
                return Err("Color changed".into());
            }
            if Instant::now().duration_since(since) >= Duration::from_secs(60) {
                if status.refreshes < if battery { 2 } else { 3 }
                    || h.min_spacing_ms.is_some_and(|ms| ms < 99.)
                {
                    return Err("Unexpected refresh timing".into());
                }
                println!("60s complete, {} refreshes", status.refreshes);
                break;
            }
        } else if h.last_rgb == Some([0, 255, 0]) {
            steady = Some(Instant::now())
        } else if start.elapsed() > Duration::from_secs(3) {
            return Err("Green output timed out".into());
        }
    }
    Ok(())
}
