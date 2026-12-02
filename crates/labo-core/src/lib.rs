//! Logique métier du labo photo : aucune dépendance graphique.
//! Principe : horloge murale. Tout état visuel est une FONCTION des horodatages.

pub mod print;
pub mod project;
pub mod settings;
pub mod time;

pub use print::{Bath, Print, PrintState, Surface};
pub use project::{Mode, Project};
pub use settings::{ClosePolicy, Settings};
pub use time::UnixMillis;
