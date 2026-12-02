//! Simulation couleur : négatif couleur (masque orangé), filtration C/M/J sur
//! l'agrandisseur, papier à 3 couches, développement. Tout est par canal [R, V, B].
//!
//! Correspondance couche / colorant / filtre :
//!   couche sensible au rouge  -> colorant cyan    -> filtre cyan   (absorbe le rouge)
//!   couche sensible au vert   -> colorant magenta -> filtre magenta (absorbe le vert)
//!   couche sensible au bleu   -> colorant jaune   -> filtre jaune  (absorbe le bleu)

use crate::develop::{reflectance, DevelopParams, LOG_E0};
use crate::exposure::{enlarger_intensity, RED_LIGHT_E_PER_SEC, WHITE_LIGHT_E_PER_SEC};

/// Densité de base du négatif par canal : le masque orangé bloque surtout le bleu.
pub const MASK_BASE: [f32; 3] = [0.15, 0.35, 0.65];
const GAMMA_NEG: f32 = 0.65;
const L_MIN: f32 = 0.003;

/// Sensibilité relative des trois couches du papier (la couche bleue est la plus rapide).
pub const PAPER_SPEED: [f32; 3] = [1.0, 4.0, 11.0];

/// Vitesse de développement relative de chaque couche : un temps de bain anormal
/// provoque donc une dominante de couleur.
pub const LAYER_DEV_SPEED: [f32; 3] = [0.97, 1.0, 1.03];

/// Pente de la courbe du papier couleur par rapport au noir et blanc de référence (1.0 = identique).
/// Calée sur une photo de test : à 0.8 les hautes lumières restaient trop ternes (blancs à 75 % de l'original).
pub const COLOR_SLOPE: f32 = 1.0;

/// Décalage (en log10) de la pose conseillée par rapport au milieu de la courbe du papier
/// (0 = milieu ; négatif = pose plus courte, épreuve plus claire).
pub const COLOR_EXPOSURE_SHIFT: f32 = 0.0;

/// Filtration maximale, en unités CC (1 unité = 0,01 de densité).
pub const FILTER_MAX: f32 = 200.0;

/// Transmittance du négatif couleur pour une luminance de scène linéaire [R, V, B].
pub fn negative_transmittance_rgb(l: [f32; 3]) -> [f32; 3] {
    let mut out = [0.0; 3];
    for c in 0..3 {
        let d = MASK_BASE[c] + GAMMA_NEG * (l[c].clamp(L_MIN, 1.0).log10() - L_MIN.log10());
        out[c] = 10f32.powf(-d);
    }
    out
}

/// Filtration de la tête d'agrandisseur, en unités CC (0 à 200).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Filtration {
    pub c: f32,
    pub m: f32,
    pub y: f32,
}

impl Filtration {
    pub const NONE: Filtration = Filtration { c: 0.0, m: 0.0, y: 0.0 };

    pub fn clamped(self) -> Self {
        Filtration {
            c: self.c.clamp(0.0, FILTER_MAX),
            m: self.m.clamp(0.0, FILTER_MAX),
            y: self.y.clamp(0.0, FILTER_MAX),
        }
    }

    /// Part de lumière qui traverse les filtres, par canal [R, V, B].
    pub fn transmittance(&self) -> [f32; 3] {
        let f = self.clamped();
        [
            10f32.powf(-f.c / 100.0),
            10f32.powf(-f.m / 100.0),
            10f32.powf(-f.y / 100.0),
        ]
    }
}

/// Accumule l'exposition d'une frame dans l'image latente couleur.
/// `mask` : voile des cartons (1 = pleine lumière), commun aux trois couches.
pub fn expose_rgb(
    latent: &mut [[f32; 3]],
    neg: &[[f32; 3]],
    mask: Option<&[f32]>,
    filt: &Filtration,
    intensity: f32,
    dt: f32,
) {
    debug_assert_eq!(latent.len(), neg.len());
    let ft = filt.transmittance();
    for (i, (e, t)) in latent.iter_mut().zip(neg).enumerate() {
        let m = mask.map_or(1.0, |m| m[i]);
        for c in 0..3 {
            e[c] += PAPER_SPEED[c] * t[c] * ft[c] * m * intensity * dt;
        }
    }
}

/// Voile uniforme par canal (la lumière blanche impressionne surtout la couche bleue).
pub fn fog_rgb(secs: f32, e_per_sec: f32) -> [f32; 3] {
    [
        PAPER_SPEED[0] * secs * e_per_sec,
        PAPER_SPEED[1] * secs * e_per_sec,
        PAPER_SPEED[2] * secs * e_per_sec,
    ]
}

