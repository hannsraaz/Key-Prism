use std::f32::consts::TAU;

use crate::color::Color;

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Static {
        color: Color,
    },
    Rainbow {
        period_secs: f32,
        saturation: f32,
    },
    Breathing {
        color: Color,
        period_secs: f32,
        minimum: f32,
    },
    Music {
        sensitivity: f32,
    },
    Typing {
        idle: Color,
        flash: Color,
        intensity: f32,
        decay_secs: f32,
    },
}

#[derive(Clone, Debug)]
pub struct EffectState {
    pub effect: Effect,
    pub changed_at: f64,
    pub last_press: f64,
    pub music: Color,
    pub beat: f32,
}

impl EffectState {
    pub fn new(effect: Effect, now: f64) -> Self {
        Self {
            effect,
            changed_at: now,
            last_press: f64::NEG_INFINITY,
            music: Color::BLACK,
            beat: 0.0,
        }
    }

    pub fn frame(
        &mut self,
        now: f64,
        dt: f32,
        pressed: bool,
        bands: Option<([f32; 3], bool)>,
    ) -> Color {
        let elapsed = (now - self.changed_at).max(0.0) as f32;
        match self.effect {
            Effect::Static { color } => color,
            Effect::Rainbow {
                period_secs,
                saturation,
            } => hsv(elapsed / period_secs.max(0.2), saturation, 1.0),
            Effect::Breathing {
                color,
                period_secs,
                minimum,
            } => {
                let wave = (1.0 - (TAU * elapsed / period_secs.max(0.2)).cos()) / 2.0;
                let level = minimum.clamp(0.0, 1.0) + (1.0 - minimum.clamp(0.0, 1.0)) * wave;
                Color {
                    r: color.r * level,
                    g: color.g * level,
                    b: color.b * level,
                }
            }
            Effect::Typing {
                idle,
                flash,
                intensity,
                decay_secs,
            } => {
                if pressed {
                    self.last_press = now;
                }
                let progress =
                    ((now - self.last_press) as f32 / decay_secs.max(0.1)).clamp(0.0, 1.0);
                // Smooth cubic release, exact idle at the end; no event history is held.
                let envelope = (1.0 - progress).powi(2) * (1.0 + 2.0 * progress);
                idle.mix(flash, intensity.clamp(0.0, 1.0) * envelope)
            }
            Effect::Music { sensitivity } => {
                let target = bands
                    .map(|(band, beat)| {
                        if beat {
                            self.beat = 0.25;
                        }
                        Color {
                            r: (band[0] * sensitivity).clamp(0.0, 1.0),
                            g: (band[1] * sensitivity).clamp(0.0, 1.0),
                            b: (band[2] * sensitivity).clamp(0.0, 1.0),
                        }
                    })
                    .unwrap_or(Color::BLACK);
                self.beat *= (-dt / 0.15).exp();
                let accented = Color {
                    r: (target.r + self.beat).min(1.0),
                    g: (target.g + self.beat).min(1.0),
                    b: (target.b + self.beat).min(1.0),
                };
                let tau = if luminance(accented) > luminance(self.music) {
                    0.035
                } else {
                    0.35
                };
                let factor = 1.0 - (-dt / tau).exp();
                self.music = self.music.mix(accented, factor);
                self.music
            }
        }
    }
}

fn luminance(color: Color) -> f32 {
    color.r * 0.2126 + color.g * 0.7152 + color.b * 0.0722
}

pub fn hsv(hue: f32, saturation: f32, value: f32) -> Color {
    let h = hue.rem_euclid(1.0) * 6.0;
    let c = value * saturation.clamp(0.0, 1.0);
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = value - c;
    Color {
        r: r + m,
        g: g + m,
        b: b + m,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rainbow_is_continuous_at_wrap() {
        let left = hsv(1.0 - 0.000001, 1.0, 1.0);
        let right = hsv(0.000001, 1.0, 1.0);
        assert!((left.g - right.g).abs() < 0.00002);
    }
    #[test]
    fn typing_has_no_stored_input_and_returns_to_idle() {
        let mut state = EffectState::new(
            Effect::Typing {
                idle: Color::BLACK,
                flash: Color {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                },
                intensity: 1.0,
                decay_secs: 1.0,
            },
            0.0,
        );
        assert_eq!(
            state.frame(0.0, 0.1, true, None),
            Color {
                r: 1.0,
                g: 0.0,
                b: 0.0
            }
        );
        assert_eq!(state.frame(2.0, 0.1, false, None), Color::BLACK);
    }
}
