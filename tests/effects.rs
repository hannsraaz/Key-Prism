use acer_rgb_single_zone::{
    color::Color,
    effects::{Effect, EffectState},
};

#[test]
fn breathing_repeats_without_a_jump() {
    let effect = Effect::Breathing {
        color: Color {
            r: 1.0,
            g: 0.5,
            b: 0.0,
        },
        period_secs: 4.0,
        minimum: 0.1,
    };
    let mut state = EffectState::new(effect, 0.0);
    assert_eq!(
        state.frame(0.0, 0.1, false, None),
        state.frame(4.0, 0.1, false, None)
    );
}

#[test]
fn gamma_output_is_perceptual() {
    assert_eq!(
        Color {
            r: 0.5,
            g: 0.5,
            b: 0.5
        }
        .encode(1.0, 2.2),
        [55; 3]
    );
}