/// Réponse des trois couches à la lumière de sûreté rouge : seule la couche sensible au
/// rouge réagit (fuite minime sur la verte). Un papier couleur n'est PAS voilé en bleu
/// par une lumière rouge.
pub const SAFELIGHT_RESPONSE: [f32; 3] = [1.0, 0.02, 0.0];

/// Voile dû à la lumière ambiante, par couche : la lumière blanche impressionne les trois
/// couches (selon leur vitesse, la bleue est la plus touchée) ; la lumière rouge, surtout
/// la couche rouge.
pub fn ambient_fog_rgb(white_secs: f32, red_secs: f32) -> [f32; 3] {
    let w = white_secs * WHITE_LIGHT_E_PER_SEC;
    let r = red_secs * RED_LIGHT_E_PER_SEC;
    std::array::from_fn(|c| PAPER_SPEED[c] * (w + r * SAFELIGHT_RESPONSE[c]))
}

/// Paramètres de développement des trois couches pour un temps de révélateur donné.
pub fn color_params(dev_secs: f32, wetness: f32) -> [DevelopParams; 3] {
    std::array::from_fn(|c| {
        let mut p = DevelopParams::for_developer_secs(dev_secs * LAYER_DEV_SPEED[c]).with_wetness(wetness);
        p.k *= COLOR_SLOPE;
        p
    })
}

/// Réflectance [R, V, B] (linéaire) d'un pixel d'exposition cumulée `e`.
pub fn develop_rgb(e: [f32; 3], fog: [f32; 3], p: &[DevelopParams; 3]) -> [f32; 3] {
    [
        reflectance(e[0] + fog[0], &p[0]),
        reflectance(e[1] + fog[1], &p[1]),
        reflectance(e[2] + fog[2], &p[2]),
    ]
}

/// Transmittance moyenne géométrique par canal (la « pose moyenne » du négatif).
pub fn geometric_mean_rgb(trans: &[[f32; 3]]) -> [f32; 3] {
    let n = trans.len().max(1) as f32;
    let mut sum = [0.0_f32; 3];
    for t in trans {
        for c in 0..3 {
            sum[c] += t[c].max(1e-6).ln();
        }
    }
    [(sum[0] / n).exp(), (sum[1] / n).exp(), (sum[2] / n).exp()]
}

/// Transmittance moyenne géométrique des seuls pixels « presque neutres » de la scène
/// (gris, blancs, ombres sans couleur). Sert à équilibrer les couleurs sans être trompé
/// par un sujet dominant (herbe, ciel...) : c'est l'« échec du sujet » des analyseurs
/// classiques, qui supposent que la moyenne de l'image est grise.
/// `scene` : luminance linéaire [R, V, B] ; `neg` : transmittance du négatif correspondante.
/// Renvoie None s'il y a moins de 2 % de pixels neutres.
pub fn neutral_geometric_mean_rgb(scene: &[[f32; 3]], neg: &[[f32; 3]]) -> Option<[f32; 3]> {
    let mut sum = [0.0_f32; 3];
    let mut n = 0usize;
    for (s, t) in scene.iter().zip(neg) {
        let mx = s[0].max(s[1]).max(s[2]);
        let mn = s[0].min(s[1]).min(s[2]);
        let mean = (s[0] + s[1] + s[2]) / 3.0;
        if mn > 1e-4 && mx / mn < 1.25 && mean > 0.03 && mean < 0.9 {
            for c in 0..3 {
                sum[c] += t[c].max(1e-6).ln();
            }
            n += 1;
        }
    }
    if n * 50 < scene.len() || n == 0 {
        return None;
    }
    Some(std::array::from_fn(|c| (sum[c] / n as f32).exp()))
}

/// Filtration qui équilibre les trois couches pour la pose moyenne du négatif
/// (le rôle de l'analyseur couleur). Le canal le moins exposé n'est pas filtré.
pub fn suggest_filtration(t_geo: [f32; 3]) -> Filtration {
    let g: [f32; 3] = std::array::from_fn(|c| t_geo[c] * PAPER_SPEED[c]);
    let min = g[0].min(g[1]).min(g[2]).max(1e-9);
    let f: [f32; 3] = std::array::from_fn(|c| 100.0 * (g[c] / min).log10());
    Filtration { c: f[0], m: f[1], y: f[2] }.clamped()
}

