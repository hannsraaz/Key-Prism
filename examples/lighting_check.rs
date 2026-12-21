//! One bounded test using the production scheduler. Default is dry-run.
use acer_rgb_single_zone::{
    color::Color,
    effects::Effect,
    engine::{AnimationSettings, Engine},
    hardware::Hardware,
};
use std::{
    thread,
    time::{Duration, Instant},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let live = std::env::args().skip(1).eq(["--live"]);
    let engine = Engine::start(Hardware::new(live)?);
    let settings = AnimationSettings {
        brightness: 0.55,
        ..Default::default()
    };
    let start = Instant::now();
    engine.select(
        Effect::Rainbow {
            period_secs: 5.0,
            saturation: 1.0,
        },
        settings.clone(),
    );
    let mut finishing = false;
    let mut results = None;
    loop {
        thread::sleep(Duration::from_millis(25));
        let status = engine.status();
        if let Some(error) = status.error {
            return Err(error.into());
        }
        let stats = status.hardware;
        if stats.failed_writes != 0 {
            return Err("Vendor rejected a colour update".into());
        }
        if stats.min_spacing_ms.is_some_and(|ms| ms < 99.99) {
            return Err("Rate cap exceeded".into());
        }
        if stats.last_results != results {
            results = stats.last_results;
            println!("DLL returns (colour, settings, mode): {results:x?}");
        }
        if !finishing && start.elapsed() >= Duration::from_secs(5) {
            engine.select(
                Effect::Static {
                    color: Color::parse("ff0000")?,
                },
                settings.clone(),
            );
            finishing = true;
        }
        if start.elapsed() >= Duration::from_secs(6) {
            println!("live={live} frames={} stats={stats:?}", status.frames);
            if stats.writes < 10 || stats.last_rgb != Some([68, 0, 0]) || live != results.is_some()
            {
                return Err("Incomplete test".into());
            }
            return Ok(());
        }
    }
}
