use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub effect: String,
    pub color: String,
    pub flash_color: String,
    pub brightness: f32,
    pub gamma: f32,
    pub duration: f32,
    pub saturation: f32,
    pub minimum: f32,
    pub sensitivity: f32,
    pub intensity: f32,
    pub decay: f32,
    pub startup: bool,
    pub reduce_motion: Option<bool>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            effect: "Rainbow".into(),
            color: "2080ff".into(),
            flash_color: "ffffff".into(),
            brightness: 0.7,
            gamma: 2.2,
            duration: 5.0,
            saturation: 1.0,
            minimum: 0.05,
            sensitivity: 1.0,
            intensity: 1.0,
            decay: 0.7,
            startup: false,
            reduce_motion: None,
        }
    }
}
impl Settings {
    pub fn path() -> PathBuf {
        dirs_next::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("AcerRGB-SingleZone/settings.json")
    }
    pub fn load() -> Self {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .filter(|settings: &Self| settings.valid())
            .unwrap_or_default()
    }
    pub fn save(&self) -> io::Result<()> {
        if !self.valid() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid settings",
            ));
        }
        let path = Self::path();
        let directory = path.parent().unwrap();
        fs::create_dir_all(directory)?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, path)
    }
    pub fn valid(&self) -> bool {
        matches!(
            self.effect.as_str(),
            "Static" | "Rainbow" | "Breathing" | "Music" | "Typing"
        ) && crate::color::Color::parse(&self.color).is_ok()
            && crate::color::Color::parse(&self.flash_color).is_ok()
            && (0.0..=1.0).contains(&self.brightness)
            && (1.0..=3.0).contains(&self.gamma)
            && (0.2..=120.0).contains(&self.duration)
            && (0.0..=1.0).contains(&self.saturation)
            && (0.0..=1.0).contains(&self.minimum)
            && (0.1..=5.0).contains(&self.sensitivity)
            && (0.0..=1.0).contains(&self.intensity)
            && (0.1..=10.0).contains(&self.decay)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_valid() {
        assert!(Settings::default().valid());
    }
}
