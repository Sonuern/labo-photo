//! Textures procédurales (sans dépendance à Bevy) : plâtre, inox brossé, bacs, ombres, ficelle, vignettage.
//! Toutes les fonctions renvoient des pixels RGBA 8 bits (sRGB), ligne du haut en premier.

fn hash(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_246_822_519));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Bruit de valeurs lissé, entre 0 et 1.
fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - x0), smooth(y - y0));
    let (ix, iy) = (x0 as i32, y0 as i32);
    let a = hash(ix, iy, seed);
    let b = hash(ix + 1, iy, seed);
    let c = hash(ix, iy + 1, seed);
    let d = hash(ix + 1, iy + 1, seed);
    let top = a + (b - a) * fx;
    let bot = c + (d - c) * fx;
    top + (bot - top) * fy
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    0.5 * vnoise(x, y, seed) + 0.3 * vnoise(x * 2.0, y * 2.0, seed + 1) + 0.2 * vnoise(x * 4.0, y * 4.0, seed + 2)
}

fn push(out: &mut Vec<u8>, c: [f32; 3], a: f32) {
    for v in c {
        out.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
    }
    out.push((a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
}

/// Distance signée à un rectangle arrondi centré (négative à l'intérieur).
fn rr_dist(px: f32, py: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = px.abs() - (hw - r);
    let qy = py.abs() - (hh - r);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Modulation de la réflectance due au relief du papier (facteur multiplicatif proche de 1).
/// `u_cm`, `v_cm` : position sur la feuille ; `coarse` agrandit le motif (aperçu à l'écran).
pub fn surface_mod(kind: labo_core::Surface, u_cm: f32, v_cm: f32, coarse: f32) -> f32 {
    use labo_core::Surface;
    let noise = |cell: f32, seed: u32| {
        let c = cell * coarse;
        hash((u_cm / c).floor() as i32, (v_cm / c).floor() as i32, seed) - 0.5
    };
    match kind {
        Surface::Glossy => 1.0,
        Surface::Matte => 1.0 + 0.03 * noise(0.03, 31),
        Surface::Pearl => 1.0 + 0.05 * noise(0.03, 32),
        Surface::Grain => 1.0 + 0.14 * noise(0.05, 33) + 0.04 * noise(0.16, 34),
        Surface::Linen => {
            let p = 0.18 * coarse;
            let t = std::f32::consts::TAU;
            1.0 + 0.06 * 0.5 * ((u_cm / p * t).sin() + (v_cm / p * t).sin()) + 0.02 * noise(0.04, 35)
        }
    }
}

/// Reflet progressif du papier brillant.
/// Les pixels sont RGBA, avec une transparence qui augmente vers le bas.
pub fn paper_reflection(w: u32, h: u32, intensity: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);

    for y in 0..h {
        let t = y as f32 / h.max(1) as f32;
        let fade = (1.0 - t).powi(2);
        let alpha = intensity * fade;

        for _x in 0..w {
            push(&mut out, [1.0, 1.0, 1.0], alpha);
        }
    }

    out
}

/// Mur en plâtre peint : grain fin, grandes taches douces, un peu plus clair en haut.
pub fn plaster(w: u32, h: u32, base: [f32; 3]) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32, y as f32);
            let n = fbm(fx / 40.0, fy / 40.0, 1) - 0.5;
            let grain = hash(x as i32, y as i32, 7) - 0.5;
            let top = 1.0 + 0.10 * (0.5 - fy / h as f32);
            let v = (1.0 + n * 0.16 + grain * 0.05) * top;
            push(&mut out, [base[0] * v, base[1] * v, base[2] * v], 1.0);
        }
    }
    out
}

/// Inox brossé : longues stries horizontales et un reflet diagonal.
pub fn steel(w: u32, h: u32) -> Vec<u8> {
    let base = [0.60_f32, 0.62, 0.65];
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32, y as f32);
            let streak = vnoise(fx / 90.0, fy * 1.7, 3) - 0.5;
            let row = hash(0, y as i32, 5) - 0.5;
            let grain = hash(x as i32, y as i32, 9) - 0.5;
            let band = fx / w as f32 - 0.3 - 0.25 * (fy / h as f32);
            let glare = 0.12 * (-(band * band) / 0.02).exp();
            let v = 1.0 + streak * 0.12 + row * 0.05 + grain * 0.03 + glare;
            push(&mut out, [base[0] * v, base[1] * v, base[2] * v], 1.0);
        }
    }
    out
}

