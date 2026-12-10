use crate::time::UnixMillis;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bath {
    Developer,
    Stop,
    Fixer,
}

/// Cycle de vie d'une épreuve. Chaque état porte ses horodatages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PrintState {
    InBox,
    Out { since: UnixMillis },
    /// Exposition terminée ; `exposure_id` référence la texture d'image latente.
    Exposed { exposure_id: u64 },
    /// `frozen_secs` : Some(..) si le bain a été figé (mode tolérant).
    InBath { bath: Bath, since: UnixMillis, frozen_secs: Option<f32> },
    Drying { hung_at: UnixMillis },
    /// Épreuve sèche, décrochée du fil : prête à être manipulée et exportée.
    Finished,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Print {
    pub id: u64,
    pub state: PrintState,
    /// Secondes cumulées passées dans chaque bain (rempli à la sortie du bac).
    pub developer_secs: f32,
    pub stop_secs: f32,
    pub fixer_secs: f32,
    /// Détérioration due au fixage incomplet (0.0 à 1.0).
    #[serde(default)]
    pub fixing_damage: f32,
    /// Secondes passées en lumière blanche / rouge alors que l'épreuve était sensible.
    #[serde(default)]
    pub white_secs: f32,
    #[serde(default)]
    pub red_secs: f32,
    /// Secondes « gagnées » par l'agitation dans le bain en cours.
    #[serde(default)]
    pub bath_bonus_secs: f32,
    /// Temps réel (sans bonus d'agitation) déjà passé dans chaque bac [révélateur, arrêt, fixateur] :
    /// l'affichage reprend là où il en était quand on replonge une épreuve sortie trop tôt.
    #[serde(default)]
    pub real_secs: [f32; 3],
    /// Épreuve rangée dans la boîte de la table (plus de feuille visible, on la retrouve en ouvrant la boîte).
    #[serde(default)]
    pub stored: bool,
    /// Format de la feuille en cm [largeur, hauteur].
    #[serde(default = "default_size_cm")]
    pub size_cm: [f32; 2],
    #[serde(default)]
    pub surface: Surface,
}

/// Surface du papier photographique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Surface {
    #[default]
    Glossy, // brillant
    Pearl,  // perlé
    Matte,  // mat
    Linen,  // gaufré (trame de toile en relief)
    Grain,  // granuleux
}

impl Surface {
pub fn name(self, english: bool) -> &'static str {
    match (self, english) {
        (Surface::Glossy, false) => "BRILLANT",
        (Surface::Pearl, false) => "PERLE",
        (Surface::Matte, false) => "MAT",
        (Surface::Linen, false) => "GAUFRE",
        (Surface::Grain, false) => "GRANULEUX",

        (Surface::Glossy, true) => "GLOSSY",
        (Surface::Pearl, true) => "PEARL",
        (Surface::Matte, true) => "MATTE",
        (Surface::Linen, true) => "LINEN",
        (Surface::Grain, true) => "GRAIN",
    }
}

    pub fn next(self) -> Self {
        match self {
            Surface::Glossy => Surface::Pearl,
            Surface::Pearl => Surface::Matte,
            Surface::Matte => Surface::Linen,
            Surface::Linen => Surface::Grain,
            Surface::Grain => Surface::Glossy,
        }
    }

    /// Part de la densité maximale atteinte : un papier mat a des noirs moins profonds.
    pub fn dmax_factor(self) -> f32 {
        match self {
            Surface::Glossy => 1.0,
            Surface::Pearl => 0.95,
            Surface::Matte => 0.78,
            Surface::Linen => 0.88,
            Surface::Grain => 0.85,
        }
    }

    /// Intensité du reflet brillant (0 = aucun).
    pub fn gloss(self) -> f32 {
        match self {
            Surface::Glossy => 0.30,
            Surface::Pearl => 0.14,
            Surface::Matte => 0.0,
            Surface::Linen => 0.05,
            Surface::Grain => 0.04,
        }
    }
}

