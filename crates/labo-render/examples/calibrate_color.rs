//! Planche de calibrage COULEUR (référence CPU).
//! Colonnes : jaune (décalage par rapport à la filtration conseillée).
//! Lignes   : magenta (idem). La vignette centrale = filtration conseillée.
//! Développement fixé à 120 s, pose conseillée par l'analyse du négatif.
//!
//! cargo run --release --example calibrate_color -p labo-render -- photo.jpg [planche.png]

use image::{imageops, imageops::FilterType, Rgb, RgbImage};
use labo_render::color::{
    color_params, develop_rgb, expose_rgb, geometric_mean_rgb, negative_transmittance_rgb,
    neutral_geometric_mean_rgb, recommended_secs_rgb, suggest_filtration, Filtration,
};
use labo_render::exposure::enlarger_intensity;
use std::error::Error;

const OFFSETS: [f32; 5] = [-10.0, -5.0, 0.0, 5.0, 10.0];
const TILE_W: u32 = 220;
const GAP: u32 = 6;

fn srgb_to_linear(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    (c * 255.0 + 0.5) as u8
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let input = args.next().ok_or("usage : calibrate_color <image> [sortie.png]")?;
    let output = args.next().unwrap_or_else(|| "planche_couleur.png".to_string());

    let src = image::open(&input)?.to_rgb8();
    let tile_h = (src.height() * TILE_W / src.width()).max(1);
    let small = imageops::resize(&src, TILE_W, tile_h, FilterType::Triangle);

    // Scène (luminance linéaire) puis négatif couleur (transmittance par canal)
    let scene: Vec<[f32; 3]> = small
        .pixels()
        .map(|p| [srgb_to_linear(p[0]), srgb_to_linear(p[1]), srgb_to_linear(p[2])])
        .collect();
    let neg: Vec<[f32; 3]> = scene.iter().map(|s| negative_transmittance_rgb(*s)).collect();

    // Pose : moyenne de toute l'image. Équilibre des couleurs : pixels neutres si possible.
    let t_geo = geometric_mean_rgb(&neg);
    let neutral = neutral_geometric_mean_rgb(&scene, &neg);
    println!(
        "Équilibre des couleurs calculé sur : {}",
        if neutral.is_some() { "les pixels neutres de l'image" } else { "toute l'image (aucun pixel neutre)" }
    );
    let base = suggest_filtration(neutral.unwrap_or(t_geo));
    let secs = recommended_secs_rgb(t_geo, &base, 1.0);
    println!("Filtration conseillée : C {:.0}  M {:.0}  J {:.0}", base.c, base.m, base.y);
    println!("Pose conseillée       : {:.0} s (grandissement x1.00)", secs);
    println!("Colonnes (jaune) et lignes (magenta) : {:?} par rapport à la conseillée", OFFSETS);

    let n = OFFSETS.len() as u32;
    let mut sheet = RgbImage::from_pixel(
        n * (TILE_W + GAP) + GAP,
        n * (tile_h + GAP) + GAP,
        Rgb([24, 24, 24]),
    );
    let params = color_params(120.0, 0.0);

    for (r, dm) in OFFSETS.iter().enumerate() {
        for (c, dy) in OFFSETS.iter().enumerate() {
            let filt = Filtration { c: base.c, m: base.m + dm, y: base.y + dy };
            let mut latent = vec![[0.0_f32; 3]; neg.len()];
            expose_rgb(&mut latent, &neg, None, &filt, enlarger_intensity(1.0), secs);

            let mut tile = RgbImage::new(TILE_W, tile_h);
            for (i, px) in tile.pixels_mut().enumerate() {
                let o = develop_rgb(latent[i], [0.0; 3], &params);
                *px = Rgb([linear_to_srgb(o[0]), linear_to_srgb(o[1]), linear_to_srgb(o[2])]);
            }
            let x = GAP + c as u32 * (TILE_W + GAP);
            let y = GAP + r as u32 * (tile_h + GAP);
            imageops::replace(&mut sheet, &tile, x as i64, y as i64);
        }
    }
    sheet.save(&output)?;
    println!("Planche écrite : {output}");
    Ok(())
}