/// Bac photographique en plastique : rebord biseauté, fond avec trois nervures, liquide et reflets.
/// `rim` : couleur du plastique, `liquid` : couleur du bain (sRGB 0..1).
pub fn tray(w: u32, h: u32, rim: [f32; 3], liquid: [f32; 3]) -> Vec<u8> {
    let (wf, hf) = (w as f32, h as f32);
    let rw = 14.0;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let px = x as f32 + 0.5 - wf / 2.0;
            let py = y as f32 + 0.5 - hf / 2.0;
            let d_out = rr_dist(px, py, wf / 2.0, hf / 2.0, 22.0);
            let a = (0.5 - d_out).clamp(0.0, 1.0);
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let d_in = rr_dist(px, py, wf / 2.0 - rw, hf / 2.0 - rw, 12.0);
            let grain = (hash(x as i32, y as i32, 11) - 0.5) * 0.03;
            let mut c: [f32; 3];
            if d_in >= 0.0 {
                let e = -d_out;
                let mut s = 1.0 + 0.10 * (-py / (hf / 2.0));
                if e < 2.5 {
                    s *= 0.86;
                }
                if d_in < 3.0 {
                    s *= 0.90;
                }
                c = [rim[0] * s, rim[1] * s, rim[2] * s];
            } else {
                let t = (-d_in / 26.0).clamp(0.0, 1.0);
                let s = (0.74 + 0.26 * t) * (0.96 + 0.08 * (y as f32 / hf));
                let band = x as f32 / wf - 0.25 - 0.35 * (y as f32 / hf);
                let glare = 0.10 * (-(band * band) / 0.004).exp();
                c = [liquid[0] * s + glare, liquid[1] * s + glare, liquid[2] * s + glare];
                for k in 0..3 {
                    let cx = wf * (0.3 + 0.2 * k as f32) + py * 0.05;
                    let dx = (x as f32 + 0.5 - cx).abs();
                    if dx < 3.0 && (y as f32) > hf * 0.22 && (y as f32) < hf * 0.86 {
                        let m = (1.0 - dx / 3.0) * 0.5;
                        for ch in 0..3 {
                            c[ch] += (liquid[ch] * 1.25 + 0.05 - c[ch]) * m;
                        }
                    }
                }
                if py > 0.0 && d_in > -5.0 && d_in < -1.0 {
                    for v in c.iter_mut() {
                        *v += 0.10;
                    }
                }
            }
            for v in c.iter_mut() {
                *v += grain;
            }
            push(&mut out, c, a);
        }
    }
    out
}

/// Ombre portée floue d'un rectangle arrondi (noir, transparence variable).
pub fn soft_shadow(w: u32, h: u32, radius: f32, blur: f32) -> Vec<u8> {
    let (wf, hf) = (w as f32, h as f32);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let px = x as f32 + 0.5 - wf / 2.0;
            let py = y as f32 + 0.5 - hf / 2.0;
            let d = rr_dist(px, py, wf / 2.0 - blur, hf / 2.0 - blur, radius);
            let a = 0.45 * (1.0 - smooth((d / blur).clamp(0.0, 1.0)));
            push(&mut out, [0.0, 0.0, 0.0], a);
        }
    }
    out
}

/// Ficelle de chanvre torsadée (arrondie, avec un léger dégradé).
pub fn twine(w: u32, h: u32) -> Vec<u8> {
    let base = [0.72_f32, 0.60, 0.40];
    let c = h as f32 / 2.0;
    let r = c - 0.5;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let dy = (y as f32 + 0.5 - c).abs();
            let a = (r + 0.5 - dy).clamp(0.0, 1.0);
            let profile = 1.0 - (dy / c).powi(2);
            let twist = 0.85 + 0.15 * ((x as f32 * 0.9 + y as f32 * 1.8).sin());
            let s = twist * (0.65 + 0.35 * profile);
            push(&mut out, [base[0] * s, base[1] * s, base[2] * s], a);
        }
    }
    out
}

/// Vignettage : noir transparent au centre, opaque vers les coins.
pub fn vignette(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
            let r2 = (dx * dx + dy * dy) / 2.0;
            let a = smooth(((r2 - 0.25) / 0.75).clamp(0.0, 1.0));
            push(&mut out, [0.0, 0.0, 0.0], a);
        }
    }
    out
}

