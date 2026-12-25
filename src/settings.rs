use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SleepTimers {
    pub plugged_in: u32,
    pub battery: u32,
}

impl SleepTimers {
    pub const OPTIONS: [u32; 10] = [0, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];
    pub fn seconds(self, battery: bool) -> u32 {
        if battery {
            self.battery
        } else {
            self.plugged_in
        }
    }
}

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
    pub keep_active: bool,
    pub sleep: SleepTimers,
    pub diagnostics: bool,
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
            keep_active: false,
            sleep: SleepTimers::default(),
            diagnostics: false,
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
        ) && SleepTimers::OPTIONS.contains(&self.sleep.plugged_in)
            && SleepTimers::OPTIONS.contains(&self.sleep.battery)
            && crate::color::Color::parse(&self.color).is_ok()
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
    #[test]
    fn old_profiles_opt_out_until_saved() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"effect":"Breathing","color":"e265f9"}"#).unwrap();
        assert!(!settings.keep_active && !settings.diagnostics);
        assert_eq!(settings.sleep, SleepTimers::default());
        settings.sleep = SleepTimers {
            plugged_in: 300,
            battery: 30,
        };
        assert!(settings.valid());
        settings.keep_active = true;
        settings.diagnostics = true;
        assert_eq!(
            settings,
            serde_json::from_slice::<Settings>(&serde_json::to_vec(&settings).unwrap()).unwrap()
        );
    }
}