/// Pose (à grandissement 1.0) pour laquelle la luminance moyenne de l'épreuve (développement
/// 120 s) égale celle de la scène : reproduction fidèle de la luminosité, y compris pour une
/// image sombre ou claire (une pose « au gris moyen » éclaircirait à outrance une scène
/// sombre). Recherche par dichotomie sur un échantillon de pixels.
/// `scene` : luminance linéaire [R, V, B] ; `neg` : transmittance du négatif correspondante.
pub fn faithful_secs_rgb(scene: &[[f32; 3]], neg: &[[f32; 3]], filt: &Filtration) -> f32 {
    let n = scene.len().min(neg.len());
    if n == 0 {
        return 15.0;
    }
    let step = (n / 20_000).max(1);
    let ft = filt.transmittance();
    let params = color_params(120.0, 0.0);
    let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];

    let mut target = 0.0_f32;
    let mut count = 0.0_f32;
    for i in (0..n).step_by(step) {
        target += lum(scene[i]);
        count += 1.0;
    }
    target /= count;

    let intensity = enlarger_intensity(1.0);
    let mean_print = |secs: f32| -> f32 {
        let mut sum = 0.0_f32;
        for i in (0..n).step_by(step) {
            let e = [
                PAPER_SPEED[0] * neg[i][0] * ft[0] * intensity * secs,
                PAPER_SPEED[1] * neg[i][1] * ft[1] * intensity * secs,
                PAPER_SPEED[2] * neg[i][2] * ft[2] * intensity * secs,
            ];
            sum += lum(develop_rgb(e, [0.0; 3], &params));
        }
        sum / count
    };

    // la luminance de l'épreuve décroît avec la pose : dichotomie sur log10(secondes)
    let (mut lo, mut hi) = (-1.0_f32, 3.0_f32);
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if mean_print(10f32.powf(mid)) > target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    10f32.powf((lo + hi) / 2.0)
}

