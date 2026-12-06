
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;

/// Langue de l'interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Resource)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    French,
    English,
}

/// Préférences générales de l'application.
#[derive(Serialize, Deserialize)]
struct Preferences {
    language: Language,
}

/// Détermine le dossier de configuration selon le système.
fn config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("LaboPhoto"))
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(path) = std::env::var_os("XDG_CONFIG_HOME") {
            Some(PathBuf::from(path).join("labo-photo"))
        } else {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|p| p.join(".config").join("labo-photo"))
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

/// Lit la langue enregistrée.
/// En l'absence de fichier, le français est utilisé.
pub fn load() -> Language {
    let Some(dir) = config_dir() else {
        return Language::default();
    };

    let path = dir.join("preferences.json");

    let Ok(content) = fs::read_to_string(path) else {
        return Language::default();
    };

    serde_json::from_str::<Preferences>(&content)
        .map(|p| p.language)
        .unwrap_or_default()
}

/// Enregistre la langue choisie.
pub fn save(language: Language) -> io::Result<()> {
    let dir = config_dir().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Dossier de configuration introuvable",
        )
    })?;

    fs::create_dir_all(&dir)?;

    let preferences = Preferences { language };

    let content = serde_json::to_string_pretty(&preferences)
        .map_err(io::Error::other)?;

    fs::write(dir.join("preferences.json"), content)
}

