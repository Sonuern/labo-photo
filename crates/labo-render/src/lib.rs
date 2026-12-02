//! Simulation photographique N&B.
//! - `exposure` : négatif -> lumière -> image latente (accumulée à chaque frame)
//! - `develop`  : image latente -> épreuve visible (courbe H&D, fonction du temps de bain)
//!
//! `develop::reflectance` est la RÉFÉRENCE CPU du shader `shaders/develop.wgsl` :
//! les deux doivent rester strictement équivalents (les paramètres sont calculés
//! côté CPU, le shader ne fait que les appliquer).

pub mod color;
pub mod develop;
pub mod exposure;

/// Source du shader de développement (fragment plein écran).
pub const DEVELOP_WGSL: &str = include_str!("../shaders/develop.wgsl");