/// Pose qui place l'exposition moyenne des trois couches au milieu de la courbe du papier.
pub fn recommended_secs_rgb(t_geo: [f32; 3], filt: &Filtration, scale: f32) -> f32 {
    let ft = filt.transmittance();
    let mean_ln = (0..3)
        .map(|c| (t_geo[c] * PAPER_SPEED[c] * ft[c]).max(1e-9).ln())
        .sum::<f32>()
        / 3.0;
    10f32.powf(LOG_E0 + COLOR_EXPOSURE_SHIFT) / (mean_ln.exp() * enlarger_intensity(scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Épreuve d'un pixel de gris `l` : pose `secs` à grandissement 1, développement `dev`.
    fn print_of(l: f32, filt: Filtration, secs: f32, dev: f32) -> [f32; 3] {
        let mut latent = [[0.0_f32; 3]; 1];
        let neg = [negative_transmittance_rgb([l; 3])];
        expose_rgb(&mut latent, &neg, None, &filt, enlarger_intensity(1.0), secs);
        develop_rgb(latent[0], [0.0; 3], &color_params(dev, 0.0))
    }

    fn grey_suggestion() -> (Filtration, f32) {
        let t = negative_transmittance_rgb([0.18; 3]);
        let f = suggest_filtration(t);
        (f, recommended_secs_rgb(t, &f, 1.0))
    }

    #[test]
    fn suggestion_for_neutral_grey_is_typical() {
        let (f, secs) = grey_suggestion();
        assert!(f.c < 1.0, "cyan : {}", f.c);
        assert!((f.m - 40.0).abs() < 2.0, "magenta : {}", f.m);
        assert!((f.y - 54.0).abs() < 2.0, "jaune : {}", f.y);
        assert!((secs - 19.4).abs() < 1.5, "pose : {secs}");
    }

    #[test]
    fn suggested_filtration_gives_a_neutral_print() {
        let (f, secs) = grey_suggestion();
        let o = print_of(0.18, f, secs, 120.0);
        let (max, min) = (o[0].max(o[1]).max(o[2]), o[0].min(o[1]).min(o[2]));
        assert!((max - min) / max < 0.15, "dominante : {o:?}");
    }

    #[test]
    fn no_filtration_gives_a_strong_cast() {
        let (_, secs) = grey_suggestion();
        let o = print_of(0.18, Filtration::NONE, secs, 120.0);
        assert!(o[0] > 2.0 * o[2], "{o:?}");
    }

    #[test]
    fn more_yellow_filtration_makes_the_print_less_yellow() {
        let (f, secs) = grey_suggestion();
        let base = print_of(0.18, f, secs, 120.0);
        let more = print_of(0.18, Filtration { y: f.y + 20.0, ..f }, secs, 120.0);
        assert!(more[2] > base[2]);
    }

    #[test]
    fn more_magenta_filtration_makes_the_print_less_magenta() {
        let (f, secs) = grey_suggestion();
        let base = print_of(0.18, f, secs, 120.0);
        let more = print_of(0.18, Filtration { m: f.m + 20.0, ..f }, secs, 120.0);
        assert!(more[1] > base[1]);
    }

    #[test]
    fn overdevelopment_drifts_the_colors() {
        let (f, secs) = grey_suggestion();
        let spread = |dev: f32| {
            let o = print_of(0.18, f, secs, dev);
            (o[0].max(o[1]).max(o[2]) - o[0].min(o[1]).min(o[2])) / o[0].max(o[1]).max(o[2])
        };
        assert!(spread(180.0) > spread(120.0));
    }

    #[test]
    fn neutral_pixels_resist_a_dominant_subject() {
        // moitié herbe verte, moitié gris neutre
        let mut scene = Vec::new();
        for i in 0..1000 {
            scene.push(if i % 2 == 0 { [0.1, 0.4, 0.1] } else { [0.18, 0.18, 0.18] });
        }
        let neg: Vec<[f32; 3]> = scene.iter().map(|s| negative_transmittance_rgb(*s)).collect();
        let all = suggest_filtration(geometric_mean_rgb(&neg));
        let neutral = suggest_filtration(neutral_geometric_mean_rgb(&scene, &neg).unwrap());
        let (grey_f, _) = grey_suggestion();
        assert!((neutral.m - grey_f.m).abs() < 2.0, "{neutral:?}");
        assert!((neutral.y - grey_f.y).abs() < 2.0, "{neutral:?}");
        assert!((all.m - neutral.m).abs() > 10.0, "{all:?} / {neutral:?}");
    }

    #[test]
    fn no_neutral_pixels_gives_none() {
        let scene = vec![[0.1, 0.5, 0.1]; 100];
        let neg: Vec<[f32; 3]> = scene.iter().map(|s| negative_transmittance_rgb(*s)).collect();
        assert!(neutral_geometric_mean_rgb(&scene, &neg).is_none());
    }

    #[test]
    fn faithful_exposure_matches_scene_brightness() {
        let scene = vec![[0.18_f32; 3]; 200];
        let neg: Vec<[f32; 3]> = scene.iter().map(|s| negative_transmittance_rgb(*s)).collect();
        let f = suggest_filtration(negative_transmittance_rgb([0.18; 3]));
        let secs = faithful_secs_rgb(&scene, &neg, &f);
        let o = print_of(0.18, f, secs, 120.0);
        let y = 0.2126 * o[0] + 0.7152 * o[1] + 0.0722 * o[2];
        assert!((y - 0.18).abs() < 0.01, "luminance {y} à {secs} s");
    }

    #[test]
    fn faithful_exposure_keeps_dark_scenes_dark() {
        let dark = vec![[0.03_f32; 3]; 200];
        let f = suggest_filtration(negative_transmittance_rgb([0.18; 3]));
        let nd: Vec<[f32; 3]> = dark.iter().map(|s| negative_transmittance_rgb(*s)).collect();
        let t_faithful = faithful_secs_rgb(&dark, &nd, &f);
        // pose « au gris moyen » du même négatif mince : elle éclaircirait la scène à outrance.
        // Le papier est positif (plus de pose = plus sombre) : la pose fidèle doit être plus LONGUE.
        let t_grey = recommended_secs_rgb(nd[0], &f, 1.0);
        assert!(t_faithful > t_grey, "{t_faithful} / {t_grey}");
    }

    #[test]
    fn red_safelight_does_not_fog_the_blue_layer() {
        let f = ambient_fog_rgb(0.0, 1000.0);
        assert!(f[0] > 0.0);
        assert!(f[1] < f[0]);
        assert_eq!(f[2], 0.0);
    }

    #[test]
    fn white_light_fogs_the_blue_layer_most() {
        let f = ambient_fog_rgb(1.0, 0.0);
        assert!(f[2] > f[1] && f[1] > f[0], "{f:?}");
    }

    #[test]
    fn filtration_is_clamped() {
        let t = Filtration { c: 500.0, m: -10.0, y: 100.0 }.transmittance();
        assert!((t[0] - 10f32.powf(-2.0)).abs() < 1e-6);
        assert!((t[1] - 1.0).abs() < 1e-6);
    }
}
