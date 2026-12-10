//! Sauvegarde du projet sur disque (sans dépendance à Bevy).
//!
//! Dossier du projet :
//!   projet.json                     état du labo (épreuves, horodatages, positions...)
//!   latent_<id>.bin                 image latente (f32 little-endian)
//!   latent_<id>_dose<k>.bin         carte de dose de la k-ième exposition

use labo_core::{Project, Settings, UnixMillis};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::Path;

pub const SAVE_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub struct SheetSave {
    pub id: u64,
    pub x: f32,
    pub y: f32,
}

#[derive(Serialize, Deserialize)]
pub struct CartonSave {
    pub shape: u8, // 0 = rond, 1 = rectangulaire, 2 = importé
    pub x: f32,
    pub y: f32,
    /// Part de lumière qui traverse (0 = carton opaque, 1 = transparent).
    #[serde(default)]
    pub transmit: f32,
    /// 0 = uni, 1 = grain, 2 = trame.
    #[serde(default)]
    pub texture: u8,
    /// 0 = fixe, 1 = va-et-vient, 2 = orbite.
    #[serde(default)]
    pub motion: u8,
    /// Carton importé (forme 2) : chemin de l'image d'origine.
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct LatentMeta {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub dose_frames: Vec<usize>,
    /// Filtration C/M/J utilisée pour chaque dose (None en noir et blanc).
    #[serde(default)]
    pub dose_filt: Vec<Option<[f32; 3]>>,
    /// Grandissement utilisé pour chaque dose (la grille latente est celle du papier).
    #[serde(default)]
    pub dose_scale: Vec<f32>,
    /// false = ancienne sauvegarde (grille alignée sur le négatif), convertie à la reprise.
    #[serde(default)]
    pub paper_space: bool,
    /// true = géométrie à formats de papier variables (unités : 7 par cm, image de 18 cm à ×1).
    #[serde(default)]
    pub geom_v2: bool,
}

#[derive(Serialize, Deserialize)]
pub struct SaveFile {
    pub version: u32,
    /// Dernière sauvegarde : sert d'heure de « fermeture » (au plus ~5 s d'écart).
    pub saved_at: UnixMillis,
    pub project: Project,
    pub settings: Settings,
    pub paths: Vec<Option<String>>,
    pub selected: Option<usize>,
    pub scale: f32,
    pub secs: f32,
    /// Filtration courante de l'agrandisseur [C, M, J] (mode couleur).
    #[serde(default)]
    pub filt: [f32; 3],
    pub sheets: Vec<SheetSave>,
    pub easel: Option<u64>,
    pub cartons: Vec<CartonSave>,
    pub latents: Vec<LatentMeta>,
}

pub struct LatentDisk {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub data: Vec<f32>,
    /// Image couleur mémorisée (vide en noir et blanc ou ancienne sauvegarde).
    pub rgb: Vec<[f32; 3]>,
    pub doses: Vec<(usize, Vec<f32>)>,
    pub dose_filt: Vec<Option<[f32; 3]>>,
    pub dose_scale: Vec<f32>,
    pub paper_space: bool,
    pub geom_v2: bool,
}

fn write_f32s(path: &Path, data: &[f32]) -> io::Result<()> {
    let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_le_bytes()).collect();
    fs::write(path, bytes)
}

