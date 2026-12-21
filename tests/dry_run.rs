use acer_rgb_single_zone::{
    audio::Analyzer,
    color::Color,
    effects::{Effect, EffectState},
    engine::{AnimationSettings, Engine},
    hardware::Hardware,
    settings::Settings,
};
use std::{
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

fn wait_for(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(10));
    }
}
#[test]
fn static_sleeps_then_typing_retriggers_and_stop_is_black() {
    let engine = Engine::start(Hardware::new(false).unwrap());
    let settings = AnimationSettings {
        brightness: 1.,
        gamma: 1.,
        transition_secs: 0.15,
    };
    let idle = Color::parse("001122").unwrap();
    engine.select(Effect::Static { color: idle }, settings.clone());
    wait_for(|| engine.status().hardware.last_rgb == Some([0, 17, 34]));
    let frames = engine.status().frames;
    thread::sleep(Duration::from_millis(250));
    assert_eq!(frames, engine.status().frames);
    engine.select(
        Effect::Typing {
            idle,
            flash: Color::parse("ffffff").unwrap(),
            intensity: 1.,
            decay_secs: 0.4,
        },
        settings,
    );
    wait_for(|| engine.status().frames >= frames + 3);
    let signal = engine.typing_signal();
    for _ in 0..5000 {
        signal.store(true, Ordering::Release);
    }
    wait_for(|| engine.status().hardware.last_rgb == Some([255; 3]));
    wait_for(|| engine.status().hardware.last_rgb == Some([0, 17, 34]));
    engine.stop();
    wait_for(|| engine.status().active_effect == "Stopped");
    assert_eq!(engine.status().hardware.last_rgb, Some([0; 3]));
}
#[test]
fn repeated_bass_hits_recover_and_silence_fades() {
    let mut analyzer = Analyzer::new(48000);
    let tone: Vec<_> = (0..2048)
        .map(|i| (std::f32::consts::TAU * 100. * i as f32 / 48000.).sin() * 0.2)
        .collect();
    assert!(analyzer.analyze(&tone, 0.).beat);
    analyzer.analyze(&[0.; 2048], 0.03);
    assert!(!analyzer.analyze(&tone, 0.06).beat);
    analyzer.analyze(&[0.; 2048], 0.25);
    let hit = analyzer.analyze(&tone, 0.5);
    assert!(hit.beat);
    let mut music = EffectState::new(Effect::Music { sensitivity: 1. }, 0.);
    let peak = music.frame(0.5, 0.1, false, Some((hit.bands, hit.beat)));
    assert!(peak.r > 0.8 && peak.g < 0.3);
    for i in 1..50 {
        music.frame(0.5 + i as f64 / 10., 0.1, false, None);
    }
    assert_eq!(music.music.encode(1., 1.), [0; 3]);
}
#[test]
fn invalid_settings_are_rejected() {
    assert!(
        !Settings {
            gamma: f32::NAN,
            ..Default::default()
        }
        .valid()
    );
    assert!(
        !Settings {
            color: "xyz".into(),
            ..Default::default()
        }
        .valid()
    );
    let json = serde_json::to_string(&Settings::default()).unwrap();
    assert!(serde_json::from_str::<Settings>(&json).unwrap().valid());
}