fn default_size_cm() -> [f32; 2] {
    [15.0, 20.0] // anciennes sauvegardes : feuille 3:4
}

fn bath_index(b: Bath) -> usize {
    match b {
        Bath::Developer => 0,
        Bath::Stop => 1,
        Bath::Fixer => 2,
    }
}

/// Gain maximal de vitesse quand on agite à fond (0.3 = +30 %).
pub const AGITATION_MAX_BONUS: f32 = 0.3;

/// Temps de fixage cumulé à partir duquel l'épreuve ne craint plus la lumière.
pub const FIXER_SECS_REQUIRED: f32 = 180.0;

impl Print {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            state: PrintState::InBox,
            developer_secs: 0.0,
            stop_secs: 0.0,
            fixer_secs: 0.0,
            fixing_damage: 0.0,
            white_secs: 0.0,
            red_secs: 0.0,
            bath_bonus_secs: 0.0,
            real_secs: [0.0; 3],
            stored: false,
            size_cm: [13.0, 18.0],
            surface: Surface::Glossy,
        }
    }
    /// Plonge l'épreuve exposée dans un bac.
    pub fn enter_bath(&mut self, bath: Bath, now: UnixMillis) {
        self.bath_bonus_secs = 0.0;
        self.state = PrintState::InBath { bath, since: now, frozen_secs: None };
    }

    /// Secondes passées dans le bain courant (figées ou calculées).
    pub fn bath_secs(&self, now: UnixMillis) -> f32 {
        match &self.state {
            PrintState::InBath { since, frozen_secs, .. } => {
                frozen_secs.unwrap_or_else(|| since.secs_until(now))
            }
            _ => 0.0,
        }
    }

    /// Temps affiché sur le chronomètre : cumul des passages dans ce bac + passage en cours.
    pub fn displayed_bath_secs(&self, now: UnixMillis) -> f32 {
        match &self.state {
            PrintState::InBath { bath, .. } => self.real_secs[bath_index(*bath)] + self.bath_secs(now),
            _ => 0.0,
        }
    }

    /// Temps de bain « efficace » : temps réel + gain dû à l'agitation.
    pub fn effective_bath_secs(&self, now: UnixMillis) -> f32 {
        self.bath_secs(now) + self.bath_bonus_secs
    }

    /// Agite le bain pendant `dt` secondes avec une intensité de 0 à 1.
    pub fn agitate(&mut self, dt: f32, intensity: f32) {
        if matches!(self.state, PrintState::InBath { .. }) {
            self.bath_bonus_secs += dt * AGITATION_MAX_BONUS * intensity.clamp(0.0, 1.0);
        }
    }

    /// Sort du bac, cumule le temps dans le bon compteur.
    pub fn leave_bath(&mut self, now: UnixMillis) {
        if let PrintState::InBath { bath, .. } = self.state.clone() {
            let secs = self.effective_bath_secs(now);
            self.real_secs[bath_index(bath)] += self.bath_secs(now);
            self.bath_bonus_secs = 0.0;
            match bath {
                Bath::Developer => self.developer_secs += secs,
                Bath::Stop => self.stop_secs += secs,
                Bath::Fixer => self.fixer_secs += secs,
            }
            // Un papier sorti du fixateur peut être mis à sécher ; sinon il reste « exposé ».
            self.state = PrintState::Exposed { exposure_id: self.id };
        }
    }


    /// Sensibilité résiduelle à la lumière : 1.0 = totalement sensible,
    /// 0.0 = fixage complet.
    pub fn light_sensitivity(&self, now: UnixMillis) -> f32 {
        match &self.state {
            PrintState::InBox | PrintState::Drying { .. } | PrintState::Finished => 0.0,
            PrintState::InBath { bath: Bath::Fixer, .. } => {
                let elapsed = self.fixer_secs + self.effective_bath_secs(now);
                (1.0 - elapsed / FIXER_SECS_REQUIRED).clamp(0.0, 1.0)
            }
            _ => (1.0 - self.fixer_secs / FIXER_SECS_REQUIRED).clamp(0.0, 1.0),
        }
    }

    /// Le papier craint-il encore la lumière ?
    pub fn light_sensitive(&self, now: UnixMillis) -> bool {
        self.light_sensitivity(now) > 0.0
    }

    pub fn hang(&mut self, now: UnixMillis) {
        // Potentiel de détérioration proportionnel au fixage manquant.
        self.fixing_damage =
            (1.0 - self.fixer_secs / FIXER_SECS_REQUIRED).clamp(0.0, 1.0);

        self.state = PrintState::Drying { hung_at: now };
    }

    /// Détérioration acquise pendant le séchage (0.0 à 1.0).
    pub fn fixing_damage_at(&self, now: UnixMillis, drying_secs: u64) -> f32 {
        let progress = match &self.state {
            PrintState::Drying { hung_at } => {
                (hung_at.secs_until(now) / drying_secs.max(1) as f32)
                    .clamp(0.0, 1.0)
            }
            _ => 1.0,
        };

        self.fixing_damage * progress
    }

    /// Humidité : 1.0 = trempé, 0.0 = sec. Sert à l'aspect visuel (sombre/brillant).
    pub fn wetness(&self, now: UnixMillis, drying_secs: u64) -> f32 {
        match &self.state {
            PrintState::Finished => 0.0,
            PrintState::Drying { hung_at } => {
                (1.0 - hung_at.secs_until(now) / drying_secs.max(1) as f32).clamp(0.0, 1.0)
            }
            _ => 1.0,
        }
    }

    /// Instant à partir duquel le fichier est récupérable.
    pub fn export_available_at(&self, drying_secs: u64) -> Option<UnixMillis> {
        match &self.state {
            PrintState::Drying { hung_at } => Some(hung_at.plus_secs(drying_secs)),
            _ => None,
        }
    }

    /// On peut TOUJOURS regarder l'épreuve ; seul l'export est verrouillé.
    pub fn can_export(&self, now: UnixMillis, drying_secs: u64) -> bool {
        if matches!(self.state, PrintState::Finished) {
            return true;
        }
        self.export_available_at(drying_secs).map_or(false, |t| now >= t)
    }

    /// Décroche l'épreuve du fil, uniquement si elle est sèche.
    /// Err(secondes restantes) si elle est encore humide.
    pub fn take_down(&mut self, now: UnixMillis, drying_secs: u64) -> Result<(), f32> {
        if !matches!(self.state, PrintState::Drying { .. }) {
            return Err(0.0);
        }

        if !self.can_export(now, drying_secs) {
            return Err(self.export_remaining_secs(now, drying_secs).unwrap_or(0.0));
        }

        // La détérioration acquise devient définitive.
        self.fixing_damage = self.fixing_damage_at(now, drying_secs);
        self.state = PrintState::Finished;

        Ok(())
    }

    /// Secondes restantes avant export (None si pas en séchage).
    pub fn export_remaining_secs(&self, now: UnixMillis, drying_secs: u64) -> Option<f32> {
        self.export_available_at(drying_secs).map(|t| now.secs_until(t).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_locked_until_dry() {
        let t0 = UnixMillis(0);
        let mut p = Print::new(1);
        p.hang(t0);
        assert!(!p.can_export(t0.plus_secs(599), 600));
        assert!(p.can_export(t0.plus_secs(600), 600));
        assert!((p.wetness(t0.plus_secs(300), 600) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn light_sensitivity_rules() {
        let now = UnixMillis(0);
        let mut p = Print::new(1);
        assert!(!p.light_sensitive(now)); // dans la boîte
        p.state = PrintState::Out { since: now };
        assert!(p.light_sensitive(now));
        p.fixer_secs = 200.0;
        p.state = PrintState::Exposed { exposure_id: 1 };
        assert!(!p.light_sensitive(now)); // fixé
    }

    #[test]
    fn agitation_speeds_up_the_bath() {
        let t0 = UnixMillis(0);
        let mut calm = Print::new(1);
        calm.enter_bath(Bath::Developer, t0);
        let mut shaken = Print::new(2);
        shaken.enter_bath(Bath::Developer, t0);
        for _ in 0..100 {
            shaken.agitate(0.1, 1.0); // 10 s d'agitation à fond
        }
        let now = t0.plus_secs(10);
        assert!(shaken.effective_bath_secs(now) > calm.effective_bath_secs(now));
        assert!((shaken.effective_bath_secs(now) - 13.0).abs() < 0.01);
        shaken.leave_bath(now);
        assert!((shaken.developer_secs - 13.0).abs() < 0.01);
        assert_eq!(shaken.bath_bonus_secs, 0.0);
    }

    #[test]
    fn take_down_only_when_dry() {
        let t0 = UnixMillis(0);
        let mut p = Print::new(1);
        p.hang(t0);
        assert!(p.take_down(t0.plus_secs(10), 60).is_err());
        assert!(p.take_down(t0.plus_secs(60), 60).is_ok());
        assert_eq!(p.wetness(t0.plus_secs(60), 60), 0.0);
        assert!(p.can_export(t0.plus_secs(60), 60));
        assert!(!p.light_sensitive(t0));
    }

    #[test]
    fn matte_paper_has_less_deep_blacks_than_glossy() {
        assert!(Surface::Matte.dmax_factor() < Surface::Glossy.dmax_factor());
        assert_eq!(Surface::Grain.next().next(), Surface::Pearl);
    }

    #[test]
    fn redip_resumes_the_counter() {
        let t0 = UnixMillis(0);
        let mut p = Print::new(1);
        p.enter_bath(Bath::Developer, t0);
        p.leave_bath(t0.plus_secs(30));
        assert!((p.developer_secs - 30.0).abs() < 0.01);
        p.enter_bath(Bath::Developer, t0.plus_secs(100));
        assert!((p.displayed_bath_secs(t0.plus_secs(100)) - 30.0).abs() < 0.01);
        assert!((p.displayed_bath_secs(t0.plus_secs(150)) - 80.0).abs() < 0.01);
        // un autre bac repart de zéro
        p.leave_bath(t0.plus_secs(150));
        p.enter_bath(Bath::Stop, t0.plus_secs(160));
        assert!(p.displayed_bath_secs(t0.plus_secs(165)) < 5.1);
    }

    #[test]
    fn frozen_bath_ignores_wall_clock() {
        let t0 = UnixMillis(0);
        let mut p = Print::new(1);
        p.enter_bath(Bath::Developer, t0);
        if let PrintState::InBath { frozen_secs, .. } = &mut p.state {
            *frozen_secs = Some(90.0);
        }
        assert_eq!(p.bath_secs(t0.plus_secs(86_400)), 90.0);
    }


    #[test]
    fn residual_light_sensitivity_decreases_with_fixing() {
        let now = UnixMillis(0);
        let mut p = Print::new(2);
        p.state = PrintState::Exposed { exposure_id: 2 };

        // Avant fixage : sensibilité totale.
        assert!((p.light_sensitivity(now) - 1.0).abs() < 1e-4);

        // Après 90 secondes : 50 %.
        p.fixer_secs = 90.0;
        assert!((p.light_sensitivity(now) - 0.5).abs() < 1e-4);

        // Après 175 secondes : environ 2,78 %.
        p.fixer_secs = 175.0;
        assert!((p.light_sensitivity(now) - (5.0 / 180.0)).abs() < 1e-4);

        // Après 180 secondes : sensibilité nulle.
        p.fixer_secs = 180.0;
        assert_eq!(p.light_sensitivity(now), 0.0);
        assert!(!p.light_sensitive(now));

        // Le temps du bain en cours est également pris en compte.
        p.fixer_secs = 90.0;
        p.enter_bath(Bath::Fixer, now);
        assert!((p.light_sensitivity(now.plus_secs(45)) - 0.25).abs() < 1e-4);

        // Fixage terminé dans le bain : aucune sensibilité résiduelle.
        assert_eq!(p.light_sensitivity(now.plus_secs(90)), 0.0);
    }

}
