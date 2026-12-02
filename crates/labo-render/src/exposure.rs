//! Exposition : tout est en unités arbitraires, à calibrer à l'œil.

/// Intensité de l'agrandisseur à l'échelle de référence (1.0).
pub const BASE_INTENSITY: f32 = 0.33;
/// Exposition parasite par seconde en lumière blanche (papier non fixé).
pub const WHITE_LIGHT_E_PER_SEC: f32 = 0.05;
/// Lumière rouge de sûreté : quasi inoffensive, mais pas strictement nulle.
pub const RED_LIGHT_E_PER_SEC: f32 = 0.00002;

/// Loi de l'inverse du carré : agrandir x2 divise la lumière par 4.
/// `scale` = grandissement relatif à la référence (molette de l'agrandisseur).
pub fn enlarger_intensity(scale: f32) -> f32 {
    BASE_INTENSITY / (scale * scale).max(1e-4)
}

/// Transmittance du négatif pour une luminance de scène linéaire `l` (0..1).
/// Densité = base + gamma * log10(L) : une zone claire de la scène donne une
/// zone dense (sombre) du négatif, donc peu de lumière sur le papier.
pub fn negative_transmittance(l: f32) -> f32 {
    const D_BASE: f32 = 0.2;
    const GAMMA_NEG: f32 = 0.65;
    const L_MIN: f32 = 0.003;
    let d = D_BASE + GAMMA_NEG * (l.clamp(L_MIN, 1.0).log10() - L_MIN.log10());
    10f32.powf(-d)
}

/// Accumule l'exposition d'une frame dans l'image latente.
/// `mask` : voile des cartons/calques à CET instant (1 = pleine lumière, 0 = réservé).
/// L'accumulation par frame fait que le geste (carton animé) compte vraiment.
pub fn expose(latent: &mut [f32], negative_t: &[f32], mask: Option<&[f32]>, intensity: f32, dt: f32) {
    debug_assert_eq!(latent.len(), negative_t.len());
    for (i, (e, t)) in latent.iter_mut().zip(negative_t).enumerate() {
        let m = mask.map_or(1.0, |m| m[i]);
        *e += t * m * intensity * dt;
    }
}

/// Voile uniforme (lumière parasite sur un papier non fixé).
pub fn fog_uniform(latent: &mut [f32], secs: f32, e_per_sec: f32) {
    let add = secs * e_per_sec;
    for e in latent.iter_mut() {
        *e += add;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_square() {
        assert!((enlarger_intensity(2.0) - enlarger_intensity(1.0) / 4.0).abs() < 1e-6);
    }

    #[test]
    fn bright_scene_gives_dense_negative() {
        assert!(negative_transmittance(0.9) < negative_transmittance(0.05));
    }

    #[test]
    fn mask_reserves_light() {
        let mut latent = vec![0.0; 2];
        expose(&mut latent, &[0.5, 0.5], Some(&[1.0, 0.0]), 1.0, 2.0);
        assert_eq!(latent, vec![1.0, 0.0]);
    }
}
