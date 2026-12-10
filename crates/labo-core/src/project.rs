use crate::print::{Print, PrintState};
use crate::settings::{ClosePolicy, Settings};
use crate::time::UnixMillis;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    BlackAndWhite,
    Color,
}

/// Lumière ambiante globale (affecte toutes les épreuves non fixées).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Light {
    White,
    Red,
    Off,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub mode: Mode,
    pub negative_path: Option<PathBuf>,
    pub light: Light,
    pub prints: Vec<Print>,
    /// Ordre de rangement des épreuves dans l'album.
    /// Les derniers identifiants ajoutés sont consultés en premier.
    #[serde(default)]
    pub album_order: Vec<u64>,
    pub closed_at: Option<UnixMillis>,
}
impl Project {
    pub fn new(name: impl Into<String>, mode: Mode) -> Self {
        Self {
            name: name.into(),
            mode,
            negative_path: None,
            light: Light::Red,
            prints: Vec::new(),
            album_order: Vec::new(),
            closed_at: None,
        }
    }

    /// À appeler à la fermeture de l'application.
    pub fn on_close(&mut self, now: UnixMillis, settings: &Settings) {
        self.closed_at = Some(now);
        if settings.close_policy == ClosePolicy::Tolerant {
            for p in &mut self.prints {
                let secs = p.bath_secs(now);
                if let PrintState::InBath { frozen_secs, .. } = &mut p.state {
                    *frozen_secs = Some(secs);
                }
            }
        }
        // Strict : rien à faire, l'horloge murale continue de courir.
    }

    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)
    }

    pub fn load(path: &std::path::Path) -> std::io::Result<Self> {
        let json = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&json)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::Bath;

    #[test]
    fn tolerant_freezes_strict_does_not() {
        let t0 = UnixMillis(0);
        for (policy, expected) in [(ClosePolicy::Tolerant, 60.0), (ClosePolicy::Strict, 3660.0)] {
            let mut proj = Project::new("t", Mode::BlackAndWhite);
            let mut p = Print::new(1);
            p.enter_bath(Bath::Developer, t0);
            proj.prints.push(p);
            let s = Settings { close_policy: policy, ..Settings::default() };
            proj.on_close(t0.plus_secs(60), &s);
            // une heure plus tard, à la réouverture
            assert_eq!(proj.prints[0].bath_secs(t0.plus_secs(3660)), expected);
        }
    }
}