fn read_f32s(path: &Path) -> io::Result<Vec<f32>> {
    let bytes = fs::read(path)?;
    Ok(bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}

pub fn write_latents(dir: &Path, latents: &[LatentDisk]) -> io::Result<()> {
    fs::create_dir_all(dir)?;

    for l in latents {
        write_f32s(&dir.join(format!("latent_{}.bin", l.id)), &l.data)?;

        let rgb_path = dir.join(format!("latent_{}_rgb.bin", l.id));

        if !l.rgb.is_empty() {
            let rgb: Vec<f32> = l.rgb.iter().flat_map(|pixel| pixel.iter().copied()).collect();
            write_f32s(&rgb_path, &rgb)?;
        } else if rgb_path.exists() {
            fs::remove_file(rgb_path)?;
        }

        for (k, (_, d)) in l.doses.iter().enumerate() {
            write_f32s(&dir.join(format!("latent_{}_dose{}.bin", l.id, k)), d)?;
        }
    }

    Ok(())
}
/// Supprime physiquement les fichiers d'une épreuve jetée
/// (latent, image couleur et cartes de dose).
pub fn remove_latent(dir: &Path, id: u64) {
    let exact = format!("latent_{id}.bin");
    let rgb = format!("latent_{id}_rgb.bin");
    let prefix = format!("latent_{id}_dose");

    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();

            if name == exact
                || name == rgb
                || (name.starts_with(&prefix) && name.ends_with(".bin"))
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// Met l'ancienne sauvegarde de côté (<dossier>.bak) avant d'en commencer une nouvelle.
pub fn backup(dir: &Path) {
    if !dir.join("projet.json").exists() {
        return;
    }
    let mut bak = dir.as_os_str().to_owned();
    bak.push(".bak");
    let bak = std::path::PathBuf::from(bak);
    let _ = fs::remove_dir_all(&bak);
    let _ = fs::rename(dir, &bak);
}

/// À appeler APRÈS write_latents : le JSON ne référence jamais un fichier manquant.
pub fn write_project(dir: &Path, save: &SaveFile) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let json = serde_json::to_string_pretty(save).map_err(io::Error::other)?;
    let tmp = dir.join("projet.json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, dir.join("projet.json")) // remplacement atomique
}

pub fn read(dir: &Path) -> io::Result<(SaveFile, Vec<LatentDisk>)> {
    let json = fs::read_to_string(dir.join("projet.json"))?;
    let save: SaveFile = serde_json::from_str(&json).map_err(io::Error::other)?;
    let mut latents = Vec::new();
    for m in &save.latents {
        let n = (m.w * m.h) as usize;
        let data = read_f32s(&dir.join(format!("latent_{}.bin", m.id)))?;
        let rgb_path = dir.join(format!("latent_{}_rgb.bin", m.id));
        let rgb = if rgb_path.exists() {
            let values = read_f32s(&rgb_path)?;
            if values.len() != n * 3 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "image couleur latente corrompue",
                ));
            }
            values
                .chunks_exact(3)
                .map(|c| [c[0], c[1], c[2]])
                .collect()
        } else {
            Vec::new()
        };
        if data.len() != n {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "image latente corrompue"));
        }
        let mut doses = Vec::new();
        for (k, frame) in m.dose_frames.iter().enumerate() {
            let d = read_f32s(&dir.join(format!("latent_{}_dose{}.bin", m.id, k)))?;
            if d.len() != n {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "carte de dose corrompue"));
            }
            doses.push((*frame, d));
        }
        latents.push(LatentDisk {
            id: m.id,
            w: m.w,
            h: m.h,
            data,
            rgb,
            doses,
            dose_filt: m.dose_filt.clone(),
            dose_scale: m.dose_scale.clone(),
            paper_space: m.paper_space,
            geom_v2: m.geom_v2,
        });
    }
    Ok((save, latents))
}

#[cfg(test)]
mod tests {
    use super::*;
    use labo_core::Mode;

    #[test]
    fn roundtrip() {
        let dir = std::env::temp_dir().join(format!("labo_test_{}", std::process::id()));
        let latents = vec![LatentDisk {
            id: 1,
            w: 2,
            h: 2,
            data: vec![0.1, 0.2, 0.3, 0.4],
            rgb: vec![[0.1, 0.2, 0.3]; 4],
            doses: vec![(0, vec![1.0, 2.0, 3.0, 4.0])],
            dose_filt: vec![Some([0.0, 40.0, 54.0])],
            dose_scale: vec![1.5],
            paper_space: true,
            geom_v2: true,
        }];
        let save = SaveFile {
            version: SAVE_VERSION,
            saved_at: UnixMillis(42),
            project: Project::new("t", Mode::BlackAndWhite),
            settings: Settings::default(),
            paths: vec![Some("a.jpg".into()), None],
            selected: Some(0),
            scale: 1.5,
            secs: 20.0,
            filt: [0.0, 40.0, 54.0],
            sheets: vec![SheetSave { id: 1, x: 1.0, y: 2.0 }],
            easel: None,
            cartons: vec![CartonSave { shape: 0, x: 3.0, y: 4.0, transmit: 0.4, texture: 1, motion: 2, path: None }],
            latents: vec![LatentMeta {
                id: 1,
                w: 2,
                h: 2,
                dose_frames: vec![0],
                dose_filt: vec![Some([0.0, 40.0, 54.0])],
                dose_scale: vec![1.5],
                paper_space: true,
                geom_v2: true,
            }],
        };
        write_latents(&dir, &latents).unwrap();
        write_project(&dir, &save).unwrap();
        let (back, lat) = read(&dir).unwrap();
        assert_eq!(back.saved_at, UnixMillis(42));
        assert_eq!(back.paths.len(), 2);
        assert_eq!(lat[0].data, vec![0.1, 0.2, 0.3, 0.4]);
        assert_eq!(lat[0].rgb, vec![[0.1, 0.2, 0.3]; 4]);
        assert_eq!(lat[0].doses[0].1, vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(lat[0].dose_filt[0], Some([0.0, 40.0, 54.0]));
        assert_eq!(lat[0].dose_scale, vec![1.5]);
        assert!(lat[0].paper_space);
        assert_eq!(back.filt, [0.0, 40.0, 54.0]);
        remove_latent(&dir, 1);
        assert!(!dir.join("latent_1.bin").exists());
        assert!(!dir.join("latent_1_dose0.bin").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
