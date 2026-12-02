//! Développement : courbe caractéristique (H&D) dépendant du temps de bain.
//! D = Dmin + fog(t) + Dmax(t) * sigmoïde( k(t) * (log10 E - logE0(t)) )
//! reflectance = blanc_papier * 10^(-D)

pub const LOG2_10: f32 = 3.321_928;
const LOG10_2: f32 = 0.301_029_995;

const TAU_SECS: f32 = 55.0; // cinétique du révélateur
const DMAX_FULL: f32 = 2.1; // densité max du papier
const DMIN_BASE: f32 = 0.04; // voile de base du papier
pub const LOG_E0: f32 = -0.5; // vitesse du papier (point milieu), à calibrer
const K_MIN: f32 = 1.5; // contraste d'un développement très court
const K_MAX: f32 = 5.0; // contraste d'un développement complet
const FOG_START_SECS: f32 = 150.0; // au-delà : surdéveloppement, voile
const FOG_RATE: f32 = 0.004; // densité de voile par seconde excédentaire
const FOG_MAX: f32 = 1.0;
const PAPER_WHITE: f32 = 0.9;
const WET_DARKEN: f32 = 0.30; // un papier trempé paraît ~30 % plus sombre

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DevelopParams {
    pub k: f32,
    pub log_e0: f32,
    pub dmax: f32,
    pub dmin: f32,
    pub fog: f32,
    pub wetness: f32,
    pub paper_white: f32,
}

impl DevelopParams {
    /// Paramètres pour un temps passé dans le révélateur.
    pub fn for_developer_secs(secs: f32) -> Self {
        let t = secs.max(0.0);
        let f = 1.0 - (-t / TAU_SECS).exp(); // 0 -> 1 : avancement du développement
        Self {
            k: K_MIN + (K_MAX - K_MIN) * f,
            // développement court : il faut plus d'exposition pour apparaître
            log_e0: LOG_E0 + 0.4 * (1.0 - f),
            dmax: DMAX_FULL * f,
            dmin: DMIN_BASE,
            fog: (FOG_RATE * (t - FOG_START_SECS).max(0.0)).min(FOG_MAX),
            wetness: 1.0,
            paper_white: PAPER_WHITE,
        }
    }

    pub fn with_wetness(mut self, wetness: f32) -> Self {
        self.wetness = wetness.clamp(0.0, 1.0);
        self
    }

    /// Octets du buffer uniforme (8 × f32, aligné 16) pour le shader.
    pub fn to_bytes(&self) -> [u8; 32] {
        let vals = [self.k, self.log_e0, self.dmax, self.dmin, self.fog, self.wetness, self.paper_white, 0.0];
        let mut out = [0u8; 32];
        for (i, v) in vals.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&v.to_ne_bytes());
        }
        out
    }
}

/// Réflectance (0..1, linéaire) d'un pixel d'exposition cumulée `e`.
/// Miroir exact du shader WGSL.
pub fn reflectance(e: f32, p: &DevelopParams) -> f32 {
    let log_e = (e + 1e-6).log2() * LOG10_2;
    let s = 1.0 / (1.0 + (-p.k * (log_e - p.log_e0)).exp());
    let d = p.dmin + p.fog + p.dmax * s;
    let refl = p.paper_white * (-d * LOG2_10).exp2();
    refl * (1.0 - WET_DARKEN * p.wetness)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dry(secs: f32) -> DevelopParams {
        DevelopParams::for_developer_secs(secs).with_wetness(0.0)
    }

    #[test]
    fn more_exposure_means_darker() {
        let p = dry(120.0);
        assert!(reflectance(0.01, &p) > reflectance(0.3, &p));
        assert!(reflectance(0.3, &p) > reflectance(10.0, &p));
    }

    #[test]
    fn short_development_is_pale_and_flat() {
        let range = |s: f32| {
            let p = dry(s);
            reflectance(0.005, &p) - reflectance(20.0, &p)
        };
        assert!(range(20.0) < range(120.0));
    }

    #[test]
    fn overdevelopment_veils_the_whites() {
        let white = |s: f32| reflectance(0.0, &dry(s));
        assert!(white(600.0) < white(120.0));
    }

    #[test]
    fn wet_print_is_darker() {
        let p = DevelopParams::for_developer_secs(120.0);
        assert!(reflectance(0.3, &p.with_wetness(1.0)) < reflectance(0.3, &p.with_wetness(0.0)));
    }
}
