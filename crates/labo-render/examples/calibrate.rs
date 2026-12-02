//! Planche-contact de calibrage (référence CPU).
//! Colonnes : temps d'exposition. Lignes : temps de révélateur.
//!
//! cargo run --release --example calibrate -p labo-render -- photo.jpg [planche.png]

use image::{imageops, imageops::FilterType, GrayImage, Luma};
use labo_render::develop::{reflectance, DevelopParams};
use labo_render::exposure::{enlarger_intensity, negative_transmittance};
use std::error::Error;

const EXPOSURES: [f32; 4] = [5.0, 10.0, 20.0, 40.0]; // secondes
const DEVELOPS: [f32; 5] = [30.0, 60.0, 120.0, 180.0, 300.0]; // secondes
const TILE_W: u32 = 280;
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
    let input = args.next().ok_or("usage : calibrate <image> [sortie.png]")?;
    let output = args.next().unwrap_or_else(|| "planche.png".to_string());

    let src = image::open(&input)?.to_luma8();
    let tile_h = (src.height() * TILE_W / src.width()).max(1);
    let small = imageops::resize(&src, TILE_W, tile_h, FilterType::Triangle);

    // Négatif : transmittance par pixel (calculée une seule fois)
    let neg: Vec<f32> = small.pixels().map(|p| negative_transmittance(srgb_to_linear(p.0[0]))).collect();
    let intensity = enlarger_intensity(1.0);

    let cols = EXPOSURES.len() as u32;
    let rows = DEVELOPS.len() as u32;
    let mut sheet = GrayImage::from_pixel(
        cols * (TILE_W + GAP) + GAP,
        rows * (tile_h + GAP) + GAP,
        Luma([24]),
    );

    for (r, dev) in DEVELOPS.iter().enumerate() {
        let params = DevelopParams::for_developer_secs(*dev).with_wetness(0.0);
        for (c, expo) in EXPOSURES.iter().enumerate() {
            let mut tile = GrayImage::new(TILE_W, tile_h);
            for (i, px) in tile.pixels_mut().enumerate() {
                let e = neg[i] * intensity * expo; // exposition cumulée de ce pixel
                px.0[0] = linear_to_srgb(reflectance(e, &params));
            }
            let x = GAP + c as u32 * (TILE_W + GAP);
            let y = GAP + r as u32 * (tile_h + GAP);
            imageops::replace(&mut sheet, &tile, x as i64, y as i64);
        }
    }

    sheet.save(&output)?;
    println!("Planche écrite : {output}");
    println!("Colonnes (expo) : {:?} s", EXPOSURES);
    println!("Lignes (révélateur) : {:?} s", DEVELOPS);
    Ok(())
}
