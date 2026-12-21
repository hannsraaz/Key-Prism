use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Color {
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
    };

    pub fn parse(value: &str) -> Result<Self, String> {
        let hex = value.strip_prefix('#').unwrap_or(value);
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("colour must be six hexadecimal digits".into());
        }
        let channel = |start| {
            u8::from_str_radix(&hex[start..start + 2], 16)
                .map(|v| v as f32 / 255.0)
                .map_err(|_| "invalid colour".to_owned())
        };
        Ok(Self {
            r: channel(0)?,
            g: channel(2)?,
            b: channel(4)?,
        })
    }

    pub fn hex(self) -> String {
        let [r, g, b] = self.encode(1.0, 1.0);
        format!("{r:02x}{g:02x}{b:02x}")
    }

    pub fn mix(self, rhs: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        Self {
            r: self.r + (rhs.r - self.r) * amount,
            g: self.g + (rhs.g - self.g) * amount,
            b: self.b + (rhs.b - self.b) * amount,
        }
    }

    /// Applies the software brightness and display gamma once at the physical edge.
    pub fn encode(self, brightness: f32, gamma: f32) -> [u8; 3] {
        let convert = |channel: f32| {
            (channel.clamp(0.0, 1.0) * brightness.clamp(0.0, 1.0))
                .powf(gamma.clamp(1.0, 3.0))
                .mul_add(255.0, 0.0)
                .round() as u8
        };
        [convert(self.r), convert(self.g), convert(self.b)]
    }
}
