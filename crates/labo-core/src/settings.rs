use serde::{Deserialize, Serialize};

/// Que faire des épreuves en bac quand l'application se ferme ?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClosePolicy {
    /// Le bain continue : à la réouverture, l'épreuve a trop baigné.
    Strict,
    /// L'épreuve est retirée à la fermeture, temps figé.
    Tolerant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub close_policy: ClosePolicy,
    /// Délai avant que le fichier de l'épreuve soit récupérable sur disque.
    pub drying_secs: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            close_policy: ClosePolicy::Strict, // défaut choisi : option A
            drying_secs: 2 * 3600,             // 2 h ; réglable (ex. 10 min pour tester)
        }
    }
}