/// Molette ronde vue de face : tranche moletée, face légèrement bombée, capuchon central.
/// Avec une face et un moletage neutres (gris clair), le sprite peut être teinté par Bevy.
pub fn knob(size: u32, face: [f32; 3], edge: [f32; 3]) -> Vec<u8> {
    let half = size as f32 / 2.0;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let r = (dx * dx + dy * dy).sqrt() / half;
            let a = ((1.0 - r) * half + 0.5).clamp(0.0, 1.0);
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let light = (-dx - dy) / (half * 1.414);
            let ang = dy.atan2(dx);
            let c: [f32; 3];
            if r > 0.80 {
                let notch = ((ang / std::f32::consts::TAU * 72.0).floor() as i32 & 1) as f32;
                let s = (1.0 - 0.22 * notch) * (1.0 + 0.25 * light);
                c = [edge[0] * s, edge[1] * s, edge[2] * s];
            } else if r > 0.76 {
                c = [face[0] * 0.55, face[1] * 0.55, face[2] * 0.55];
            } else if r < 0.18 {
                let s = 0.75 + 0.3 * light;
                c = [face[0] * s, face[1] * s, face[2] * s];
            } else {
                let s = 1.0 + 0.16 * light - 0.10 * r;
                c = [face[0] * s, face[1] * s, face[2] * s];
            }
            push(&mut out, c, a);
        }
    }
    out
}

/// Cadran de minuterie : face blanche, graduations, anneau noir et capuchon rouge.
pub fn dial(size: u32) -> Vec<u8> {
    let half = size as f32 / 2.0;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let r = (dx * dx + dy * dy).sqrt() / half;
            let a = ((1.0 - r) * half + 0.5).clamp(0.0, 1.0);
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let light = (-dx - dy) / (half * 1.414);
            let ang = dy.atan2(dx);
            let c: [f32; 3];
            if r > 0.95 {
                c = [0.10, 0.10, 0.11];
            } else if r < 0.36 {
                let s = 0.85 + 0.3 * light;
                c = [0.80 * s, 0.08 * s, 0.08 * s];
            } else {
                let t = ang / std::f32::consts::TAU * 60.0;
                let frac = (t - t.round()).abs();
                let major = (t.round() as i32).rem_euclid(5) == 0;
                let r_start = if major { 0.62 } else { 0.80 };
                let width = if major { 0.10 } else { 0.07 };
                if r > r_start && frac < width {
                    c = [0.08, 0.08, 0.08];
                } else {
                    c = [0.93, 0.93, 0.90];
                }
            }
            push(&mut out, c, a);
        }
    }
    out
}

/// Règle graduée blanche sur fond transparent (colonne de l'agrandisseur) : un trait tous les 10 px.
pub fn ruler(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let long = y % 50 == 0;
            let len = if long { w as f32 * 0.55 } else { w as f32 * 0.30 };
            let on = y % 10 == 0 && (x as f32) < len && (x as f32) > 3.0;
            if on {
                push(&mut out, [0.85, 0.85, 0.80], 0.9);
            } else {
                out.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    out
}

/// Soufflet : plis horizontaux sombres.
pub fn bellows(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let phase = (y % 8) as f32 / 8.0;
            let fold = (phase * std::f32::consts::PI).sin();
            let v = 0.14 + 0.24 * fold;
            let grain = (hash(x as i32, y as i32, 21) - 0.5) * 0.02;
            let edge = (x as f32 / w as f32 - 0.5).abs() * 2.0;
            let v = (v + grain) * (1.0 - 0.3 * edge * edge);
            push(&mut out, [v, v, v * 1.05], 1.0);
        }
    }
    out
}

/// Collerette chromée d'un bouton poussoir (anneau métallique autour d'un puits sombre).
pub fn button_ring(size: u32) -> Vec<u8> {
    let half = size as f32 / 2.0;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let r = (dx * dx + dy * dy).sqrt() / half;
            let a = ((1.0 - r) * half + 0.5).clamp(0.0, 1.0);
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let light = (-dx - dy) / (half * 1.414);
            let c: [f32; 3] = if r > 0.93 {
                [0.12, 0.12, 0.13]
            } else if r > 0.70 {
                let s = 0.72 + 0.38 * light;
                [0.78 * s, 0.79 * s, 0.82 * s]
            } else {
                [0.05, 0.05, 0.06]
            };
            push(&mut out, c, a);
        }
    }
    out
}

/// Calotte bombée d'un bouton poussoir, en gris neutre : le sprite peut être teinté (vert, rouge...).
pub fn dome(size: u32) -> Vec<u8> {
    let half = size as f32 / 2.0;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 + 0.5 - half) / half;
            let dy = (y as f32 + 0.5 - half) / half;
            let r = (dx * dx + dy * dy).sqrt();
            let a = ((1.0 - r) * half + 0.5).clamp(0.0, 1.0);
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let light = (-dx - dy) / 1.414;
            let spec = 0.35 * (-((dx + 0.32).powi(2) + (dy + 0.32).powi(2)) / 0.03).exp();
            let v = 0.80 * (0.80 + 0.28 * light - 0.22 * r * r) + spec;
            push(&mut out, [v, v, v], a);
        }
    }
    out
}

/// Plaque d'interrupteur en bakélite ivoire : biseau, liseré gravé et léger grain.
pub fn switch_plate(w: u32, h: u32) -> Vec<u8> {
    let (wf, hf) = (w as f32, h as f32);
    let base = [0.86_f32, 0.83, 0.74];
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let px = x as f32 + 0.5 - wf / 2.0;
            let py = y as f32 + 0.5 - hf / 2.0;
            let d = rr_dist(px, py, wf / 2.0, hf / 2.0, 14.0);
            let a = (0.5 - d).clamp(0.0, 1.0);
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let e = -d;
            let mut s = 1.0 + 0.10 * (-(px + py) / (wf / 2.0 + hf / 2.0));
            if e < 3.0 {
                s *= 0.80 + 0.07 * e;
            }
            if (8.0..9.5).contains(&e) {
                s *= 0.90;
            }
            let grain = (hash(x as i32, y as i32, 41) - 0.5) * 0.03;
            push(&mut out, [base[0] * s + grain, base[1] * s + grain, base[2] * s + grain], a);
        }
    }
    out
}

/// Halo lumineux : blanc au centre, transparent sur les bords (à teinter).
pub fn glow(size: u32) -> Vec<u8> {
    let half = size as f32 / 2.0;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let r = ((dx * dx + dy * dy).sqrt() / half).clamp(0.0, 1.0);
            let a = (1.0 - r).powi(2);
            push(&mut out, [1.0, 1.0, 1.0], a);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match() {
        assert_eq!(plaster(8, 4, [0.5; 3]).len(), 8 * 4 * 4);
        assert_eq!(steel(8, 4).len(), 8 * 4 * 4);
        assert_eq!(twine(16, 6).len(), 16 * 6 * 4);
        assert_eq!(vignette(8, 8).len(), 8 * 8 * 4);
        assert_eq!(soft_shadow(20, 10, 4.0, 3.0).len(), 20 * 10 * 4);
        assert_eq!(knob(16, [0.9; 3], [0.6; 3]).len(), 16 * 16 * 4);
        assert_eq!(dial(16).len(), 16 * 16 * 4);
        assert_eq!(ruler(8, 20).len(), 8 * 20 * 4);
        assert_eq!(bellows(8, 20).len(), 8 * 20 * 4);
        assert_eq!(button_ring(16).len(), 16 * 16 * 4);
        assert_eq!(dome(16).len(), 16 * 16 * 4);
        assert_eq!(switch_plate(20, 30).len(), 20 * 30 * 4);
        assert_eq!(glow(16).len(), 16 * 16 * 4);
    }

    #[test]
    fn glossy_surface_is_neutral_and_grain_varies() {
        use labo_core::Surface;
        assert_eq!(surface_mod(Surface::Glossy, 1.0, 2.0, 1.0), 1.0);
        let a = surface_mod(Surface::Grain, 1.0, 2.0, 1.0);
        let b = surface_mod(Surface::Grain, 1.2, 2.0, 1.0);
        assert!(a != b && (a - 1.0).abs() < 0.2);
    }

    #[test]
    fn tray_has_rounded_transparent_corners_and_opaque_center() {
        let (w, h) = (344u32, 244u32);
        let t = tray(w, h, [0.9, 0.9, 0.8], [0.7, 0.8, 0.5]);
        assert_eq!(t.len(), (w * h * 4) as usize);
        assert_eq!(t[3], 0); // coin haut gauche transparent
        let center = ((h / 2 * w + w / 2) * 4 + 3) as usize;
        assert_eq!(t[center], 255);
    }

    #[test]
    fn vignette_is_clear_in_the_middle_and_dark_in_corners() {
        let v = vignette(32, 32);
        let mid = ((16 * 32 + 16) * 4 + 3) as usize;
        assert_eq!(v[mid], 0);
        assert!(v[3] > 200);
    }
}
