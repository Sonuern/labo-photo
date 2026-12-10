//! Labo photo — étape 3 : négatifs chargés + agrandisseur (zone 2).
//!
//! Lancer :  cargo run -p labo-app   (le menu propose de créer ou reprendre un projet ;
//!           les images JPG/PNG du dossier courant sont proposées, 6 au maximum)
//!
//! Touches : 1-4 changent de zone · L change la lumière (ou clic sur l'interrupteur)
//! Souris  : boîte de papier = prendre une feuille (elle reste en main) ;
//!           un 2e clic la dépose (chevalet, bac, fil). Flèches sur les bords = changer de zone.
//!           Cartons (zone 2) : maintenir le bouton enfoncé pour les déplacer.
//!           Espace = lancer l'exposition (mains libres).
//!           Bacs : maintenir le clic DROIT et secouer la souris = agiter (+30 % max).
//!           Cartons : molette = opacité, T = texture (uni, grain, trame), M = mouvement.
//!           Volet (zone 2) : clic = bandes d'essai / balayage ; molette = nombre de bandes.
//!           A = applique la pose conseillée (et la filtration en mode couleur).
//!           Mode couleur : molettes cyan / magenta / jaune (molette de souris, pas de 5).
//!           Clic DROIT sur une épreuve sèche accrochée = la décrocher (et l'exporter).
//! Agrandisseur : molette de la souris sur un bouton, ou flèches du clavier
//!           (haut/bas = temps d'exposition, gauche/droite = taille)
//!           clic sur le gros bouton = lancer l'exposition.

mod font;
mod help;
mod look;
mod persist;
mod preferences;

use bevy::asset::RenderAssetUsages;
use bevy::input::mouse::AccumulatedMouseScroll;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::PrimaryWindow;
use labo_core::project::Light;
use labo_core::print::FIXER_SECS_REQUIRED;
use labo_core::{Bath, ClosePolicy, Mode, Print, PrintState, Project, Settings, Surface, UnixMillis};
use persist::{CartonSave, LatentDisk, LatentMeta, SaveFile, SheetSave, SAVE_VERSION};
use labo_render::color::{
    ambient_fog_rgb, color_params, develop_rgb, expose_rgb, geometric_mean_rgb, negative_transmittance_rgb,
    neutral_geometric_mean_rgb, faithful_secs_rgb, suggest_filtration, Filtration, PAPER_SPEED,
};
use labo_render::develop::{reflectance, DevelopParams, LOG_E0};
use labo_render::exposure::{
    enlarger_intensity, expose, negative_transmittance, RED_LIGHT_E_PER_SEC, WHITE_LIGHT_E_PER_SEC,
};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::PathBuf;

const ZONE_SPACING: f32 = 1400.0;
const MENU_X: f32 = -2800.0; // le menu est une « zone » à gauche du labo
const ZONE_SIZE: Vec2 = Vec2::new(1280.0, 720.0);
/// Échelle d'affichage : unités d'écran par centimètre de papier.
const UNITS_PER_CM: f32 = 7.0;
/// Hauteur de l'image projetée à ×1,00 : 18 cm.
const PROJ_H1: f32 = 18.0 * UNITS_PER_CM;
/// Marge blanche laissée par les lames du chevalet (unités d'écran).
const BLADES_MARGIN: f32 = 5.0;
/// Côté long de la grille de l'image latente (le papier fixe le reste).
const GRID_LONG: u32 = 320;
/// Anciennes sauvegardes : feuille de 150 × 200 unités.
const LEGACY_PAPER: Vec2 = Vec2::new(150.0, 200.0);
/// Formats standards (cm), en portrait.
const FORMATS: [(f32, f32); 9] = [
    (9.0, 13.0),
    (10.0, 15.0),
    (13.0, 13.0),
    (13.0, 18.0),
    (15.0, 21.0),
    (18.0, 24.0),
    (20.0, 25.0),
    (20.0, 30.0),
    (24.0, 30.0),
];

/// Dimensions d'une feuille à l'écran.
fn paper_units(p: &Print) -> Vec2 {
    Vec2::new(p.size_cm[0], p.size_cm[1]) * UNITS_PER_CM
}

/// Grille de l'image latente pour un papier de cette taille (écran).
fn grid_for(size: Vec2) -> (u32, u32) {
    if size.y >= size.x {
        (((GRID_LONG as f32 * size.x / size.y).round() as u32).max(8), GRID_LONG)
    } else {
        (GRID_LONG, ((GRID_LONG as f32 * size.y / size.x).round() as u32).max(8))
    }
}
const FRAME_COUNT: usize = 6;
const NEG_WIDTH: u32 = 256; // résolution de simulation (largeur)
const EXPORT_MAX_W: u32 = 3000; // largeur maximale de l'export

const EASEL_CENTER: Vec2 = Vec2::new(ZONE_SPACING, -120.0);
const EASEL_HALF: Vec2 = Vec2::new(190.0, 150.0);

// Table (zone 1) : corbeille et boîte de rangement
const TRASH_CENTER: Vec2 = Vec2::new(500.0, -200.0);
const TRASH_HALF: Vec2 = Vec2::new(70.0, 85.0);
const BOX_CENTER: Vec2 = Vec2::new(290.0, -215.0);
const BOX_HALF: Vec2 = Vec2::new(100.0, 70.0);

// Paillasse (zone 3) et fil à linge (zone 4)
const TRAY_Y: f32 = -80.0;
const TRAY_HALF: Vec2 = Vec2::new(160.0, 110.0);
const WIRE_CENTER: Vec2 = Vec2::new(3.0 * ZONE_SPACING, 200.0);
const WIRE_HALF: Vec2 = Vec2::new(500.0, 130.0);

fn tray_x(b: Bath) -> f32 {
    2.0 * ZONE_SPACING
        + match b {
            Bath::Developer => -420.0,
            Bath::Stop => 0.0,
            Bath::Fixer => 420.0,
        }
}

/// Écart horizontal entre deux feuilles dans un bac (3 emplacements).
const SLOT_DX: f32 = 70.0;

fn slot_x(b: Bath, k: usize) -> f32 {
    tray_x(b) + (k as f32 - 1.0) * SLOT_DX
}

fn tray_at(p: Vec2) -> Option<Bath> {
    [Bath::Developer, Bath::Stop, Bath::Fixer]
        .into_iter()
        .find(|b| inside(p, Vec2::new(tray_x(*b), TRAY_Y), TRAY_HALF))
}

// ---------- Données ----------

struct NegativeData {
    w: u32,
    h: u32,
    trans: Vec<f32>,         // transmittance par pixel (noir et blanc)
    trans_rgb: Vec<[f32; 3]>, // transmittance par pixel et par canal (couleur)
    preview: Handle<Image>,
    path: String,
    info: NegInfo,
}

/// Qualité du négatif, mesurée sur sa transmittance.
#[derive(Clone, Copy)]
struct NegInfo {
    t_geo: f32,     // transmittance moyenne géométrique (pose « moyenne »)
    range_log: f32, // étendue en log10 entre le 5e et le 95e centile
    #[allow(dead_code)]
    t_geo_rgb: [f32; 3], // moyenne géométrique par canal (couleur)
    sug_filt: Filtration, // filtration conseillée (équilibre sur les pixels neutres)
    secs_color_1: f32,    // pose couleur à grandissement 1.0 (luminosité fidèle)
}

const T_NOMINAL: f32 = 0.0447; // négatif normal : gris moyen (18 %)

impl NegInfo {
    fn density_name(&self, language: preferences::Language) -> &'static str {
        let r = self.t_geo / T_NOMINAL;
        match language {
            preferences::Language::French => {
                if r < 0.55 {
                    "DENSE"
                } else if r > 1.8 {
                    "MINCE"
                } else {
                    "NORMAL"
                }
            }
            preferences::Language::English => {
                if r < 0.55 {
                    "DENSE"
                } else if r > 1.8 {
                    "THIN"
                } else {
                    "NORMAL"
                }
            }
        }
    }

    fn contrast_name(&self, language: preferences::Language) -> &'static str {
        match language {
            preferences::Language::French => {
                if self.range_log < 0.8 {
                    "FAIBLE"
                } else if self.range_log > 1.3 {
                    "FORT"
                } else {
                    "NORMAL"
                }
            }
            preferences::Language::English => {
                if self.range_log < 0.8 {
                    "LOW"
                } else if self.range_log > 1.3 {
                    "HIGH"
                } else {
                    "NORMAL"
                }
            }
        }
    }
}

fn analyze_negative(
    trans: &[f32],
    trans_rgb: &[[f32; 3]],
    scene: &[[f32; 3]],
    neutral: Option<[f32; 3]>,
) -> NegInfo {
    let n = trans.len().max(1);
    let mean_ln = trans.iter().map(|t| t.max(1e-6).ln()).sum::<f32>() / n as f32;
    let mut sorted: Vec<f32> = trans.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p5 = sorted[n * 5 / 100];
    let p95 = sorted[(n * 95 / 100).min(n - 1)];
    let t_geo_rgb = geometric_mean_rgb(trans_rgb);
    // Sans pixels neutres, on part de la filtration d'un gris neutre (photo déjà équilibrée) :
    // la moyenne d'une image dominée par une couleur (robe rouge, herbe...) tromperait l'analyse.
    let standard = negative_transmittance_rgb([0.18; 3]);
    let sug_filt = suggest_filtration(neutral.unwrap_or(standard));
    let secs_color_1 = faithful_secs_rgb(scene, trans_rgb, &sug_filt);
    NegInfo {
        t_geo: mean_ln.exp(),
        range_log: (p95.max(1e-6) / p5.max(1e-6)).log10(),
        t_geo_rgb,
        sug_filt,
        secs_color_1,
    }
}

/// Pose qui place la densité « moyenne » du négatif au milieu de la courbe du papier.
fn recommended_secs(info: &NegInfo, scale: f32) -> f32 {
    10f32.powf(LOG_E0) / (info.t_geo * enlarger_intensity(scale))
}

/// Pose conseillée en couleur, avec la filtration conseillée.
fn recommended_secs_color(info: &NegInfo, scale: f32) -> f32 {
    // E ∝ t / grandissement² : à luminosité égale, la pose suit le carré du grandissement
    info.secs_color_1 * scale * scale
}

#[derive(Resource, Default)]
struct Negatives(Vec<Option<NegativeData>>);

struct Latent {
    w: u32,
    h: u32,
    data: Vec<f32>,   // exposition cumulée (basse résolution, pour l'affichage)
    rgb: Vec<[f32; 3]>, // idem par couche (mode couleur ; vide en noir et blanc)
    doses: Vec<Dose>, // une carte de dose par exposition (pour l'export haute résolution)
}

/// Dose de lumière reçue pendant UNE exposition : somme de intensité × masque × dt.
/// E_pleine_résolution = transmittance_négatif_pleine_résolution × dose (agrandie).
struct Dose {
    frame: usize,
    scale: f32, // grandissement de cette exposition (taille de l'image projetée sur le papier)
    data: Vec<f32>,
    filt: Option<[f32; 3]>, // filtration C/M/J utilisée (couleur)
}

#[derive(Resource, Default)]
struct Latents(HashMap<u64, Latent>);

struct Exposing {
    print_id: u64,
    frame: usize,
    elapsed: f32,
    filt: Filtration, // filtration figée au lancement
    scale: f32,       // grandissement figé au lancement
}

#[derive(Resource)]
struct Enlarger {
    scale: f32,
    secs: f32,
    filt: Filtration,
    running: Option<Exposing>,
}

#[derive(Resource, Default)]
struct Requests {
    autopose: bool, // régler pose et filtration sur les valeurs conseillées (couleur)
    shutter: bool,
    menu: Option<MenuBtn>,
    start: bool,
    goto: Option<usize>,
    carton: Option<Entity>,
    discard: Option<Entity>,  // feuille déposée dans la corbeille
    store: Option<Entity>,    // feuille déposée dans la boîte de rangement
    open_gallery: bool,       // clic sur la boîte
    gallery_open: bool,       // la boîte est ouverte (plein écran)
    retired: Vec<(u64, usize)>, // épreuves jetées : fichiers à supprimer après la prochaine sauvegarde
    paper: PaperChoice,        // format, sens et surface de la prochaine feuille
    home: bool,                // clic sur « MENU » : retour à l'accueil
    home_pending: bool,        // sauvegarde demandée avant le retour à l'accueil
    save_now: bool,            // sauvegarde immédiate
    open_import: bool,         // clic sur « + CARTON PERSO »
    import_open: bool,         // fenêtre d'import ouverte
    pending_customs: Vec<persist::CartonSave>, // cartons importés à recréer à la reprise
    open_help: bool,           // clic sur « MODE D'EMPLOI »
    help_open: bool,           // mode d'emploi affiché
}

#[derive(Resource, Default)]
struct Easel(Option<(Entity, u64)>);

#[derive(Resource, Default)]
struct PrintImages(HashMap<u64, Handle<Image>>);

#[derive(Resource)]
struct Cfg(Settings);

/// Sauvegarde lue au démarrage, appliquée par begin_project.
#[derive(Resource)]
struct PendingSave(Option<(SaveFile, Vec<LatentDisk>)>);

#[derive(Resource)]
struct Persist {
    dir: PathBuf,
}

#[derive(Resource)]
struct LabLight(Light);

#[derive(Resource)]
struct Lab(Project);

#[derive(Resource)]
struct CameraTarget {
    zone: usize,
    menu: bool, // true : la caméra reste sur le menu de création de projet
}

#[derive(Resource, Default)]
struct Dragging(Option<Entity>, bool); // (feuille en main, prête à être déposée)

#[derive(Resource, Default)]
struct SelectedFrame(Option<usize>);

// ---------- Composants ----------

#[derive(Component)]
struct LightOverlay;
#[derive(Component)]
struct SwitchLamp;

/// Halo coloré autour du voyant de l'interrupteur de lumière.
#[derive(Component)]
struct SwitchGlow;

/// Levier du sélecteur de lumière (il glisse entre BLANC, ROUGE et ÉTEINT).
#[derive(Component)]
struct LightKnob;
#[derive(Component)]
struct NegFrame(usize);
#[derive(Component)]
struct PaperSheet {
    id: u64,
}
#[derive(Component)]
struct PaperImage {
    id: u64,
}
/// Élément visible seulement en mode couleur (couleur de base RGBA).
#[derive(Component)]
struct ColorOnly([f32; 4]);

#[derive(Component)]
struct Projection;
#[derive(Component)]
struct StartLamp;
#[derive(Component)]
struct KnobSpin(KnobKind);
#[derive(Component)]
struct Carton(CartonShape);

/// Texture du carton : elle fait varier la transmission d'un point à l'autre.
#[derive(Clone, Copy, PartialEq)]
enum CartonTexture {
    Plain, // uni
    Grain, // fibres de papier calque
    Grid,  // trame en damier
}

impl CartonTexture {
    fn next(self) -> Self {
        match self {
            CartonTexture::Plain => CartonTexture::Grain,
            CartonTexture::Grain => CartonTexture::Grid,
            CartonTexture::Grid => CartonTexture::Plain,
        }
    }
    fn name(self, language: preferences::Language) -> &'static str {
        match (self, language) {
            (CartonTexture::Plain, preferences::Language::French) => "UNI  ",
            (CartonTexture::Grain, preferences::Language::French) => "GRAIN",
            (CartonTexture::Grid, preferences::Language::French) => "TRAME",
            (CartonTexture::Plain, preferences::Language::English) => "PLAIN",
            (CartonTexture::Grain, preferences::Language::English) => "GRAIN",
            (CartonTexture::Grid, preferences::Language::English) => "GRID ",
        }
    }    
fn id(self) -> u8 {
        match self {
            CartonTexture::Plain => 0,
            CartonTexture::Grain => 1,
            CartonTexture::Grid => 2,
        }
    }
    fn from_id(i: u8) -> Self {
        match i {
            1 => CartonTexture::Grain,
            2 => CartonTexture::Grid,
            _ => CartonTexture::Plain,
        }
    }
}

/// Mouvement automatique pendant l'exposition (autour de la position du carton).
#[derive(Clone, Copy, PartialEq)]
enum MotionKind {
    Fixed,
    Wiggle, // va-et-vient horizontal
    Orbit,  // petit cercle (la « danse » classique du cache)
}

impl MotionKind {
    fn next(self) -> Self {
        match self {
            MotionKind::Fixed => MotionKind::Wiggle,
            MotionKind::Wiggle => MotionKind::Orbit,
            MotionKind::Orbit => MotionKind::Fixed,
        }
    }
    fn name(self, language: preferences::Language) -> &'static str {
        match (self, language) {
            (MotionKind::Fixed, preferences::Language::French) => "FIXE ",
            (MotionKind::Wiggle, preferences::Language::French) => "VAGUE",
            (MotionKind::Orbit, preferences::Language::French) => "ORBIT",
            (MotionKind::Fixed, preferences::Language::English) => "FIXED",
            (MotionKind::Wiggle, preferences::Language::English) => "WAVE ",
            (MotionKind::Orbit, preferences::Language::English) => "ORBIT",
        }
    }
    fn id(self) -> u8 {
        match self {
            MotionKind::Fixed => 0,
            MotionKind::Wiggle => 1,
            MotionKind::Orbit => 2,
        }
    }
    fn from_id(i: u8) -> Self {
        match i {
            1 => MotionKind::Wiggle,
            2 => MotionKind::Orbit,
            _ => MotionKind::Fixed,
        }
    }
}

/// Décalage actuellement appliqué par l'animation (pour pouvoir le retirer).
#[derive(Component)]
struct MotionState(Vec2);

/// Du carton épais (transmit = 0) au papier calque (transmit ~ 0.5).
#[derive(Component)]
struct CartonStyle {
    transmit: f32,
    texture: CartonTexture,
    motion: MotionKind,
}

/// Volet : grand carton automatique qui découvre l'image de gauche à droite.
#[derive(Clone, Copy, PartialEq)]
enum ShutterMode {
    Off,
    Strip, // bande d'essai : N paliers égaux
    Sweep, // balayage continu : dégradé
}

#[derive(Resource)]
struct Shutter {
    mode: ShutterMode,
    steps: u32,
}

#[derive(Component)]
struct ShutterPanel;

/// Pièce qui monte ou descend avec le grandissement (valeur = hauteur de repos).
#[derive(Component)]
struct EnlargerHead(f32);

#[derive(Component)]
struct EnlargerColumn;

/// Cadre lumineux qui montre où et à quelle taille l'image tombera sur le chevalet.
#[derive(Component)]
struct FrameGuide;

/// Message éphémère affiché quand on tourne une molette (« TEMPS +5 S  = 25 S »).
#[derive(Resource, Default)]
struct Toast {
    text: String,
    until: f32,
}

#[derive(Resource)]
struct InfoLabels {
    l1: Handle<Image>,
    l2: Handle<Image>,
    shutter: Handle<Image>,
    filt: Handle<Image>,
    timer_val: Handle<Image>,
    size_val: Handle<Image>,
    toast: Handle<Image>,
}

#[derive(Resource)]
struct CartonLabels {
    card: Handle<Image>,
    disc: Handle<Image>,
}

/// Agitation en cours : intensité lissée (0..1) et bac concerné.
#[derive(Resource, Default)]
struct Agitation {
    level: f32,
    tray: Option<Bath>,
}

/// Vignettage d'une zone (assombrit les bords ; l'intensité dépend de l'éclairage).
#[derive(Component)]
struct Vignette;

/// Pince à linge d'une feuille (visible seulement quand la feuille sèche sur le fil).
#[derive(Component)]
struct Peg {
    paper_id: u64,
}

/// Élément de la vue « boîte de rangement ».
#[derive(Component)]
struct GalleryItem;

/// Élément de l'afficheur 7 segments collé sous chaque feuille.
#[derive(Component)]
struct TimerPart {
    paper_id: u64,
    kind: PartKind,
    base_y: f32, // ordonnée de repos (relative à la feuille)
}

#[derive(Clone, Copy)]
enum PartKind {
    Plate,
    Seg { slot: usize, seg: u8 },
    Colon,
}

#[derive(Clone, Copy, PartialEq)]
enum CartonShape {
    Disc,         // cache rond
    Card,         // carton rectangulaire
    Custom(usize), // carton importé (masque dans `CustomMasks`)
}

#[derive(Clone, Copy, PartialEq)]
enum KnobKind {
    Size,
    Timer,
    Cyan,
    Magenta,
    Yellow,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum MenuBtn {
    Mode(Mode),
    Close(ClosePolicy),
    Dry(u64),
    Image(usize),
    Start,
    Resume,
    Language(preferences::Language),
    Help,
}

#[derive(Component)]
struct MenuBg(MenuBtn);
#[derive(Component)]
struct MenuElement;

/// Étiquette dont le texte peut changer avec la langue.
#[derive(Component)]
struct LocalizedLabel {
    french: &'static str,
    english: &'static str,
    image: Handle<Image>,
    scale: u32,
    color: [u8; 4],
}

/// Fond sombre associé à une étiquette bilingue.
#[derive(Component)]
struct LocalizedPlate(Entity);

#[derive(Resource)]
struct MenuState {
    mode: Mode,
    policy: ClosePolicy,
    dry_secs: u64,
    selected: Vec<usize>, // indices dans `images`, dans l'ordre de la pellicule
    images: Vec<String>,
    existing: Option<(usize, f32)>, // (épreuves, secondes depuis la sauvegarde)
}

#[derive(Clone, Copy, PartialEq)]
enum StartKind {
    New,
    Resume,
}

#[derive(Resource, Default)]
struct StartRequest(Option<StartKind>);

#[derive(Clone, Copy, PartialEq)]
enum HotspotKind {
    Sheet,
    Switch,
    Frame(usize),
    PaperBox,
    Knob(KnobKind),
    StartButton,
    Carton(CartonShape),
    Nav(usize),
    Menu(MenuBtn),
    Shutter,
    Trash,
    StorageBox,
    GalleryCard(u64),
    PaperFormat,
    PaperSens,
    PaperSurface,
    HomeButton,
    ImportButton,
    ImportRow(usize),
    HelpPrev,
    HelpNext,
    HelpClose,
    LightSet(Light),
}

#[derive(Component)]
struct Hotspot {
    kind: HotspotKind,
    half: Vec2,
}

// ---------- Application ----------

fn main() {
    // Dossier du projet (une sauvegarde par dossier) : LABO_PROJET=autre_dossier
    let dir = PathBuf::from(std::env::var("LABO_PROJET").unwrap_or_else(|_| "labo_projet".to_string()));
    let loaded = match persist::read(&dir) {
        Ok(l) => Some(l),
        Err(e) => {
            if dir.join("projet.json").exists() {
                println!("Sauvegarde illisible ({e}) : elle sera ignorée.");
            }
            None
        }
    };

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Labo Photo".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.05, 0.05, 0.06)))
        .insert_resource(LabLight(Light::White))
        .insert_resource(Lab(Project::new("Nouveau projet", Mode::BlackAndWhite)))
        .insert_resource(Enlarger { scale: 1.0, secs: 20.0, filt: Filtration { c: 0.0, m: 40.0, y: 54.0 }, running: None })
        .insert_resource(Cfg(Settings::default()))
        .insert_resource(preferences::load())
        .init_resource::<StartRequest>()
        .insert_resource(PendingSave(loaded))
        .insert_resource(Persist { dir })
        .init_resource::<PrintImages>()
        .insert_resource(CameraTarget { zone: 0, menu: true })
        .init_resource::<Dragging>()
        .init_resource::<SelectedFrame>()
        .init_resource::<Easel>()
        .init_resource::<Requests>()
        .init_resource::<Agitation>()
        .init_resource::<Toast>()
        .insert_resource(Shutter { mode: ShutterMode::Off, steps: 5 })
        .init_resource::<Latents>()
        .init_resource::<CustomMasks>()
        .init_resource::<Negatives>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                choose_zone,
                cycle_light_key,
                (handle_click, gallery_system, import_system, help_system, drag_paper, archive_system).chain(),
                (menu_actions, menu_rebuild, begin_project).chain(),
                unhang_or_reexport,
                agitate_trays,
                wobble_sheets,
                carton_controls,
                drag_carton,
                wheel_controls,
                accumulate_light,
                (animate_cartons, run_exposure).chain(),
                shutter_controls,
                negative_info,
                move_camera,
                update_overlay,
            ),
        )
        .add_systems(
            Update,
            (
                paper_visual,
                lamp_visual,
                frame_visual,
                projection_visual,
                develop_papers,
                update_timers,
                autosave,
                menu_visual,
                carton_visual,
                carton_labels,
                shutter_visual,
                color_ui_visual,
                filt_label,
                knob_visual,
                start_visual,
            ),
        )
        .add_systems(Update, (enlarger_visual, knob_value_labels, toast_label, peg_visual, vignette_visual))
        .add_systems(Update, (
            go_home,
            spawn_pending_customs,
            paper_labels_system,
            menu_resume_refresh,
            light_knob_visual,
            refresh_localized_labels,
        ))
        .run();
}

// ---------- Chargement des négatifs ----------

fn srgb_to_linear(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn rgba_image(w: u32, h: u32, data: Vec<u8>) -> Image {
    Image::new(
        Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn load_negative(path: &str, images: &mut Assets<Image>, color: bool) -> Option<NegativeData> {
    let dynimg = match ::image::open(path) {
        Ok(i) => i,
        Err(e) => {
            println!("Impossible de charger {path} : {e}");
            return None;
        }
    };
    let luma = dynimg.to_luma8();
    let rgb = dynimg.to_rgb8();
    let h = (luma.height() * NEG_WIDTH / luma.width()).max(1);
    let small = ::image::imageops::resize(&luma, NEG_WIDTH, h, ::image::imageops::FilterType::Triangle);
    let small_rgb = ::image::imageops::resize(&rgb, NEG_WIDTH, h, ::image::imageops::FilterType::Triangle);

    let n = (NEG_WIDTH * h) as usize;
    let mut trans = Vec::with_capacity(n);
    let mut trans_rgb: Vec<[f32; 3]> = Vec::with_capacity(n);
    let mut scene_rgb: Vec<[f32; 3]> = Vec::with_capacity(n);
    let mut rgba = Vec::with_capacity(n * 4);
    for (pl, pc) in small.pixels().zip(small_rgb.pixels()) {
        let v = pl.0[0];
        trans.push(negative_transmittance(srgb_to_linear(v)));
        let l = [srgb_to_linear(pc.0[0]), srgb_to_linear(pc.0[1]), srgb_to_linear(pc.0[2])];
        trans_rgb.push(negative_transmittance_rgb(l));
        scene_rgb.push(l);
        if color {
            // négatif couleur : couleurs inversées, dominante orangée du masque
            rgba.extend_from_slice(&[
                255 - pc.0[0],
                ((255 - pc.0[1]) as f32 * 0.78) as u8,
                ((255 - pc.0[2]) as f32 * 0.50) as u8,
                255,
            ]);
        } else {
            let inv = 255 - v; // aspect du négatif
            rgba.extend_from_slice(&[inv, inv, inv, 255]);
        }
    }
    let preview = images.add(rgba_image(NEG_WIDTH, h, rgba));
    println!("Négatif chargé : {path} ({NEG_WIDTH}x{h})");
    let neutral = neutral_geometric_mean_rgb(&scene_rgb, &trans_rgb);
    let info = analyze_negative(&trans, &trans_rgb, &scene_rgb, neutral);
    Some(NegativeData { w: NEG_WIDTH, h, trans, trans_rgb, preview, path: path.to_string(), info })
}

fn fit(w: u32, h: u32, max: Vec2) -> Vec2 {
    let s = (max.x / w as f32).min(max.y / h as f32);
    Vec2::new(w as f32 * s, h as f32 * s)
}

// ---------- Mise en place de la scène ----------

    fn setup(
        mut commands: Commands,
        mut images: ResMut<Assets<Image>>,
        pending: Res<PendingSave>,
        language: Res<preferences::Language>,
    ) {
    commands.spawn((Camera2d, Transform::from_xyz(MENU_X, 0.0, 0.0)));

    // Négatifs : arguments de la ligne de commande, sinon Chat.jpg
    // Menu de création de projet : images JPG/PNG du dossier courant
    let mut found: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(".") {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            let ok = lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png");
            if ok && !lower.starts_with("epreuve_") && !lower.starts_with("planche") {
                found.push(name);
            }
        }
    }
    found.sort();
    let menu = MenuState {
        mode: Mode::BlackAndWhite,
        policy: pending.0.as_ref().map(|(sf, _)| sf.settings.close_policy).unwrap_or(ClosePolicy::Strict),
        dry_secs: pending.0.as_ref().map(|(sf, _)| sf.settings.drying_secs).unwrap_or(7200),
        selected: if found.is_empty() { vec![] } else { vec![0] },
        images: found,
        existing: pending
            .0
            .as_ref()
            .map(|(sf, _)| (sf.project.prints.len(), sf.saved_at.secs_until(UnixMillis::now()))),
    };
    let (resume_h, when_h) = spawn_menu(&mut commands, &mut images, &menu, *language);
    commands.insert_resource(MenuDyn { resume: resume_h, when: when_h });
    commands.insert_resource(menu);

    // Fonds des 4 zones
    let zones = [
        Color::srgb(0.45, 0.32, 0.20),
        Color::srgb(0.35, 0.38, 0.45),
        Color::srgb(0.22, 0.40, 0.40),
        Color::srgb(0.70, 0.64, 0.50),
    ];
    for i in 0..zones.len() {
        if i >= 2 {
            // Paillasse et fil à linge : mur en plâtre peint
            let base = if i == 2 { [0.46, 0.44, 0.41] } else { [0.52, 0.48, 0.43] };
            let wall = images.add(rgba_image(640, 360, look::plaster(640, 360, base)));
            commands.spawn((
                Sprite { image: wall, custom_size: Some(ZONE_SIZE), ..default() },
                Transform::from_xyz(i as f32 * ZONE_SPACING, 0.0, 0.0),
            ));
        } else {
            commands.spawn((
                Sprite::from_color(Color::srgb(0.08, 0.08, 0.10), ZONE_SIZE),
                Transform::from_xyz(MENU_X, 0.0, 12.0),
                MenuElement,
            ));
        }
    }
    // Vignettage de chaque zone (sous le voile de lumière)
    let vig = images.add(rgba_image(320, 180, look::vignette(320, 180)));

    for i in 0..4usize {
        commands.spawn((
            Sprite {
                image: vig.clone(),
                custom_size: Some(ZONE_SIZE),
                ..default()
            },
            Transform::from_xyz(i as f32 * ZONE_SPACING, 0.0, 9.0),
            Vignette,
        ));
    }

    // Voile de lumière ambiante
    commands.spawn((
        Sprite::from_color(Color::srgba(0.0, 0.0, 0.0, 0.0), Vec2::new(4000.0, 3000.0)),
        Transform::from_xyz(0.0, 0.0, 10.0),
        LightOverlay,
    ));

    // --- Zone 1 : table de travail ---
    let box_size = Vec2::new(240.0, 170.0);
    let en = *language == preferences::Language::English;
    commands.spawn((
        Sprite::from_color(Color::srgb(0.12, 0.12, 0.14), box_size),
        Transform::from_xyz(-400.0, -190.0, 1.0),
        Hotspot { kind: HotspotKind::PaperBox, half: box_size / 2.0 },
    ));

    // Choix du papier de la prochaine feuille (format, sens, surface)
    let mut paper_label_handles: Vec<Handle<Image>> = Vec::new();
    for (k, y) in [(0usize, -50.0_f32), (1, -15.0), (2, 20.0)] {
        let kind = match k {
            0 => HotspotKind::PaperFormat,
            1 => HotspotKind::PaperSens,
            _ => HotspotKind::PaperSurface,
        };
        commands.spawn((
            Sprite::from_color(Color::srgb(0.20, 0.20, 0.25), Vec2::new(290.0, 28.0)),
            Transform::from_xyz(-400.0, y, 1.0),
            Hotspot { kind, half: Vec2::new(145.0, 14.0) },
        ));
        paper_label_handles.push(spawn_dyn_label(&mut commands, &mut images, Vec3::new(-400.0, y, 1.1), 22));
    }
    commands.insert_resource(PaperLabels(paper_label_handles));
    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "PROCHAIN PAPIER (CLIC POUR CHANGER)",
        "NEXT PAPER (CLICK TO CHANGE)",
        Vec3::new(-400.0, 48.0, 1.1),
        2,
        [235, 225, 200, 255],
    );

    // Bouton « MENU » (retour à l'accueil) dans le coin de chaque zone
    for i in 0..4usize {
        let x = i as f32 * ZONE_SPACING - 606.0;
        commands.spawn((
            Sprite::from_color(Color::srgb(0.12, 0.12, 0.15), Vec2::new(56.0, 26.0)),
            Transform::from_xyz(x, 338.0, 12.0),
            Hotspot { kind: HotspotKind::HomeButton, half: Vec2::new(28.0, 13.0) },
        ));
        spawn_localized_label(
            &mut commands,
            &mut images,
            *language,
            "MENU",
            "HOME",
            Vec3::new(x, 338.0, 12.1),
            2,
            [235, 235, 235, 255],
        );
    }

    // Import de cartons personnalisés (zone de l'agrandisseur)
    commands.spawn((
        Sprite::from_color(Color::srgb(0.20, 0.20, 0.25), Vec2::new(200.0, 34.0)),
        Transform::from_xyz(ZONE_SPACING - 470.0, -165.0, 1.0),
        Hotspot { kind: HotspotKind::ImportButton, half: Vec2::new(100.0, 17.0) },
    ));
    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "+ CARTON PERSO",
        "+ CUSTOM MASK",
        Vec3::new(ZONE_SPACING - 470.0, -165.0, 1.1),
        2,
        [235, 235, 235, 255],
    );

    // Corbeille (épreuves ratées : suppression définitive)
    commands.spawn((
        Sprite::from_color(Color::srgb(0.22, 0.24, 0.27), TRASH_HALF * 2.0),
        Transform::from_xyz(TRASH_CENTER.x, TRASH_CENTER.y, 1.0),
        Hotspot { kind: HotspotKind::Trash, half: TRASH_HALF },
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.12, 0.13, 0.15), Vec2::new(TRASH_HALF.x * 2.0 + 14.0, 16.0)),
        Transform::from_xyz(TRASH_CENTER.x, TRASH_CENTER.y + TRASH_HALF.y, 1.1),
    ));
    for k in 0..4 {
        commands.spawn((
            Sprite::from_color(Color::srgb(0.14, 0.15, 0.17), Vec2::new(6.0, TRASH_HALF.y * 1.4)),
            Transform::from_xyz(TRASH_CENTER.x - 42.0 + k as f32 * 28.0, TRASH_CENTER.y - 8.0, 1.1),
        ));
    }
    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "CORBEILLE",
        "TRASH",
        Vec3::new(TRASH_CENTER.x, TRASH_CENTER.y - TRASH_HALF.y - 18.0, 1.2),
        2,
        [235, 225, 200, 255],
    );

    // Album photographique fermé (clic pour l'ouvrir).
    commands.spawn((
        Sprite::from_color(Color::srgb(0.30, 0.20, 0.13), BOX_HALF * 2.0),
        Transform::from_xyz(BOX_CENTER.x, BOX_CENTER.y, 1.0),
        Hotspot { kind: HotspotKind::StorageBox, half: BOX_HALF },
    ));

    // Tranche claire des pages.
    commands.spawn((
        Sprite::from_color(Color::srgb(0.86, 0.81, 0.69), Vec2::new(BOX_HALF.x * 2.0 - 12.0, 12.0)),
        Transform::from_xyz(BOX_CENTER.x + 5.0, BOX_CENTER.y - 8.0, 1.1),
    ));

    // Bande de reliure sur le côté gauche.
    commands.spawn((
        Sprite::from_color(Color::srgb(0.16, 0.10, 0.07), Vec2::new(18.0, BOX_HALF.y * 2.0)),
        Transform::from_xyz(BOX_CENTER.x - BOX_HALF.x + 12.0, BOX_CENTER.y, 1.2),
    ));

    // Plaque de titre sur la couverture.
    commands.spawn((
        Sprite::from_color(Color::srgb(0.72, 0.57, 0.34), Vec2::new(105.0, 34.0)),
        Transform::from_xyz(BOX_CENTER.x + 8.0, BOX_CENTER.y + 12.0, 1.2),
    ));

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "ALBUM PHOTO",
        "PHOTO ALBUM",
        Vec3::new(BOX_CENTER.x + 8.0, BOX_CENTER.y + 7.0, 1.3),
        2,
        [35, 25, 16, 255],
    );

    commands.spawn((
        Sprite::from_color(Color::srgb(0.08, 0.08, 0.08), Vec2::new(900.0, 130.0)),
        Transform::from_xyz(0.0, 250.0, 1.0),
    ));
    let frame_size = Vec2::new(120.0, 90.0);
    for i in 0..FRAME_COUNT {
        let x = -350.0 + i as f32 * 140.0;
        commands.spawn((
            Sprite::from_color(Color::srgb(0.30, 0.30, 0.32), frame_size),
            Transform::from_xyz(x, 250.0, 2.0),
            NegFrame(i),
            Hotspot { kind: HotspotKind::Frame(i), half: frame_size / 2.0 },
        ));
    }

    // Sélecteur de lumière : plaque ivoire, levier à trois positions, voyant et halo
    let (cx, cy) = (540.0_f32, 230.0_f32);
    let plate_tex = images.add(rgba_image(130, 200, look::switch_plate(130, 200)));
    let plate_shadow = images.add(rgba_image(170, 240, look::soft_shadow(170, 240, 14.0, 18.0)));
    commands.spawn((
        Sprite { image: plate_shadow, custom_size: Some(Vec2::new(170.0, 240.0)), ..default() },
        Transform::from_xyz(cx + 6.0, cy - 8.0, 10.9),
    ));
    commands.spawn((
        Sprite { image: plate_tex, custom_size: Some(Vec2::new(130.0, 200.0)), ..default() },
        Transform::from_xyz(cx, cy, 11.0),
        Hotspot { kind: HotspotKind::Switch, half: Vec2::new(65.0, 100.0) },
    ));
    let screw = images.add(rgba_image(24, 24, look::knob(24, [0.78, 0.78, 0.80], [0.58, 0.58, 0.60])));
    for (sx, sy) in [(-50.0_f32, 88.0_f32), (50.0, 88.0), (-50.0, -88.0), (50.0, -88.0)] {
        commands.spawn((
            Sprite { image: screw.clone(), custom_size: Some(Vec2::splat(12.0)), ..default() },
            Transform::from_xyz(cx + sx, cy + sy, 11.1),
        ));
        commands.spawn((
            Sprite::from_color(Color::srgb(0.25, 0.25, 0.27), Vec2::new(9.0, 1.6)),
            Transform::from_xyz(cx + sx, cy + sy, 11.15).with_rotation(Quat::from_rotation_z(0.6)),
        ));
    }
    // voyant et halo
    let glow_tex = images.add(rgba_image(64, 64, look::glow(64)));
    commands.spawn((
        Sprite { image: glow_tex, custom_size: Some(Vec2::splat(90.0)), color: Color::srgba(1.0, 0.95, 0.7, 0.55), ..default() },
        Transform::from_xyz(cx, cy + 75.0, 11.12),
        SwitchGlow,
    ));
    let led_tex = images.add(rgba_image(64, 64, look::dome(64)));
    commands.spawn((
        Sprite { image: led_tex, custom_size: Some(Vec2::splat(26.0)), color: Color::srgb(1.0, 0.97, 0.8), ..default() },
        Transform::from_xyz(cx, cy + 75.0, 11.2),
        SwitchLamp,
    ));
        spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "LUMIERE",
        "LIGHT",
        Vec3::new(cx, cy + 48.0, 11.2),
        2,
        [45, 40, 32, 255],
    );
    // glissière et positions
    commands.spawn((
        Sprite::from_color(Color::srgb(0.12, 0.12, 0.13), Vec2::new(18.0, 122.0)),
        Transform::from_xyz(cx - 32.0, cy - 20.0, 11.1),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.03, 0.03, 0.04), Vec2::new(10.0, 114.0)),
        Transform::from_xyz(cx - 32.0, cy - 20.0, 11.15),
    ));
    let slots = [
        (Light::White, "BLANC", "WHITE", cy + 20.0, [45, 40, 32, 255]),
        (Light::Red, "ROUGE", "RED", cy - 20.0, [150, 30, 30, 255]),
        (Light::Off, "ETEINT", "OFF", cy - 60.0, [45, 40, 32, 255]),
    ];

    for (l, french, english, y, col) in slots {
        spawn_localized_label(
            &mut commands,
            &mut images,
            *language,
            french,
            english,
            Vec3::new(cx + 24.0, y, 11.2),
            2,
            col,
        );

        commands.spawn((
            Transform::from_xyz(cx, y, 11.0),
            Hotspot {
                kind: HotspotKind::LightSet(l),
                half: Vec2::new(62.0, 19.0),
            },
        ));
    }
    let knob_tex = images.add(rgba_image(64, 64, look::dome(64)));
    commands.spawn((
        Sprite { image: knob_tex, custom_size: Some(Vec2::splat(38.0)), color: Color::srgb(0.88, 0.88, 0.92), ..default() },
        Transform::from_xyz(cx - 32.0, cy + 20.0, 11.3),
        LightKnob,
    ));

    // --- Zone 2 : agrandisseur ---
    let zx = ZONE_SPACING;

    // Fond sombre (comme la porte noire de la photo) et plateau de l'agrandisseur
    let dark_wall = images.add(rgba_image(640, 360, look::plaster(640, 360, [0.13, 0.13, 0.14])));
    commands.spawn((
        Sprite { image: dark_wall, custom_size: Some(ZONE_SIZE), ..default() },
        Transform::from_xyz(zx, 0.0, 0.05),
    ));
    // Grand plan de travail en inox brossé, derrière l'agrandisseur et les cartons.
    let worktop = images.add(rgba_image(512, 256, look::steel(512, 256)));
    commands.spawn((
        Sprite {
            image: worktop,
            custom_size: Some(Vec2::new(1280.0, 400.0)),
            color: Color::srgb(0.85, 0.85, 0.88),
            ..default()
        },
        Transform::from_xyz(zx, -160.0, 0.2),
    ));

    // Plateau de l'agrandisseur.
    let board = images.add(rgba_image(512, 256, look::steel(512, 256)));
    commands.spawn((
        Sprite {
            image: board,
            custom_size: Some(Vec2::new(430.0, 370.0)),
            color: Color::srgb(0.90, 0.90, 0.93),
            ..default()
        },
        Transform::from_xyz(zx, -140.0, 0.5),
    ));

    commands.spawn((
        Sprite::from_color(Color::srgb(0.42, 0.42, 0.40), Vec2::new(430.0, 10.0)),
        Transform::from_xyz(zx, -330.0, 0.55),
    ));

    // Colonne graduée (la longueur suit la tête), pied et règle
    commands.spawn((
        Sprite::from_color(Color::srgb(0.50, 0.50, 0.53), Vec2::new(40.0, 530.0)),
        Transform::from_xyz(zx, -35.0, 0.8),
        EnlargerColumn,
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.38, 0.38, 0.41), Vec2::new(76.0, 44.0)),
        Transform::from_xyz(zx, 68.0, 0.9),
    ));
    let ruler = images.add(rgba_image(36, 400, look::ruler(36, 400)));
    commands.spawn((
        Sprite { image: ruler, custom_size: Some(Vec2::new(36.0, 400.0)), ..default() },
        Transform::from_xyz(zx, -95.0, 0.85),
    ));

    // Tête de l'agrandisseur : corps, couvercle, fenêtres de filtration, marque
    commands.spawn((
        Sprite::from_color(Color::srgb(0.62, 0.62, 0.65), Vec2::new(240.0, 180.0)),
        Transform::from_xyz(zx, 230.0, 1.0),
        EnlargerHead(230.0),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.76, 0.76, 0.79), Vec2::new(240.0, 12.0)),
        Transform::from_xyz(zx, 314.0, 1.1),
        EnlargerHead(314.0),
    ));
    for (i, col) in [[0.30_f32, 0.85, 0.95, 1.0], [0.90, 0.30, 0.75, 1.0], [0.95, 0.85, 0.25, 1.0]].into_iter().enumerate() {
        commands.spawn((
            Sprite::from_color(Color::srgba(col[0], col[1], col[2], 0.0), Vec2::new(50.0, 22.0)),
            Transform::from_xyz(zx + (i as f32 - 1.0) * 60.0, 298.0, 1.2),
            ColorOnly(col),
            EnlargerHead(298.0),
        ));
    }
    let (bw, bh, bd) = font::render_text("DURST M805 COLOR", 2, [25, 25, 28, 255]);
    commands.spawn((
        Sprite { image: images.add(rgba_image(bw, bh, bd)), custom_size: Some(Vec2::new(bw as f32, bh as f32)), ..default() },
        Transform::from_xyz(zx, 157.0, 1.2),
        EnlargerHead(157.0),
    ));
    // Soufflet et objectif sous la tête
    let bellows = images.add(rgba_image(120, 50, look::bellows(120, 50)));
    commands.spawn((
        Sprite { image: bellows, custom_size: Some(Vec2::new(120.0, 50.0)), ..default() },
        Transform::from_xyz(zx, 115.0, 0.95),
        EnlargerHead(115.0),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.58, 0.58, 0.61), Vec2::new(150.0, 10.0)),
        Transform::from_xyz(zx, 88.0, 0.96),
        EnlargerHead(88.0),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.36, 0.36, 0.39), Vec2::new(56.0, 26.0)),
        Transform::from_xyz(zx, 70.0, 0.97),
        EnlargerHead(70.0),
    ));
    // Cadre lumineux de mise au point (taille de l'image sur le chevalet)
    commands.spawn((
        Sprite::from_color(Color::srgba(1.0, 0.85, 0.6, 0.0), Vec2::new(10.0, 10.0)),
        Transform::from_xyz(EASEL_CENTER.x, EASEL_CENTER.y, 4.5),
        FrameGuide,
    ));

    // Chevalet (là où se pose le papier)
    commands.spawn((
        Sprite::from_color(Color::srgb(0.05, 0.05, 0.05), EASEL_HALF * 2.0 + Vec2::splat(6.0)),
        Transform::from_xyz(EASEL_CENTER.x, EASEL_CENTER.y, 0.95),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.55, 0.55, 0.54), EASEL_HALF * 2.0),
        Transform::from_xyz(EASEL_CENTER.x, EASEL_CENTER.y, 1.0),
    ));
    // traits du cadre-presse (croix)
    commands.spawn((
        Sprite::from_color(Color::srgb(0.05, 0.05, 0.05), Vec2::new(EASEL_HALF.x * 2.0, 3.0)),
        Transform::from_xyz(EASEL_CENTER.x, EASEL_CENTER.y, 1.02),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.05, 0.05, 0.05), Vec2::new(3.0, EASEL_HALF.y * 2.0)),
        Transform::from_xyz(EASEL_CENTER.x, EASEL_CENTER.y, 1.02),
    ));

    // Lumière projetée sur le chevalet
    commands.spawn((
        Sprite { color: Color::srgba(1.0, 0.85, 0.6, 0.0), custom_size: Some(Vec2::new(200.0, 200.0)), ..default() },
        Transform::from_xyz(EASEL_CENTER.x, EASEL_CENTER.y, 5.0),
        Projection,
    ));

    // Boîtier du minuteur (cadran blanc, capuchon rouge) et molette de taille (bouton noir moleté)
    commands.spawn((
        Sprite::from_color(Color::srgb(0.20, 0.20, 0.22), Vec2::new(122.0, 122.0)),
        Transform::from_xyz(zx - 270.0, 120.0, 0.9),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.75, 0.12, 0.10), Vec2::new(54.0, 8.0)),
        Transform::from_xyz(zx - 270.0, 67.0, 0.95),
    ));
    let dial_tex = images.add(rgba_image(128, 128, look::dial(128)));
    let size_tex = images.add(rgba_image(128, 128, look::knob(128, [0.70, 0.70, 0.73], [0.55, 0.55, 0.58])));
    for (kind, y) in [(KnobKind::Size, -60.0), (KnobKind::Timer, 120.0)] {
        let (tex, pointer) = match kind {
            KnobKind::Timer => (dial_tex.clone(), Color::srgb(0.05, 0.05, 0.05)),
            _ => (size_tex.clone(), Color::srgb(0.06, 0.06, 0.06)),
        };
        commands
            .spawn((
                Sprite { image: tex, custom_size: Some(Vec2::new(90.0, 90.0)), ..default() },
                Transform::from_xyz(zx - 270.0, y, 1.0),
                KnobSpin(kind),
                Hotspot { kind: HotspotKind::Knob(kind), half: Vec2::new(45.0, 45.0) },
            ))
            .with_children(|p| {
                p.spawn((
                    Sprite::from_color(pointer, Vec2::new(6.0, 40.0)),
                    Transform::from_xyz(0.0, 25.0, 0.1),
                ));
            });
    }

    // Filtration couleur : boîtier à trois molettes teintées (visibles en mode couleur seulement)
    commands.spawn((
        Sprite::from_color(Color::srgba(0.08, 0.08, 0.09, 0.0), Vec2::new(110.0, 300.0)),
        Transform::from_xyz(zx - 470.0, 20.0, 0.7),
        ColorOnly([0.08, 0.08, 0.09, 1.0]),
    ));
    let filt_tex = images.add(rgba_image(128, 128, look::knob(128, [0.95, 0.95, 0.95], [0.62, 0.62, 0.64])));
    let filt_knobs = [
        (KnobKind::Cyan, 130.0_f32, [0.30_f32, 0.85, 0.95, 1.0]),
        (KnobKind::Magenta, 20.0, [0.90, 0.30, 0.75, 1.0]),
        (KnobKind::Yellow, -90.0, [0.95, 0.85, 0.25, 1.0]),
    ];
    for (kind, y, col) in filt_knobs {
        commands
            .spawn((
                Sprite {
                    image: filt_tex.clone(),
                    color: Color::srgba(col[0], col[1], col[2], 0.0),
                    custom_size: Some(Vec2::new(70.0, 70.0)),
                    ..default()
                },
                Transform::from_xyz(zx - 470.0, y, 1.0),
                KnobSpin(kind),
                ColorOnly(col),
                Hotspot { kind: HotspotKind::Knob(kind), half: Vec2::new(35.0, 35.0) },
            ))
            .with_children(|p| {
                p.spawn((
                    Sprite::from_color(Color::srgba(0.1, 0.1, 0.1, 0.0), Vec2::new(6.0, 30.0)),
                    Transform::from_xyz(0.0, 20.0, 0.1),
                    ColorOnly([0.1, 0.1, 0.1, 1.0]),
                ));
            });
    }
    let (fw, fh, fd) = font::render_text(&" ".repeat(14), 2, [235, 225, 200, 255]);
    let filt_handle = images.add(rgba_image(fw, fh, fd));
    commands.spawn((
        Sprite { image: filt_handle.clone(), custom_size: Some(Vec2::new(fw as f32, fh as f32)), ..default() },
        Transform::from_xyz(zx + 358.0, 236.0, 0.9),
    ));

    // Interrupteur à bouton poussoir (collerette chromée, calotte verte ; rouge et enfoncée pendant l'exposition)
    commands.spawn((
        Sprite::from_color(Color::srgb(0.34, 0.34, 0.37), Vec2::new(124.0, 124.0)),
        Transform::from_xyz(zx + 330.0, -60.0, 0.9),
    ));
    for (sx, sy) in [(-50.0_f32, -50.0_f32), (50.0, -50.0), (-50.0, 50.0), (50.0, 50.0)] {
        commands.spawn((
            Sprite::from_color(Color::srgb(0.62, 0.62, 0.65), Vec2::splat(9.0)),
            Transform::from_xyz(zx + 330.0 + sx, -60.0 + sy, 0.95),
        ));
    }
    let ring_tex = images.add(rgba_image(128, 128, look::button_ring(128)));
    let dome_tex = images.add(rgba_image(128, 128, look::dome(128)));
    commands.spawn((
        Sprite { image: ring_tex, custom_size: Some(Vec2::new(104.0, 104.0)), ..default() },
        Transform::from_xyz(zx + 330.0, -60.0, 0.96),
    ));
    commands.spawn((
        Sprite { image: dome_tex, custom_size: Some(Vec2::new(70.0, 70.0)), color: Color::srgb(0.25, 0.80, 0.30), ..default() },
        Transform::from_xyz(zx + 330.0, -60.0, 1.0),
        StartLamp,
        Hotspot { kind: HotspotKind::StartButton, half: Vec2::new(52.0, 52.0) },
    ));

    // --- Zone 3 : paillasse (bacs) ---
    let zx3 = 2.0 * ZONE_SPACING;
    let steel = images.add(rgba_image(512, 256, look::steel(512, 256)));
    // plan de travail en inox brossé (y de -360 à 40) et crédence (y de 40 à 190)
    commands.spawn((
        Sprite { image: steel.clone(), custom_size: Some(Vec2::new(1280.0, 400.0)), ..default() },
        Transform::from_xyz(zx3, -160.0, 0.2),
    ));
    commands.spawn((
        Sprite { image: steel.clone(), custom_size: Some(Vec2::new(1180.0, 150.0)), color: Color::srgb(0.85, 0.85, 0.88), ..default() },
        Transform::from_xyz(zx3, 115.0, 0.2),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.88, 0.89, 0.92), Vec2::new(1180.0, 4.0)),
        Transform::from_xyz(zx3, 40.0, 0.3),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.33, 0.34, 0.37), Vec2::new(1280.0, 16.0)),
        Transform::from_xyz(zx3, -352.0, 0.3),
    ));
    // étagère et flacons de produits
    commands.spawn((
        Sprite::from_color(Color::srgb(0.45, 0.32, 0.18), Vec2::new(1000.0, 12.0)),
        Transform::from_xyz(zx3, 205.0, 0.3),
    ));
    let bottles = [
        (Bath::Developer, Color::srgb(0.85, 0.15, 0.10), Color::srgba(0.80, 0.80, 0.45, 0.9)),
        (Bath::Stop, Color::srgb(0.92, 0.92, 0.94), Color::srgba(0.90, 0.90, 0.92, 0.5)),
        (Bath::Fixer, Color::srgb(0.10, 0.10, 0.12), Color::srgba(0.72, 0.80, 0.84, 0.9)),
    ];
    for (bath, cap, tint) in bottles {
        let x = tray_x(bath);
        commands.spawn((
            Sprite::from_color(Color::srgba(0.85, 0.88, 0.90, 0.85), Vec2::new(64.0, 84.0)),
            Transform::from_xyz(x, 252.0, 0.4),
        ));
        commands.spawn((Sprite::from_color(tint, Vec2::new(56.0, 50.0)), Transform::from_xyz(x, 237.0, 0.41)));
        commands.spawn((
            Sprite::from_color(Color::srgb(0.95, 0.95, 0.93), Vec2::new(44.0, 30.0)),
            Transform::from_xyz(x, 250.0, 0.42),
        ));
        commands.spawn((
            Sprite::from_color(Color::srgba(0.85, 0.88, 0.90, 0.85), Vec2::new(26.0, 10.0)),
            Transform::from_xyz(x, 299.0, 0.4),
        ));
        commands.spawn((Sprite::from_color(cap, Vec2::new(30.0, 16.0)), Transform::from_xyz(x, 310.0, 0.41)));
    }
    // bacs en plastique : crème (révélateur), rouge (arrêt), blanc (fixateur)
    let trays = [
        (Bath::Developer, [0.93, 0.88, 0.72], [0.80, 0.80, 0.45]),
        (Bath::Stop, [0.85, 0.12, 0.08], [0.90, 0.22, 0.12]),
        (Bath::Fixer, [0.90, 0.91, 0.93], [0.72, 0.80, 0.84]),
    ];
    let tw = (TRAY_HALF.x * 2.0 + 24.0) as u32;
    let th = (TRAY_HALF.y * 2.0 + 24.0) as u32;
    let shadow = images.add(rgba_image(tw + 40, th + 40, look::soft_shadow(tw + 40, th + 40, 22.0, 18.0)));
    for (bath, rim, liquid) in trays {
        let x = tray_x(bath);
        commands.spawn((
            Sprite { image: shadow.clone(), custom_size: Some(Vec2::new((tw + 40) as f32, (th + 40) as f32)), ..default() },
            Transform::from_xyz(x + 10.0, TRAY_Y - 14.0, 0.45),
        ));
        let tex = images.add(rgba_image(tw, th, look::tray(tw, th, rim, liquid)));
        commands.spawn((
            Sprite { image: tex, custom_size: Some(Vec2::new(tw as f32, th as f32)), ..default() },
            Transform::from_xyz(x, TRAY_Y, 0.5),
        ));
    }

    // --- Zone 4 : fil à linge ---
    let twine = images.add(rgba_image(1000, 8, look::twine(1000, 8)));
    commands.spawn((
        Sprite::from_color(Color::srgba(0.0, 0.0, 0.0, 0.25), Vec2::new(1000.0, 5.0)),
        Transform::from_xyz(WIRE_CENTER.x, WIRE_CENTER.y - 7.0, 0.9),
    ));
    commands.spawn((
        Sprite { image: twine, custom_size: Some(Vec2::new(1000.0, 8.0)), ..default() },
        Transform::from_xyz(WIRE_CENTER.x, WIRE_CENTER.y, 1.0),
    ));
    for sx in [-505.0_f32, 505.0] {
        commands.spawn((
            Sprite::from_color(Color::srgb(0.15, 0.15, 0.17), Vec2::splat(12.0)),
            Transform::from_xyz(WIRE_CENTER.x + sx, WIRE_CENTER.y, 1.1),
        ));
    }

    // --- Cartons (réserves) : à déplacer pendant l'exposition ---
    let mut disc = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let dx = x as f32 + 0.5 - 32.0;
            let dy = y as f32 + 0.5 - 32.0;
            let d = (dx * dx + dy * dy).sqrt();
            let a = ((32.0 - d).clamp(0.0, 1.0) * 235.0) as u8;
            disc.extend_from_slice(&[15, 15, 18, a]);
        }
    }
    let disc_handle = images.add(rgba_image(64, 64, disc));
    commands.spawn((
        Sprite { image: disc_handle, custom_size: Some(Vec2::splat(90.0)), ..default() },
        Transform::from_xyz(zx + 450.0, -250.0, 6.0),
        Carton(CartonShape::Disc),
        CartonStyle { transmit: 0.0, texture: CartonTexture::Plain, motion: MotionKind::Fixed },
        MotionState(Vec2::ZERO),
        Hotspot { kind: HotspotKind::Carton(CartonShape::Disc), half: Vec2::splat(45.0) },
    ));
    commands.spawn((
        Sprite::from_color(Color::srgba(0.05, 0.05, 0.06, 0.92), Vec2::new(170.0, 110.0)),
        Transform::from_xyz(zx - 450.0, -250.0, 6.0),
        Carton(CartonShape::Card),
        CartonStyle { transmit: 0.0, texture: CartonTexture::Plain, motion: MotionKind::Fixed },
        MotionState(Vec2::ZERO),
        Hotspot { kind: HotspotKind::Carton(CartonShape::Card), half: Vec2::new(85.0, 55.0) },
    ));

    // Libellés dynamiques des cartons (largeur fixe : 25 caractères)
    let mut label_handles: Vec<Handle<Image>> = Vec::new();
    for (x, name) in [(zx - 400.0, "CARTON"), (zx + 400.0, "ROND  ")] {
        let st0 = CartonStyle { transmit: 0.0, texture: CartonTexture::Plain, motion: MotionKind::Fixed };
        let shape = if name == "CARTON" { CartonShape::Card } else { CartonShape::Disc };
        let (w, h, d) = font::render_text(
            &carton_label_text(shape, &st0, *language),
            2,
            [235, 225, 200, 255],
        );
        let handle = images.add(rgba_image(w, h, d));
        commands.spawn((
            Sprite { image: handle.clone(), custom_size: Some(Vec2::new(w as f32, h as f32)), ..default() },
            Transform::from_xyz(x, -325.0, 0.9),
        ));
        label_handles.push(handle);
    }
    commands.insert_resource(CartonLabels { card: label_handles[0].clone(), disc: label_handles[1].clone() });
        spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "CARTONS: MOLETTE = OPACITE, T = TEXTURE, M = MOUVEMENT",
        "MASKS: WHEEL = OPACITY, T = TEXTURE, M = MOTION",
        Vec3::new(zx, -348.0, 0.9),
        2,
        [235, 225, 200, 255],
    );

    spawn_localized_plate_label(
        &mut commands,
        &mut images,
        *language,
        "MAINTENIR LE CLIC DROIT ET SECOUER: AGITER LE BAC",
        "HOLD RIGHT CLICK AND SHAKE: AGITATE THE TRAY",
        Vec3::new(2.0 * ZONE_SPACING, -300.0, 0.9),
        2,
        [235, 225, 200, 255],
        Color::srgba(0.04, 0.04, 0.05, 0.75),
    );

    // Analyse du négatif sélectionné (2 lignes, largeur fixe de 36 caractères)
    let mut info_handles: Vec<Handle<Image>> = Vec::new();
    for y in [334.0_f32, 310.0] {
        let (w, h, d) = font::render_text(&" ".repeat(36), 2, [235, 225, 200, 255]);
        let handle = images.add(rgba_image(w, h, d));
        commands.spawn((
            Sprite { image: handle.clone(), custom_size: Some(Vec2::new(w as f32, h as f32)), ..default() },
            Transform::from_xyz(zx + 360.0, y, 0.9),
        ));
        info_handles.push(handle);
    }
    // Bouton du volet (bande d'essai / balayage) + son panneau animé
    let (sw, sh_, sd) = font::render_text(
        if en { "SHUTTER: OFF      " } else { "VOLET: OFF      " },
        2,
        [240, 240, 240, 255],
    );
    let shutter_handle = images.add(rgba_image(sw, sh_, sd));
    commands.spawn((
        Sprite::from_color(Color::srgb(0.20, 0.20, 0.25), Vec2::new(210.0, 40.0)),
        Transform::from_xyz(zx + 330.0, -190.0, 1.0),
        Hotspot { kind: HotspotKind::Shutter, half: Vec2::new(105.0, 20.0) },
    ));
    commands.spawn((
        Sprite { image: shutter_handle.clone(), custom_size: Some(Vec2::new(sw as f32, sh_ as f32)), ..default() },
        Transform::from_xyz(zx + 330.0, -190.0, 1.1),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgba(0.05, 0.05, 0.06, 0.0), Vec2::new(10.0, 10.0)),
        Transform::from_xyz(zx, EASEL_CENTER.y, 6.5),
        ShutterPanel,
    ));
    let timer_val = spawn_dyn_label(&mut commands, &mut images, Vec3::new(zx + 291.0, 284.0, 0.9), 12);
    let size_val = spawn_dyn_label(&mut commands, &mut images, Vec3::new(zx + 291.0, 260.0, 0.9), 12);
    let toast = spawn_dyn_label(&mut commands, &mut images, Vec3::new(zx + 360.0, 206.0, 0.9), 36);
    // Encadré d'informations (en haut à droite)
    commands.spawn((
        Sprite::from_color(Color::srgb(0.45, 0.45, 0.48), Vec2::new(458.0, 168.0)),
        Transform::from_xyz(zx + 360.0, 269.0, 0.78),
    ));
    commands.spawn((
        Sprite::from_color(Color::srgba(0.04, 0.04, 0.05, 0.94), Vec2::new(450.0, 160.0)),
        Transform::from_xyz(zx + 360.0, 269.0, 0.8),
    ));
    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "TEMPS",
        "TIME",
        Vec3::new(zx + 145.0 + 29.0, 284.0, 0.9),
        2,
        [150, 150, 140, 255],
    );

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "TAILLE",
        "SIZE",
        Vec3::new(zx + 145.0 + 35.0, 260.0, 0.9),
        2,
        [150, 150, 140, 255],
    );
    commands.insert_resource(InfoLabels {
        l1: info_handles[0].clone(),
        l2: info_handles[1].clone(),
        shutter: shutter_handle,
        filt: filt_handle,
        timer_val,
        size_val,
        toast,
    });

    // --- Navigation : barres cliquables sur les bords de chaque zone ---
    for i in 0..4usize {
        let cx = i as f32 * ZONE_SPACING;
        if i > 0 {
            commands.spawn((
                Sprite::from_color(Color::srgba(0.9, 0.9, 0.9, 0.35), Vec2::new(44.0, 120.0)),
                Transform::from_xyz(cx - 615.0, 0.0, 11.5),
                Hotspot { kind: HotspotKind::Nav(i - 1), half: Vec2::new(22.0, 60.0) },
            ));
        }
        if i < 3 {
            commands.spawn((
                Sprite::from_color(Color::srgba(0.9, 0.9, 0.9, 0.35), Vec2::new(44.0, 120.0)),
                Transform::from_xyz(cx + 615.0, 0.0, 11.5),
                Hotspot { kind: HotspotKind::Nav(i + 1), half: Vec2::new(22.0, 60.0) },
            ));
        }
    }

    // --- Étiquettes ---
    let lab_txt = [235u8, 225, 200, 255];
        let titles = [
        ("TABLE DE TRAVAIL", "WORK TABLE"),
        ("AGRANDISSEUR", "ENLARGER"),
        ("PAILLASSE", "WET BENCH"),
        ("FIL A LINGE", "DRYING LINE"),
    ];

    for (i, (french, english)) in titles.iter().enumerate() {
        spawn_localized_label(
            &mut commands,
            &mut images,
            *language,
            french,
            english,
            Vec3::new(
                i as f32 * ZONE_SPACING - if i == 1 { 440.0 } else { 0.0 },
                335.0,
                0.9,
            ),
            3,
            lab_txt,
        );
    }

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "PELLICULE (NEGATIFS)",
        "FILM (NEGATIVES)",
        Vec3::new(0.0, 168.0, 0.9),
        2,
        lab_txt,
    );

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "PAPIER",
        "PAPER",
        Vec3::new(-400.0, -88.0, 0.9),
        2,
        lab_txt,
    );

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "LUMIERE",
        "LIGHT",
        Vec3::new(540.0, 140.0, 11.2),
        2,
        lab_txt,
    );

    spawn_localized_plate_label(
        &mut commands,
        &mut images,
        *language,
        "CHEVALET",
        "EASEL",
        Vec3::new(EASEL_CENTER.x, EASEL_CENTER.y - 175.0, 0.9),
        2,
        lab_txt,
        Color::srgba(0.04, 0.04, 0.05, 0.8),
    );

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "TAILLE",
        "SIZE",
        Vec3::new(zx - 270.0, -125.0, 0.9),
        2,
        lab_txt,
    );

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "TEMPS",
        "TIME",
        Vec3::new(zx - 270.0, 55.0, 0.9),
        2,
        lab_txt,
    );

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "LANCER (ESPACE)",
        "START (SPACE)",
        Vec3::new(zx + 330.0, -130.0, 0.9),
        2,
        lab_txt,
    );

    let plate = Color::srgb(0.04, 0.04, 0.05);

    spawn_localized_plate_label(
        &mut commands,
        &mut images,
        *language,
        "REVELATEUR (2 MIN)",
        "DEVELOPER (2 MIN)",
        Vec3::new(tray_x(Bath::Developer), 85.0, 0.9),
        2,
        [245, 245, 245, 255],
        plate,
    );

    spawn_localized_plate_label(
        &mut commands,
        &mut images,
        *language,
        "ARRET (30 S)",
        "STOP BATH (30 SEC)",
        Vec3::new(tray_x(Bath::Stop), 85.0, 0.9),
        2,
        [245, 245, 245, 255],
        plate,
    );

    spawn_localized_plate_label(
        &mut commands,
        &mut images,
        *language,
        "FIXATEUR (3 MIN)",
        "FIXER (3 MIN)",
        Vec3::new(tray_x(Bath::Fixer), 85.0, 0.9),
        2,
        [245, 245, 245, 255],
        plate,
    );

    spawn_localized_label(
        &mut commands,
        &mut images,
        *language,
        "CLIC DROIT: DECROCHER",
        "RIGHT CLICK: UNCLIP",
        Vec3::new(WIRE_CENTER.x, 40.0, 0.9),
        2,
        lab_txt,
    );
        for i in 0..4usize {
        let cx = i as f32 * ZONE_SPACING;
        if i > 0 {
            spawn_label(&mut commands, &mut images, "<", Vec3::new(cx - 615.0, 0.0, 11.6), 4, [30, 30, 30, 255]);
        }
        if i < 3 {
            spawn_label(&mut commands, &mut images, ">", Vec3::new(cx + 615.0, 0.0, 11.6), 4, [30, 30, 30, 255]);
        }
    }

    commands.insert_resource(Negatives((0..FRAME_COUNT).map(|_| None).collect()));
}

// ---------- Utilitaires ----------

fn next_light(l: Light) -> Light {
    match l {
        Light::White => Light::Red,
        Light::Red => Light::Off,
        Light::Off => Light::White,
    }
}

fn cursor_world(
    windows: &Query<&Window, With<PrimaryWindow>>,
    cams: &Query<(&Camera, &GlobalTransform), With<Camera2d>>,
) -> Option<Vec2> {
    let window = windows.single().ok()?;
    let cursor = window.cursor_position()?;
    let (camera, gt) = cams.single().ok()?;
    camera.viewport_to_world_2d(gt, cursor).ok()
}

fn inside(p: Vec2, center: Vec2, half: Vec2) -> bool {
    (p.x - center.x).abs() <= half.x && (p.y - center.y).abs() <= half.y
}

// ---------- Entrées ----------

fn choose_zone(
    keys: Res<ButtonInput<KeyCode>>,
    mut target: ResMut<CameraTarget>,
    mut requests: ResMut<Requests>,
) {
    if target.menu {
        return;
    }
    if let Some(z) = requests.goto.take() {
        target.zone = z;
    }
    for (key, zone) in [
        (KeyCode::Digit1, 0),
        (KeyCode::Digit2, 1),
        (KeyCode::Digit3, 2),
        (KeyCode::Digit4, 3),
    ] {
        if keys.just_pressed(key) {
            target.zone = zone;
        }
    }
}

fn cycle_light_key(
    keys: Res<ButtonInput<KeyCode>>,
    mut light: ResMut<LabLight>,
    mut requests: ResMut<Requests>,
) {
    if keys.just_pressed(KeyCode::Space) {
        requests.start = true; // Espace : lancer l'exposition (mains libres pour les cartons)
    }
    if keys.just_pressed(KeyCode::KeyL) {
        light.0 = next_light(light.0);
    }
}


#[derive(bevy::ecs::system::SystemParam)]
struct ClickResources<'w> {
    images: ResMut<'w, Assets<Image>>,
    language: Res<'w, preferences::Language>,
}

#[allow(clippy::too_many_arguments)]

fn handle_click(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    hotspots: Query<(Entity, &Transform, &Hotspot)>,
    mut light: ResMut<LabLight>,
    mut selected: ResMut<SelectedFrame>,
    mut lab: ResMut<Lab>,
    mut dragging: ResMut<Dragging>,
    mut easel: ResMut<Easel>,
    mut requests: ResMut<Requests>,
    cfg: Res<Cfg>,
    latents: Res<Latents>,
    sheets: Query<&PaperSheet>,
    negs: Res<Negatives>,
    mut click: ClickResources,
) {
    let english = *click.language == preferences::Language::English;
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    if requests.gallery_open || requests.import_open || requests.help_open {
        return; // une fenêtre est ouverte : son système gère le clic
    }
    let Some(p) = cursor_world(&windows, &cams) else { return };

    let mut best: Option<(u8, Entity, HotspotKind)> = None;
    for (e, t, h) in &hotspots {
        if inside(p, t.translation.truncate(), h.half) {
            let prio = match h.kind {
                HotspotKind::Sheet => 0,
                HotspotKind::Nav(_) => 0,
                HotspotKind::Menu(_) => 0,
                HotspotKind::Shutter => 2,
                HotspotKind::Switch => 1,
                HotspotKind::Carton(_) => 1,
                HotspotKind::StartButton => 2,
                HotspotKind::Knob(_) => 2,
                HotspotKind::Frame(_) => 3,
                HotspotKind::PaperBox => 4,
                HotspotKind::Trash => 4,
                HotspotKind::StorageBox => 4,
                HotspotKind::GalleryCard(_) => 0,
                HotspotKind::PaperFormat | HotspotKind::PaperSens | HotspotKind::PaperSurface => 2,
                HotspotKind::HomeButton => 0,
                HotspotKind::ImportButton => 2,
                HotspotKind::ImportRow(_) => 0,
                HotspotKind::HelpPrev | HotspotKind::HelpNext | HotspotKind::HelpClose => 0,
                HotspotKind::LightSet(_) => 0,
            };
            if best.map_or(true, |b| prio < b.0) {
                best = Some((prio, e, h.kind));
            }
        }
    }
    // Une feuille est en main : seul un clic sur une flèche est traité ici ;
    // tout autre clic la dépose (voir drag_paper).
    if dragging.0.is_some() {
        if let Some((_, _, HotspotKind::Nav(z))) = best {
            requests.goto = Some(z);
            dragging.1 = false;
        }
        return;
    }
    let Some((_, entity, kind)) = best else { return };

    match kind {
        HotspotKind::Sheet => {
            let id = sheets.get(entity).map(|s| s.id).unwrap_or(0);
            let now = UnixMillis::now();
            if let Some(pr) = lab.0.prints.iter_mut().find(|p| p.id == id) {
                match pr.state {
                    PrintState::Drying { .. } => {
                        // Épreuve accrochée : clic = tentative d'export
                        if pr.can_export(now, cfg.0.drying_secs) {
                            match latents.0.get(&id) {
                                Some(lat) => export_print(pr, lat, &negs),
                                None => println!(
                                    "{}",
                                    if english {
                                        "This print is blank: nothing to export."
                                    } else {
                                        "Cette épreuve est vierge : rien à exporter."
                                    }
                                ),
                            }
                        } else if let Some(r) =
                            pr.export_remaining_secs(now, cfg.0.drying_secs)
                        {
                            println!(
                                "{}",
                                if english {
                                    format!(
                                        "Still drying: export possible in {:.0} s.",
                                        r.ceil()
                                    )
                                } else {
                                    format!(
                                        "Encore en séchage : export possible dans {:.0} s.",
                                        r.ceil()
                                    )
                                }
                            );
                        }
                        return;
                    }
                    PrintState::InBath { .. } => {
                        let secs = pr.bath_secs(now);
                        let total = pr.displayed_bath_secs(now);
                        pr.leave_bath(now);

                        if (total - secs).abs() > 0.5 {
                            println!(
                                "{}",
                                if english {
                                    format!(
                                        "Paper {id} removed from bath after {secs:.0} s (total in this tray: {total:.0} s)."
                                    )
                                } else {
                                    format!(
                                        "Papier {id} sorti du bain après {secs:.0} s (total dans ce bac : {total:.0} s)."
                                    )
                                }
                            );
                        } else {
                            println!(
                                "{}",
                                if english {
                                    format!(
                                        "Paper {id} removed from bath after {secs:.0} s."
                                    )
                                } else {
                                    format!(
                                        "Papier {id} sorti du bain après {secs:.0} s."
                                    )
                                }
                            );
                        }
                    }
                    _ => {}
                }
            }
            if easel.0.map(|(e, _)| e) == Some(entity) {
                easel.0 = None; // on reprend la feuille du chevalet
            }
            dragging.0 = Some(entity);
            dragging.1 = false;
        }
        HotspotKind::Switch => light.0 = next_light(light.0),
        HotspotKind::LightSet(l) => light.0 = l,
        HotspotKind::Frame(i) => {
            selected.0 = Some(i);
            requests.autopose = true;
        }
        HotspotKind::StartButton => requests.start = true,
        HotspotKind::Knob(_) => {}
        HotspotKind::Nav(z) => requests.goto = Some(z),
        HotspotKind::Menu(b) => requests.menu = Some(b),
        HotspotKind::Shutter => requests.shutter = true,
        HotspotKind::Carton(_) => requests.carton = Some(entity),
        HotspotKind::Trash => {
            println!(
                "{}",
                if english {
                    "Trash: drop a failed print here to permanently delete it."
                } else {
                    "Corbeille : dépose ici une épreuve ratée pour la supprimer définitivement."
                }
            );
        }
        HotspotKind::StorageBox => requests.open_gallery = true,
        HotspotKind::GalleryCard(_) | HotspotKind::ImportRow(_) => {}
        HotspotKind::HelpPrev | HotspotKind::HelpNext | HotspotKind::HelpClose => {}
        HotspotKind::PaperFormat => requests.paper.fmt = (requests.paper.fmt + 1) % FORMATS.len(),
        HotspotKind::PaperSens => requests.paper.landscape = !requests.paper.landscape,
        HotspotKind::PaperSurface => requests.paper.surface = requests.paper.surface.next(),
        HotspotKind::HomeButton => requests.home = true,
        HotspotKind::ImportButton => requests.open_import = true,
        HotspotKind::PaperBox => {
            let id = lab.0.prints.iter().map(|p| p.id).chain(requests.retired.iter().map(|r| r.0)).max().unwrap_or(0) + 1;
            let mut print = Print::new(id);
            print.state = PrintState::Out { since: UnixMillis::now() };
            if light.0 == Light::White {
                print.white_secs = 0.5;
                println!(
                    "{}",
                    if english {
                        "Paper exposed to white light: it is already fogged!"
                    } else {
                        "Papier sorti en lumière blanche : il est déjà voilé !"
                    }
                );
            }
            print.size_cm = requests.paper.size_cm();
            print.surface = requests.paper.surface;
            let sheet = spawn_sheet(&mut commands, &mut click.images, &print, p);
            lab.0.prints.push(print);

            dragging.0 = Some(sheet);
            dragging.1 = false;
        }
    }
}

fn drag_paper(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut dragging: ResMut<Dragging>,
    mut easel: ResMut<Easel>,
    mut sheets: Query<(&mut Transform, &PaperSheet)>,
    mut lab: ResMut<Lab>,
    mut requests: ResMut<Requests>,
) {
    let Some(entity) = dragging.0 else { return };

    if !mouse.pressed(MouseButton::Left) {
        dragging.1 = true; // bouton relâché : le prochain clic déposera la feuille
    }
    if mouse.just_pressed(MouseButton::Left) && dragging.1 {
        dragging.0 = None;
        dragging.1 = false;
        let now = UnixMillis::now();
        let taken: Vec<(u64, f32)> = sheets.iter().map(|(t, s)| (s.id, t.translation.x)).collect();
        if let Ok((mut t, sheet)) = sheets.get_mut(entity) {
            let c = t.translation.truncate();
            let id = sheet.id;
            let finished = lab
                .0
                .prints
                .iter()
                .any(|p| p.id == id && matches!(p.state, PrintState::Finished));
            if inside(c, TRASH_CENTER, TRASH_HALF) {
                requests.discard = Some(entity);
            } else if inside(c, BOX_CENTER, BOX_HALF) {
                if finished {
                    requests.store = Some(entity);
                } else {
                    println!("L'album ne reçoit que des épreuves sèches et décrochées du fil.");
                }
            } else if easel.0.is_none() && !finished && inside(c, EASEL_CENTER, EASEL_HALF) {
                t.translation.x = EASEL_CENTER.x;
                t.translation.y = EASEL_CENTER.y;
                easel.0 = Some((entity, id));
                println!("Papier {id} posé sur le chevalet.");
            } else if let Some(bath) = tray_at(c) {
                // premier emplacement du bac non occupé par une autre feuille en bain
                let k = (0..3usize)
                    .find(|&k| {
                        !taken.iter().any(|&(oid, ox)| {
                            oid != id
                                && (ox - slot_x(bath, k)).abs() < 10.0
                                && lab.0.prints.iter().any(|q| {
                                    q.id == oid && matches!(q.state, PrintState::InBath { bath: b, .. } if b == bath)
                                })
                        })
                    })
                    .unwrap_or((id % 3) as usize);
                if let Some(p) = lab.0.prints.iter_mut().find(|p| p.id == id) {
                    if matches!(p.state, PrintState::Exposed { .. } | PrintState::Out { .. }) {
                        p.enter_bath(bath, now);
                        t.translation.x = slot_x(bath, k);
                        t.translation.y = TRAY_Y;
                        println!("Papier {id} plongé dans le bac {bath:?}.");
                    }
                }
            } else if inside(c, WIRE_CENTER, WIRE_HALF) {
                if let Some(p) = lab.0.prints.iter_mut().find(|p| p.id == id) {
                    let loose = matches!(p.state, PrintState::Exposed { .. } | PrintState::Out { .. });

                    if loose {
                        let size = paper_units(p);
                        let fixer_time = p.fixer_secs;

                        p.hang(now);

                        t.translation.x = c.x.clamp(WIRE_CENTER.x - 450.0, WIRE_CENTER.x + 450.0);
                        t.translation.y =
                            WIRE_CENTER.y - 105.0 + 9.0 * UNITS_PER_CM - size.y / 2.0 + 12.0;

                        if fixer_time >= FIXER_SECS_REQUIRED {
                            println!("Papier {id} accroché pour le séchage : fixage complet.");
                        } else {
                            println!(
                                "Papier {id} accroché avec un fixage incomplet ({:.0} s sur {:.0} s) : détérioration possible pendant le séchage.",
                                fixer_time,
                                FIXER_SECS_REQUIRED
                            );
                        }
                    }
                }
            }
        }
        return;
    }
    if let (Some(p), Ok((mut t, _))) = (cursor_world(&windows, &cams), sheets.get_mut(entity)) {
        t.translation.x = p.x;
        t.translation.y = p.y;
    }
}

fn wheel_controls(
    scroll: Res<AccumulatedMouseScroll>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    hotspots: Query<(&Transform, &Hotspot)>,
    mut en: ResMut<Enlarger>,
    lab: Res<Lab>,
    time: Res<Time>,
    mut toast: ResMut<Toast>,
    language: Res<preferences::Language>,
) {
    let mut dfilt = [0.0_f32; 3];
    let mut dsize = 0.0_f32;
    let mut dtime = 0.0_f32;

    if scroll.delta.y != 0.0 {
        if let Some(p) = cursor_world(&windows, &cams) {
            for (t, h) in &hotspots {
                if let HotspotKind::Knob(k) = h.kind {
                    if inside(p, t.translation.truncate(), h.half) {
                        let d = scroll.delta.y.signum();
                        match k {
                            KnobKind::Size => dsize = d,
                            KnobKind::Timer => dtime = d,
                            KnobKind::Cyan => dfilt[0] = d,
                            KnobKind::Magenta => dfilt[1] = d,
                            KnobKind::Yellow => dfilt[2] = d,
                        }
                    }
                }
            }
        }
    }
    if keys.just_pressed(KeyCode::ArrowUp) { dtime += 1.0; }
    if keys.just_pressed(KeyCode::ArrowDown) { dtime -= 1.0; }
    if keys.just_pressed(KeyCode::ArrowRight) { dsize += 1.0; }
    if keys.just_pressed(KeyCode::ArrowLeft) { dsize -= 1.0; }

    let now = time.elapsed_secs();
    if dsize != 0.0 {
        let before = en.scale;
        en.scale = (en.scale * (1.0 + 0.08 * dsize)).clamp(0.5, 2.5);
        if (en.scale - before).abs() > 1e-6 {
            toast.text = format!(
                "{} {:+.0} %  = X{:.2}",
                if *language == preferences::Language::English { "SIZE" } else { "TAILLE" },
                (en.scale / before - 1.0) * 100.0,
                en.scale
            );
            toast.until = now + 1.8;
        }
        println!("Grandissement : x{:.2}", en.scale);
    }
    if dtime != 0.0 {
        // pas de 1 s jusqu'à 30 s, puis de 5 s ; plafond 5 min (négatifs denses, grands formats)
        let before = en.secs;
        let big = (dtime > 0.0 && en.secs >= 30.0) || (dtime < 0.0 && en.secs > 30.0);
        let step = if big { 5.0 } else { 1.0 };
        en.secs = (en.secs + dtime * step).clamp(1.0, 300.0);
        if (en.secs - before).abs() > 1e-6 {
            toast.text = format!(
                "{} {:+.0} S  = {:.0} S",
                if *language == preferences::Language::English { "TIME" } else { "TEMPS" },
                en.secs - before,
                en.secs
            );
            toast.until = now + 1.8;
        }
        println!("Temps d'exposition : {:.0} s", en.secs);
    }
    if lab.0.mode == Mode::Color && dfilt != [0.0; 3] {
        // pas de 5 unités CC par cran de molette
        let old = [en.filt.c, en.filt.m, en.filt.y];
        en.filt = Filtration {
            c: en.filt.c + 5.0 * dfilt[0],
            m: en.filt.m + 5.0 * dfilt[1],
            y: en.filt.y + 5.0 * dfilt[2],
        }
        .clamped();
        let new = [en.filt.c, en.filt.m, en.filt.y];
        let names = if *language == preferences::Language::English {
            ["CYAN", "MAGENTA", "YELLOW"]
        } else {
            ["CYAN", "MAGENTA", "JAUNE"]
        };

        for (i, name) in names.iter().enumerate() {
            if (new[i] - old[i]).abs() > 1e-6 {
                toast.text = format!("{name} {:+.0}  = {:.0}", new[i] - old[i], new[i]);
                toast.until = now + 1.8;
            }
        }
        println!("Filtration : C {:.0}  M {:.0}  J {:.0}", en.filt.c, en.filt.m, en.filt.y);
    }
}

// ---------- Simulation ----------


fn accumulate_light(time: Res<Time>, light: Res<LabLight>, mut lab: ResMut<Lab>) {
    let dt = time.delta_secs();
    let now = UnixMillis::now();

    for p in &mut lab.0.prints {
        let sensitivity = p.light_sensitivity(now);

        match light.0 {
            // La lumière blanche est pondérée par la sensibilité résiduelle.
            Light::White => p.white_secs += dt * sensitivity,

            // On conserve le comportement actuel de la lumière rouge.
            Light::Red if sensitivity > 0.0 => p.red_secs += dt,

            Light::Red | Light::Off => {}
        }
    }
}


type ProjCache = Option<((usize, u32), Vec<f32>, Vec<[f32; 3]>)>;

#[allow(clippy::too_many_arguments)]
fn run_exposure(
    time: Res<Time>,
    mut en: ResMut<Enlarger>,
    mut requests: ResMut<Requests>,
    easel: Res<Easel>,
    selected: Res<SelectedFrame>,
    negs: Res<Negatives>,
    mut latents: ResMut<Latents>,
    mut lab: ResMut<Lab>,
    cartons: Query<(&Transform, &Carton, &CartonStyle)>,
    shutter: Res<Shutter>,
    masks: Res<CustomMasks>,
    mut cache: Local<ProjCache>,
) {
    let color_mode = lab.0.mode == Mode::Color;
    // Démarrage
    if requests.start {
        requests.start = false;
        if en.running.is_none() {
            let Some((_, id)) = easel.0 else {
                println!("Aucun papier sur le chevalet.");
                return;
            };
            let Some(frame) = selected.0 else {
                println!("Sélectionne d'abord une vue de la pellicule (zone 1).");
                return;
            };
            let Some(Some(_)) = negs.0.get(frame) else {
                println!("Cette vue ne contient pas de négatif.");
                return;
            };
            let Some(size_start) = lab.0.prints.iter().find(|p| p.id == id).map(paper_units) else {
                return;
            };
            let (gw, gh) = grid_for(size_start);
            let lat = latents.0.entry(id).or_insert_with(|| Latent {
                w: gw,
                h: gh,
                data: vec![0.0; (gw * gh) as usize],
                rgb: if color_mode { vec![[0.0; 3]; (gw * gh) as usize] } else { Vec::new() },
                doses: Vec::new(),
            });
            let filt_now = en.filt;
            let scale_now = en.scale;
            lat.doses.push(Dose {
                frame,
                scale: scale_now,
                data: vec![0.0; (lat.w * lat.h) as usize],
                filt: if color_mode { Some([filt_now.c, filt_now.m, filt_now.y]) } else { None },
            });
            *cache = None;
            println!("Exposition lancée : {:.0} s, grandissement x{:.2}", en.secs, scale_now);
            en.running = Some(Exposing { print_id: id, frame, elapsed: 0.0, filt: filt_now, scale: scale_now });
        }
    }

    // Exposition en cours : accumulation à chaque frame (le geste compte)
    let scale = en.running.as_ref().map(|r| r.scale).unwrap_or(en.scale);
    let total = en.secs;
    let mut end: Option<(u64, bool)> = None; // (id, terminée normalement ?)

    if let Some(run) = en.running.as_mut() {
        if easel.0.map(|(_, id)| id) != Some(run.print_id) {
            end = Some((run.print_id, false));
        } else if let (Some(Some(neg)), Some(lat)) =
            (negs.0.get(run.frame), latents.0.get_mut(&run.print_id))
        {
            let dt = time.delta_secs().min(total - run.elapsed).max(0.0);
            let carts: Vec<(Vec2, CartonShape, f32, CartonTexture)> = cartons
                .iter()
                .map(|(t, c, st)| (t.translation.truncate(), c.0, st.transmit, st.texture))
                .collect();
            let shutter_f = if shutter.mode == ShutterMode::Off {
                None
            } else {
                Some(shutter_frac(shutter.mode, shutter.steps, run.elapsed, total))
            };
            // négatif projeté à ce grandissement sur la grille du papier (recalculé seulement si besoin)
            let size = lab.0.prints.iter().find(|p| p.id == run.print_id).map(paper_units).unwrap_or(LEGACY_PAPER);
            let key = (run.frame, scale.to_bits());
            if (*cache).as_ref().map(|c| c.0) != Some(key) {
                let (g, c) = project_neg(neg, scale, lat.w, lat.h, size);
                *cache = Some((key, g, c));
            }
            let (_, t_gray, t_rgb) = (*cache).as_ref().unwrap();
            let proj_w = PROJ_H1 * scale * neg.w as f32 / neg.h as f32;
            let mask = build_mask(lat.w, lat.h, proj_w, size, &carts, &masks.0, shutter_f);
            expose(&mut lat.data, t_gray, Some(&mask), enlarger_intensity(scale), dt);
            if color_mode && lat.rgb.len() == t_rgb.len() {
                expose_rgb(&mut lat.rgb, t_rgb, Some(&mask), &run.filt, enlarger_intensity(scale), dt);
            }
            if let Some(d) = lat.doses.last_mut() {
                let k = enlarger_intensity(scale) * dt;
                for (dv, m) in d.data.iter_mut().zip(&mask) {
                    *dv += k * m;
                }
            }
            run.elapsed += dt;
            if run.elapsed >= total - 1e-4 {
                end = Some((run.print_id, true));
            }
        } else {
            end = Some((run.print_id, false));
        }
    }

    if let Some((id, done)) = end {
        en.running = None;
        if done {
            if let Some(p) = lab.0.prints.iter_mut().find(|p| p.id == id) {
                p.state = PrintState::Exposed { exposure_id: id };
            }
            println!("Exposition terminée (papier {id}). L'image latente est invisible : direction le révélateur !");
        } else {
            println!("Exposition interrompue.");
        }
    }
}

// ---------- Affichage ----------

fn move_camera(
    time: Res<Time>,
    target: Res<CameraTarget>,
    mut cams: Query<&mut Transform, With<Camera2d>>,
) {
    let goal_x = if target.menu { MENU_X } else { target.zone as f32 * ZONE_SPACING };
    let k = 1.0 - (-6.0 * time.delta_secs()).exp();
    for mut t in &mut cams {
        t.translation.x += (goal_x - t.translation.x) * k;
    }
}

fn update_overlay(
    light: Res<LabLight>,
    cams: Query<&Transform, (With<Camera2d>, Without<LightOverlay>)>,
    mut overlays: Query<(&mut Transform, &mut Sprite), With<LightOverlay>>,
) {
    let Ok(cam) = cams.single() else { return };
    for (mut t, mut sprite) in &mut overlays {
        t.translation.x = cam.translation.x;
        sprite.color = match light.0 {
            Light::White => Color::srgba(0.0, 0.0, 0.0, 0.0),
            Light::Red => Color::srgba(0.85, 0.0, 0.0, 0.55),
            Light::Off => Color::srgba(0.0, 0.0, 0.0, 0.93),
        };
    }
}

fn paper_visual(lab: Res<Lab>, mut sheets: Query<(&PaperSheet, &mut Sprite)>) {
    for (sheet, mut sprite) in &mut sheets {
        if let Some(p) = lab.0.prints.iter().find(|p| p.id == sheet.id) {
            let fog = (p.white_secs * 0.25 + p.red_secs * 0.0005).min(1.0);
            let v = 1.0 - 0.75 * fog;
            sprite.color = Color::srgb(v, v, v);
        }
    }
}

fn peg_visual(lab: Res<Lab>, mut pegs: Query<(&Peg, &mut Sprite)>) {
    for (peg, mut sprite) in &mut pegs {
        let hanging = lab
            .0
            .prints
            .iter()
            .any(|p| p.id == peg.paper_id && matches!(p.state, PrintState::Drying { .. }));
        sprite.color = Color::srgba(0.72, 0.55, 0.32, if hanging { 1.0 } else { 0.0 });
    }
}

fn vignette_visual(light: Res<LabLight>, mut vigs: Query<&mut Sprite, With<Vignette>>) {
    let a = match light.0 {
        Light::White => 0.45,
        Light::Red => 0.75,
        Light::Off => 0.0,
    };
    for mut s in &mut vigs {
        s.color = Color::srgba(1.0, 1.0, 1.0, a);
    }
}

fn lamp_visual(
    light: Res<LabLight>,
    mut leds: Query<&mut Sprite, (With<SwitchLamp>, Without<SwitchGlow>)>,
    mut glows: Query<&mut Sprite, (With<SwitchGlow>, Without<SwitchLamp>)>,
) {
    let (led, glow) = match light.0 {
        Light::White => (Color::srgb(1.0, 0.97, 0.80), Color::srgba(1.0, 0.95, 0.70, 0.55)),
        Light::Red => (Color::srgb(1.0, 0.18, 0.12), Color::srgba(1.0, 0.10, 0.05, 0.60)),
        Light::Off => (Color::srgb(0.25, 0.25, 0.27), Color::srgba(0.0, 0.0, 0.0, 0.0)),
    };
    for mut s in &mut leds {
        s.color = led;
    }
    for mut s in &mut glows {
        s.color = glow;
    }
}

/// Le levier glisse en douceur vers la position de la lumière choisie.
fn light_knob_visual(time: Res<Time>, light: Res<LabLight>, mut q: Query<&mut Transform, With<LightKnob>>) {
    let target = match light.0 {
        Light::White => 230.0 + 20.0,
        Light::Red => 230.0 - 20.0,
        Light::Off => 230.0 - 60.0,
    };
    for mut t in &mut q {
        let k = (14.0 * time.delta_secs()).min(1.0);
        t.translation.y += (target - t.translation.y) * k;
    }
}

fn frame_visual(selected: Res<SelectedFrame>, mut frames: Query<(&NegFrame, &mut Sprite)>) {
    for (f, mut s) in &mut frames {
        s.color = if selected.0 == Some(f.0) {
            Color::srgb(0.75, 0.75, 0.55)
        } else {
            Color::srgb(0.30, 0.30, 0.32)
        };
    }
}

/// Lumière de l'agrandisseur projetée sur le chevalet pendant l'exposition.
fn projection_visual(en: Res<Enlarger>, negs: Res<Negatives>, mut q: Query<&mut Sprite, With<Projection>>) {
    for mut s in &mut q {
        match en.running.as_ref().and_then(|r| negs.0.get(r.frame).and_then(|n| n.as_ref())) {
            Some(neg) => {
                let h = PROJ_H1 * en.scale;
                let w = h * neg.w as f32 / neg.h as f32;
                let alpha = (0.9 * enlarger_intensity(en.scale) / enlarger_intensity(1.0)).clamp(0.15, 0.9);
                s.image = neg.preview.clone();
                s.custom_size = Some(Vec2::new(w, h));
                s.color = Color::srgba(1.0, 0.85, 0.6, alpha);
            }
            None => s.color = Color::srgba(1.0, 0.85, 0.6, 0.0),
        }
    }
}

fn knob_visual(en: Res<Enlarger>, mut knobs: Query<(&KnobSpin, &mut Transform)>) {
    // Pendant l'exposition, le cadran du minuteur redescend vers zéro
    let secs_shown = match &en.running {
        Some(r) => (en.secs - r.elapsed).max(0.0),
        None => en.secs,
    };
    for (k, mut t) in &mut knobs {
        let angle = match k.0 {
            KnobKind::Size => -en.scale.ln() * 2.0,
            KnobKind::Timer => -(secs_shown / 300.0).sqrt() * 4.5,
            KnobKind::Cyan => -(en.filt.c / 200.0) * 4.5,
            KnobKind::Magenta => -(en.filt.m / 200.0) * 4.5,
            KnobKind::Yellow => -(en.filt.y / 200.0) * 4.5,
        };
        t.rotation = Quat::from_rotation_z(angle);
    }
}

fn start_visual(en: Res<Enlarger>, mut q: Query<(&mut Sprite, &mut Transform), With<StartLamp>>) {
    for (mut s, mut t) in &mut q {
        if en.running.is_some() {
            // bouton enfoncé, voyant rouge
            s.color = Color::srgb(0.75, 0.15, 0.10);
            t.scale = Vec3::splat(0.88);
        } else {
            s.color = Color::srgb(0.25, 0.80, 0.30);
            t.scale = Vec3::ONE;
        }
    }
}

// ---------- Développement : rendu des épreuves ----------

fn linear_to_srgb(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
    (c * 255.0 + 0.5) as u8
}

/// Dégradation d'une épreuve insuffisamment fixée.
/// La détérioration produit un léger jaunissement et une perte de contraste.
fn apply_fixing_damage(rgb: [f32; 3], damage: f32) -> [f32; 3] {
    let d = damage.clamp(0.0, 1.0);

    if d <= 0.0 {
        return rgb;
    }

    let contrast = 1.0 - 0.20 * d;

    let r = 0.5 + (rgb[0] - 0.5) * contrast;
    let g = 0.5 + (rgb[1] - 0.5) * contrast;
    let b = 0.5 + (rgb[2] - 0.5) * contrast;

    [
        (r + 0.10 * d).clamp(0.0, 1.0),
        (g + 0.045 * d).clamp(0.0, 1.0),
        (b * (1.0 - 0.18 * d)).clamp(0.0, 1.0),
    ]
}

/// Image de l'épreuve (niveaux de gris) à l'instant `now`.
/// Seul le révélateur fait progresser l'image ; la lumière parasite voile le latent.
fn render_gray(p: &Print, lat: &Latent, now: UnixMillis, wetness: f32) -> Vec<u8> {
    let in_dev = matches!(p.state, PrintState::InBath { bath: Bath::Developer, .. });
    let dev = p.developer_secs + if in_dev { p.effective_bath_secs(now) } else { 0.0 };
    let fog = p.white_secs * WHITE_LIGHT_E_PER_SEC + p.red_secs * RED_LIGHT_E_PER_SEC;
    let mut params = DevelopParams::for_developer_secs(dev).with_wetness(wetness);
    params.dmax *= p.surface.dmax_factor();
    let (sx, sy) = (p.size_cm[0], p.size_cm[1]);
    lat.data
        .iter()
        .enumerate()
        .map(|(k, e)| {
            let (i, j) = (k as u32 % lat.w, k as u32 / lat.w);
            let m = look::surface_mod(p.surface, (i as f32 + 0.5) / lat.w as f32 * sx, (j as f32 + 0.5) / lat.h as f32 * sy, 3.0);
            linear_to_srgb((reflectance(e + fog, &params) * m).clamp(0.0, 1.0))
        })
        .collect()
}

/// Image couleur de l'épreuve (RGBA) à l'instant `now` : trois couches développées.
fn render_rgba_color(
    p: &Print,
    lat: &Latent,
    now: UnixMillis,
    wetness: f32,
    damage: f32,
) -> Vec<u8> {
    let in_dev = matches!(p.state, PrintState::InBath { bath: Bath::Developer, .. });
    let dev = p.developer_secs + if in_dev { p.effective_bath_secs(now) } else { 0.0 };
    let fog = ambient_fog_rgb(p.white_secs, p.red_secs);
    let mut params = color_params(dev, wetness);
    for q in params.iter_mut() {
        q.dmax *= p.surface.dmax_factor();
    }
    let (sx, sy) = (p.size_cm[0], p.size_cm[1]);
    let mut out = Vec::with_capacity(lat.rgb.len() * 4);

    for (k, e) in lat.rgb.iter().enumerate() {
        let (i, j) = (k as u32 % lat.w, k as u32 / lat.w);
        let m = look::surface_mod(
            p.surface,
            (i as f32 + 0.5) / lat.w as f32 * sx,
            (j as f32 + 0.5) / lat.h as f32 * sy,
            3.0,
        );
        let o = develop_rgb(*e, fog, &params);
        let rgb = apply_fixing_damage(
            [o[0] * m, o[1] * m, o[2] * m],
            damage,
        );

        out.extend_from_slice(&[
            linear_to_srgb(rgb[0]),
            linear_to_srgb(rgb[1]),
            linear_to_srgb(rgb[2]),
            255,
        ]);
    }

    out
}
fn gray_to_rgba(gray: &[u8]) -> Vec<u8> {
    gray.iter().flat_map(|&g| [g, g, g, 255]).collect()
}

/// Convertit une image noir et blanc en RGBA en appliquant
/// éventuellement la détérioration due au fixage incomplet.
fn gray_to_rgba_with_damage(gray: &[u8], damage: f32) -> Vec<u8> {
    if damage <= 0.0 {
        return gray_to_rgba(gray);
    }

    gray.iter()
        .flat_map(|&g| {
            let v = srgb_to_linear(g);
            let rgb = apply_fixing_damage([v, v, v], damage);

            [
                linear_to_srgb(rgb[0]),
                linear_to_srgb(rgb[1]),
                linear_to_srgb(rgb[2]),
                255,
            ]
        })
        .collect()
}

/// Met à jour l'image visible de chaque papier (≈10 fois par seconde).
#[allow(clippy::too_many_arguments)]
fn develop_papers(
    time: Res<Time>,
    mut acc: Local<f32>,
    mut images: ResMut<Assets<Image>>,
    mut pimgs: ResMut<PrintImages>,
    lab: Res<Lab>,
    latents: Res<Latents>,
    cfg: Res<Cfg>,
    mut q: Query<(&PaperImage, &mut Sprite)>,
) {
    *acc += time.delta_secs();
    if *acc < 0.1 {
        return;
    }
    *acc = 0.0;
    let now = UnixMillis::now();

    for (pi, mut sprite) in &mut q {
        let hidden = Color::srgba(1.0, 1.0, 1.0, 0.0);
        let Some(p) = lab.0.prints.iter().find(|p| p.id == pi.id) else { continue };
        let Some(lat) = latents.0.get(&pi.id) else {
            sprite.color = hidden;
            continue;
        };
        let in_dev = matches!(p.state, PrintState::InBath { bath: Bath::Developer, .. });
        if p.developer_secs <= 0.0 && !in_dev {
            sprite.color = hidden; // image latente : invisible
            continue;
        }
        let wet = p.wetness(now, cfg.0.drying_secs);
        let damage = p.fixing_damage_at(now, cfg.0.drying_secs);

        let rgba = if lat.rgb.is_empty() {
            gray_to_rgba_with_damage(&render_gray(p, lat, now, wet), damage)
        } else {
            render_rgba_color(p, lat, now, wet, damage)
        };
        match pimgs.0.get(&pi.id) {
            Some(h) => {
                #[allow(unused_mut)]
                if let Some(mut img) = images.get_mut(h) {
                    *img = rgba_image(lat.w, lat.h, rgba);
                }
            }
            None => {
                let h = images.add(rgba_image(lat.w, lat.h, rgba));
                sprite.image = h.clone();
                pimgs.0.insert(pi.id, h);
            }
        }
        sprite.custom_size = Some(fit(lat.w, lat.h, paper_units(p)));
        sprite.color = Color::WHITE;
    }
}

// ---------- Cartons ----------

/// Cartons : on les attrape et on les déplace en maintenant le bouton enfoncé.
fn drag_carton(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut requests: ResMut<Requests>,
    mut held: Local<Option<Entity>>,
    mut cartons: Query<&mut Transform, With<Carton>>,
) {
    if let Some(e) = requests.carton.take() {
        *held = Some(e);
    }
    let Some(e) = *held else { return };
    if !mouse.pressed(MouseButton::Left) {
        *held = None;
        return;
    }
    if let (Some(p), Ok(mut t)) = (cursor_world(&windows, &cams), cartons.get_mut(e)) {
        t.translation.x = p.x;
        t.translation.y = p.y;
    }
}

fn hash2(ix: i32, iy: i32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374_761_393).wrapping_add((iy as u32).wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0
}

/// Variation de transmission (-1..1) selon la texture, ancrée au centre du carton.
fn texture_value(tex: CartonTexture, dx: f32, dy: f32) -> f32 {
    match tex {
        CartonTexture::Plain => 0.0,
        CartonTexture::Grain => (hash2((dx / 3.0).floor() as i32, (dy / 3.0).floor() as i32) - 0.5) * 2.0,
        CartonTexture::Grid => {
            let cx = (dx / 12.0).floor() as i32;
            let cy = (dy / 12.0).floor() as i32;
            if (cx + cy).rem_euclid(2) == 0 { 1.0 } else { -1.0 }
        }
    }
}

/// Point du papier (u, v en unités d'écran depuis son centre, v vers le haut) → position (0..1, y vers le bas)
/// dans le négatif projeté. `None` hors des cache-bords du chevalet ou hors de l'image.
fn paper_to_neg(u: f32, v: f32, neg_aspect: f32, scale: f32, size: Vec2) -> Option<(f32, f32)> {
    let blades = size / 2.0 - Vec2::splat(BLADES_MARGIN);
    if u.abs() > blades.x || v.abs() > blades.y {
        return None;
    }
    let proj_h = PROJ_H1 * scale;
    let proj_w = proj_h * neg_aspect;
    let nx = 0.5 + u / proj_w;
    let ny = 0.5 - v / proj_h;
    if (0.0..1.0).contains(&nx) && (0.0..1.0).contains(&ny) {
        Some((nx, ny))
    } else {
        None
    }
}

/// Centre du pixel (i, j) de la grille du papier, en unités d'écran depuis le centre du papier.
fn grid_uv(i: u32, j: u32, w: u32, h: u32, size: Vec2) -> (f32, f32) {
    (
        ((i as f32 + 0.5) / w as f32 - 0.5) * size.x,
        (0.5 - (j as f32 + 0.5) / h as f32) * size.y,
    )
}

fn sample_bilinear_rgb(data: &[[f32; 3]], w: u32, h: u32, u: f32, v: f32) -> [f32; 3] {
    let u = u.clamp(0.0, w as f32 - 1.0);
    let v = v.clamp(0.0, h as f32 - 1.0);
    let (x0, y0) = (u.floor() as u32, v.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (u - x0 as f32, v - y0 as f32);
    let at = |x: u32, y: u32| data[(y * w + x) as usize];
    let mut out = [0.0; 3];
    for c in 0..3 {
        let top = at(x0, y0)[c] * (1.0 - fx) + at(x1, y0)[c] * fx;
        let bot = at(x0, y1)[c] * (1.0 - fx) + at(x1, y1)[c] * fx;
        out[c] = top * (1.0 - fy) + bot * fy;
    }
    out
}

/// Transmittance du négatif projeté à ce grandissement, rééchantillonnée dans la grille du papier
/// (0 là où il n'y a pas d'image : le porte-négatif et les cache-bords arrêtent la lumière).
fn project_neg(neg: &NegativeData, scale: f32, gw: u32, gh: u32, size: Vec2) -> (Vec<f32>, Vec<[f32; 3]>) {
    let aspect = neg.w as f32 / neg.h as f32;
    let color = !neg.trans_rgb.is_empty();
    let mut gray = vec![0.0_f32; (gw * gh) as usize];
    let mut rgb = if color { vec![[0.0_f32; 3]; (gw * gh) as usize] } else { Vec::new() };
    for j in 0..gh {
        for i in 0..gw {
            let (u, v) = grid_uv(i, j, gw, gh, size);
            if let Some((nx, ny)) = paper_to_neg(u, v, aspect, scale, size) {
                let x = nx * neg.w as f32 - 0.5;
                let y = ny * neg.h as f32 - 0.5;
                let k = (j * gw + i) as usize;
                gray[k] = sample_bilinear(&neg.trans, neg.w, neg.h, x, y);
                if color {
                    rgb[k] = sample_bilinear_rgb(&neg.trans_rgb, neg.w, neg.h, x, y);
                }
            }
        }
    }
    (gray, rgb)
}

/// Ancienne sauvegarde : grille alignée sur le négatif (image ajustée à 130×170) → grille du papier.
fn legacy_to_paper(src: &[f32], w: u32, h: u32, rect: Vec2, gw: u32, gh: u32) -> Vec<f32> {
    let mut out = vec![0.0_f32; (gw * gh) as usize];
    for j in 0..gh {
        for i in 0..gw {
            let (u, v) = grid_uv(i, j, gw, gh, LEGACY_PAPER);
            let (nx, ny) = (0.5 + u / rect.x, 0.5 - v / rect.y);
            if (0.0..1.0).contains(&nx) && (0.0..1.0).contains(&ny) {
                out[(j * gw + i) as usize] = sample_bilinear(src, w, h, nx * w as f32 - 0.5, ny * h as f32 - 0.5);
            }
        }
    }
    out
}

/// Voile de lumière (1 = pleine lumière, 0 = réservé) projeté sur l'image latente,
/// d'après la position, la transmission et la texture ACTUELLES des cartons.
/// Bords adoucis (pénombre de 8 unités). La texture est limitée à la résolution
/// de la carte de dose (256 px de large).
fn build_mask(
    w: u32,
    h: u32,
    proj_w: f32,
    size: Vec2,
    cartons: &[(Vec2, CartonShape, f32, CartonTexture)],
    masks: &[CustomMask],
    shutter: Option<f32>,
) -> Vec<f32> {
    let mut mask = vec![1.0_f32; (w * h) as usize];
    if cartons.is_empty() && shutter.is_none() {
        return mask;
    }
    let left = EASEL_CENTER.x - proj_w / 2.0;
    let blur = 8.0_f32;
    for j in 0..h {
        for i in 0..w {
            let (pu, pv) = grid_uv(i, j, w, h, size);
            let (wx, wy) = (EASEL_CENTER.x + pu, EASEL_CENTER.y + pv);
            let mut m = 1.0_f32;
            if let Some(f) = shutter {
                if f < 1.0 {
                    // le volet cache tout ce qui est à droite de son bord
                    let edge = left + f * proj_w;
                    let cover = ((wx - edge + blur) / (2.0 * blur)).clamp(0.0, 1.0);
                    m *= 1.0 - cover;
                }
            }
            for (c, shape, transmit, tex) in cartons {
                let cover = match shape {
                    CartonShape::Custom(k) => masks.get(*k).map_or(0.0, |mk| mk.cover_at(wx - c.x, wy - c.y)),
                    CartonShape::Disc | CartonShape::Card => {
                        let d = match shape {
                            CartonShape::Disc => ((wx - c.x).powi(2) + (wy - c.y).powi(2)).sqrt() - 45.0,
                            _ => {
                                let dx = (wx - c.x).abs() - 85.0;
                                let dy = (wy - c.y).abs() - 55.0;
                                dx.max(dy)
                            }
                        };
                        ((blur - d) / (2.0 * blur)).clamp(0.0, 1.0)
                    }
                };
                if cover > 0.0 {
                    // Le grain n'a d'effet qu'entre les extrêmes (opaque ou transparent)
                    let amp = 0.8 * transmit.min(1.0 - *transmit);
                    let tau = (transmit + amp * texture_value(*tex, wx - c.x, wy - c.y)).clamp(0.0, 1.0);
                    m *= 1.0 - cover * (1.0 - tau);
                }
            }
            mask[(j * w + i) as usize] = m;
        }
    }
    mask
}

// ---------- Chronomètres ----------

// Segments allumés par chiffre : bits a b c d e f g
const SEG_MASK: [u8; 10] = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111];

#[derive(Clone, Copy)]
struct TimerState {
    digits: [u8; 4],
    countdown: bool,
    hours: bool,
    colon_on: bool,
}

/// Temps à afficher pour une épreuve : (secondes, compte à rebours ?)
/// - exposition en cours : temps écoulé
/// - dans un bac : temps passé dans le bain
/// - en séchage : temps restant avant l'export
fn timer_value(p: &Print, en: &Enlarger, now: UnixMillis, drying_secs: u64) -> Option<(f32, bool)> {
    if let Some(r) = &en.running {
        if r.print_id == p.id {
            return Some((r.elapsed, false));
        }
    }
    match &p.state {
        PrintState::InBath { .. } => Some((p.displayed_bath_secs(now), false)),
        PrintState::Drying { .. } => p.export_remaining_secs(now, drying_secs).map(|s| (s, true)),
        _ => None,
    }
}

/// MM:SS jusqu'à 99:59, puis HH:MM.
fn timer_digits(secs: f32) -> ([u8; 4], bool) {
    let s = secs.max(0.0) as u32;
    if s >= 6000 {
        let h = (s / 3600).min(99);
        let m = (s % 3600) / 60;
        ([(h / 10) as u8, (h % 10) as u8, (m / 10) as u8, (m % 10) as u8], true)
    } else {
        let m = s / 60;
        let sec = s % 60;
        ([(m / 10) as u8, (m % 10) as u8, (sec / 10) as u8, (sec % 10) as u8], false)
    }
}

/// Ambre = temps écoulé · cyan = compte à rebours (séchage) · lilas = heures:minutes.
fn update_timers(
    lab: Res<Lab>,
    en: Res<Enlarger>,
    cfg: Res<Cfg>,
    sheets: Query<(&PaperSheet, &Transform), Without<TimerPart>>,
    mut parts: Query<(&TimerPart, &mut Sprite, &mut Transform), Without<PaperSheet>>,
) {
    let now = UnixMillis::now();
    // Feuilles dans un même bac : chronomètres décalés vers le bas pour rester lisibles.
    let mut in_bath: Vec<(u64, Bath, f32)> = Vec::new();
    for (sh, tr) in &sheets {
        if let Some(p) = lab.0.prints.iter().find(|p| p.id == sh.id) {
            if let PrintState::InBath { bath, .. } = p.state {
                in_bath.push((sh.id, bath, tr.translation.x));
            }
        }
    }
    in_bath.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    let mut level_of: HashMap<u64, usize> = HashMap::new();
    let mut assigned: Vec<(Bath, f32, usize)> = Vec::new();
    for &(id, bath, x) in &in_bath {
        let mut lvl = 0usize;
        while assigned.iter().any(|&(b, ax, al)| b == bath && al == lvl && (ax - x).abs() < 110.0) {
            lvl += 1;
        }
        assigned.push((bath, x, lvl));
        level_of.insert(id, lvl);
    }
    let mut states: HashMap<u64, Option<TimerState>> = HashMap::new();
    for p in &lab.0.prints {
        let st = timer_value(p, &en, now, cfg.0.drying_secs).map(|(secs, countdown)| {
            let (digits, hours) = timer_digits(secs);
            TimerState { digits, countdown, hours, colon_on: (secs as u32) % 2 == 0 }
        });
        states.insert(p.id, st);
    }

    for (part, mut sprite, mut tr) in &mut parts {
        let lvl = level_of.get(&part.paper_id).copied().unwrap_or(0);
        tr.translation.y = part.base_y - 46.0 * lvl as f32;
        let st = states.get(&part.paper_id).copied().flatten();
        let Some(st) = st else {
            sprite.color = Color::srgba(1.0, 0.6, 0.1, 0.0);
            continue;
        };
        let (r, g, b) = if st.hours {
            (0.8, 0.55, 1.0)
        } else if st.countdown {
            (0.3, 0.9, 1.0)
        } else {
            (1.0, 0.6, 0.1)
        };
        sprite.color = match part.kind {
            PartKind::Plate => Color::srgba(0.03, 0.03, 0.04, 0.88),
            PartKind::Colon => Color::srgba(r, g, b, if st.colon_on { 1.0 } else { 0.12 }),
            PartKind::Seg { slot, seg } => {
                let on = SEG_MASK[st.digits[slot] as usize] & (1 << seg) != 0;
                Color::srgba(r, g, b, if on { 1.0 } else { 0.10 })
            }
        };
    }
}

// ---------- Export haute résolution ----------

fn sample_bilinear(data: &[f32], w: u32, h: u32, u: f32, v: f32) -> f32 {
    let u = u.clamp(0.0, w as f32 - 1.0);
    let v = v.clamp(0.0, h as f32 - 1.0);
    let (x0, y0) = (u.floor() as u32, v.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (u - x0 as f32, v - y0 as f32);
    let at = |x: u32, y: u32| data[(y * w + x) as usize];
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bot = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bot * fy
}

/// Dimensions de l'épreuve exportée : format du papier (3:4), hauteur = celle du négatif, plafonnée.
fn export_dims(first_h: u32, size: Vec2) -> (u32, u32) {
    let mut oh = first_h.max(1);
    let mut ow = (oh as f32 * size.x / size.y).round() as u32;
    if ow > EXPORT_MAX_W {
        ow = EXPORT_MAX_W;
        oh = (ow as f32 * size.y / size.x).round() as u32;
    }
    (ow.max(1), oh.max(1))
}

fn sample_gray(img: &::image::GrayImage, x: f32, y: f32) -> f32 {
    let (w, h) = img.dimensions();
    let x = x.clamp(0.0, w as f32 - 1.0);
    let y = y.clamp(0.0, h as f32 - 1.0);
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |a: u32, b: u32| img.get_pixel(a, b).0[0] as f32;
    let top = p(x0, y0) * (1.0 - fx) + p(x1, y0) * fx;
    let bot = p(x0, y1) * (1.0 - fx) + p(x1, y1) * fx;
    top * (1.0 - fy) + bot * fy
}

fn sample_rgb8(img: &::image::RgbImage, x: f32, y: f32) -> [f32; 3] {
    let (w, h) = img.dimensions();
    let x = x.clamp(0.0, w as f32 - 1.0);
    let y = y.clamp(0.0, h as f32 - 1.0);
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let mut out = [0.0_f32; 3];
    for c in 0..3 {
        let p = |a: u32, b: u32| img.get_pixel(a, b).0[c] as f32;
        let top = p(x0, y0) * (1.0 - fx) + p(x1, y0) * fx;
        let bot = p(x0, y1) * (1.0 - fx) + p(x1, y1) * fx;
        out[c] = top * (1.0 - fy) + bot * fy;
    }
    out
}

/// Exposition d'un export : (chemin du négatif, carte de dose sur la grille du papier, filtration, grandissement).
type ExportDose = (String, Vec<f32>, Option<[f32; 3]>, f32);

/// Recompose l'épreuve en pleine résolution : pour chaque exposition, le négatif pleine résolution est
/// projeté sur le papier au grandissement utilisé, puis E += transmittance × dose (carte basse résolution agrandie).
fn export_full_res(p: &Print, lw: u32, lh: u32, doses: &[ExportDose]) -> Result<String, String> {
    let size = paper_units(p);
    if doses[0].2.is_some() {
        return export_full_res_color(p, lw, lh, doses);
    }
    let first_h = ::image::image_dimensions(&doses[0].0).map_err(|e| e.to_string())?.1;
    let (ow, oh) = export_dims(first_h, size);
    let mut energy = vec![0.0_f32; (ow * oh) as usize];

    for (path, dose, _, scale) in doses {
        let img = ::image::open(path).map_err(|e| e.to_string())?.to_luma8();
        let (iw, ih) = img.dimensions();
        let aspect = iw as f32 / ih as f32;
        for y in 0..oh {
            let pv = (0.5 - (y as f32 + 0.5) / oh as f32) * size.y;
            let dv = (y as f32 + 0.5) / oh as f32 * lh as f32 - 0.5;
            for x in 0..ow {
                let pu = ((x as f32 + 0.5) / ow as f32 - 0.5) * size.x;
                let Some((nx, ny)) = paper_to_neg(pu, pv, aspect, *scale, size) else { continue };
                let v = sample_gray(&img, nx * iw as f32 - 0.5, ny * ih as f32 - 0.5);
                let t = negative_transmittance(srgb_to_linear(v.round() as u8));
                let du = (x as f32 + 0.5) / ow as f32 * lw as f32 - 0.5;
                energy[(y * ow + x) as usize] += t * sample_bilinear(dose, lw, lh, du, dv);
            }
        }
    }

    let fog = p.white_secs * WHITE_LIGHT_E_PER_SEC + p.red_secs * RED_LIGHT_E_PER_SEC;
    let mut params = DevelopParams::for_developer_secs(p.developer_secs).with_wetness(0.0);
    params.dmax *= p.surface.dmax_factor();
    let gray: Vec<u8> = energy
        .iter()
        .enumerate()
        .map(|(k, e)| {
            let (x, y) = (k as u32 % ow, k as u32 / ow);
            let m = look::surface_mod(p.surface, (x as f32 + 0.5) / ow as f32 * p.size_cm[0], (y as f32 + 0.5) / oh as f32 * p.size_cm[1], 1.0);
            linear_to_srgb((reflectance(e + fog, &params) * m).clamp(0.0, 1.0))
        })
        .collect();

    let path = format!("epreuve_{}.png", p.id);

    if p.fixing_damage <= 0.0 {
        ::image::GrayImage::from_raw(ow, oh, gray)
            .ok_or_else(|| "dimensions incohérentes".to_string())?
            .save(&path)
            .map_err(|e| e.to_string())?;
    } else {
        let rgb: Vec<u8> = gray
            .iter()
            .flat_map(|&g| {
                let v = srgb_to_linear(g);
                let c = apply_fixing_damage([v, v, v], p.fixing_damage);
                [
                    linear_to_srgb(c[0]),
                    linear_to_srgb(c[1]),
                    linear_to_srgb(c[2]),
                ]
            })
            .collect();

        ::image::RgbImage::from_raw(ow, oh, rgb)
            .ok_or_else(|| "dimensions incohérentes".to_string())?
            .save(&path)
            .map_err(|e| e.to_string())?;
    }

    Ok(format!("{path} ({ow}x{oh})"))
}

/// Lance l'export dans un thread séparé pour ne pas figer le labo.
fn export_print(p: &Print, lat: &Latent, negs: &Negatives) {
    let doses: Vec<ExportDose> = lat
        .doses
        .iter()
        .filter_map(|d| {
            negs.0
                .get(d.frame)
                .and_then(|n| n.as_ref())
                .map(|n| (n.path.clone(), d.data.clone(), d.filt, d.scale))
        })
        .collect();
    if doses.is_empty() {
        println!("Cette épreuve est vierge : rien à exporter.");
        return;
    }
    let (w, h) = (lat.w, lat.h);
    let print = p.clone();
    println!("Export haute résolution en cours...");
    std::thread::spawn(move || match export_full_res(&print, w, h, &doses) {
        Ok(msg) => println!("Épreuve exportée : {msg}"),
        Err(e) => println!("Échec de l'export : {e}"),
    });
}

/// Export couleur en pleine résolution : E_canal = vitesse × T_canal(négatif) × filtre × dose.
fn export_full_res_color(p: &Print, lw: u32, lh: u32, doses: &[ExportDose]) -> Result<String, String> {
    let size = paper_units(p);
    let first_h = ::image::image_dimensions(&doses[0].0).map_err(|e| e.to_string())?.1;
    let (ow, oh) = export_dims(first_h, size);
    let mut energy = vec![[0.0_f32; 3]; (ow * oh) as usize];

    for (path, dose, filt, scale) in doses {
        let f = filt.unwrap_or([0.0; 3]);
        let ft = Filtration { c: f[0], m: f[1], y: f[2] }.transmittance();
        let img = ::image::open(path).map_err(|e| e.to_string())?.to_rgb8();
        let (iw, ih) = img.dimensions();
        let aspect = iw as f32 / ih as f32;
        for y in 0..oh {
            let pv = (0.5 - (y as f32 + 0.5) / oh as f32) * size.y;
            let dv = (y as f32 + 0.5) / oh as f32 * lh as f32 - 0.5;
            for x in 0..ow {
                let pu = ((x as f32 + 0.5) / ow as f32 - 0.5) * size.x;
                let Some((nx, ny)) = paper_to_neg(pu, pv, aspect, *scale, size) else { continue };
                let px = sample_rgb8(&img, nx * iw as f32 - 0.5, ny * ih as f32 - 0.5);
                let t = negative_transmittance_rgb([
                    srgb_to_linear(px[0].round() as u8),
                    srgb_to_linear(px[1].round() as u8),
                    srgb_to_linear(px[2].round() as u8),
                ]);
                let du = (x as f32 + 0.5) / ow as f32 * lw as f32 - 0.5;
                let d = sample_bilinear(dose, lw, lh, du, dv);
                let e = &mut energy[(y * ow + x) as usize];
                for c in 0..3 {
                    e[c] += PAPER_SPEED[c] * t[c] * ft[c] * d;
                }
            }
        }
    }

    let fog = ambient_fog_rgb(p.white_secs, p.red_secs);
    let mut params = color_params(p.developer_secs, 0.0);
    for q in params.iter_mut() {
        q.dmax *= p.surface.dmax_factor();
    }
    let mut raw: Vec<u8> = Vec::with_capacity((ow * oh * 3) as usize);
    for (k, e) in energy.iter().enumerate() {
        let (x, y) = (k as u32 % ow, k as u32 / ow);
        let m = look::surface_mod(p.surface, (x as f32 + 0.5) / ow as f32 * p.size_cm[0], (y as f32 + 0.5) / oh as f32 * p.size_cm[1], 1.0);
        let o = develop_rgb(*e, fog, &params);
        let rgb = apply_fixing_damage(
            [o[0] * m, o[1] * m, o[2] * m],
            p.fixing_damage,
        );

        raw.extend_from_slice(&[
            linear_to_srgb(rgb[0]),
            linear_to_srgb(rgb[1]),
            linear_to_srgb(rgb[2]),
        ]);
    }
    let path = format!("epreuve_{}.png", p.id);
    ::image::RgbImage::from_raw(ow, oh, raw)
        .ok_or_else(|| "dimensions incohérentes".to_string())?
        .save(&path)
        .map_err(|e| e.to_string())?;
    Ok(format!("{path} ({ow}x{oh}, couleur)"))
}

// ---------- Feuilles ----------

fn spawn_sheet(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    print: &Print,
    p: Vec2,
) -> Entity {
            let id = print.id;
            let size = paper_units(print);
            let gloss = print.surface.gloss();
            let reflection = if gloss > 0.0 {
                Some(images.add(rgba_image(
                    128,
                    128,
                    look::paper_reflection(128, 128, gloss * 0.25),
                )))
            } else {
                None
            };
            let mut sheet = commands.spawn((
                Sprite::from_color(Color::WHITE, size),
                Transform::from_xyz(p.x, p.y, 2.0 + id as f32 * 0.01),
                PaperSheet { id },
                Hotspot { kind: HotspotKind::Sheet, half: size / 2.0 },
            ));
            // Enfant : l'image qui apparaît dans le révélateur
            sheet.with_children(|parent| {
                // ombre portée sur le plan de travail
                parent.spawn((
                    Sprite::from_color(Color::srgba(0.0, 0.0, 0.0, 0.28), size),
                    Transform::from_xyz(5.0, -6.0, -0.5),
                ));
                // pinces à linge (visibles quand l'épreuve sèche)
                let peg_x = (size.x * 0.5 - 14.0).clamp(8.0, 45.0);
                for sx in [-peg_x, peg_x] {
                    parent.spawn((
                        Sprite::from_color(Color::srgba(0.72, 0.55, 0.32, 0.0), Vec2::new(10.0, 36.0)),
                        Transform::from_xyz(sx, size.y / 2.0 + 8.0, 0.5),
                        Peg { paper_id: id },
                    ));
                }
                parent.spawn((
                    Sprite {
                        color: Color::srgba(1.0, 1.0, 1.0, 0.0),
                        custom_size: Some(size),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 0.001),
                    PaperImage { id },
                ));
                // Reflet progressif du papier brillant.
                if let Some(reflection) = &reflection {
                    parent.spawn((
                        Sprite {
                            image: reflection.clone(),
                            custom_size: Some(Vec2::new(size.x, size.y * 0.35)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, size.y * 0.325, 0.6),
                    ));
                }

                // Chronomètre LED sous la feuille (z élevé : visible même dans le noir)
                let ty = -size.y / 2.0 - 24.0;
                let clear = Color::srgba(1.0, 0.6, 0.1, 0.0);
                parent.spawn((
                    Sprite::from_color(Color::srgba(0.03, 0.03, 0.04, 0.0), Vec2::new(104.0, 38.0)),
                    Transform::from_xyz(0.0, ty, 9.5),
                    TimerPart { paper_id: id, kind: PartKind::Plate, base_y: ty },
                ));
                let slots = [-36.0_f32, -13.0, 13.0, 36.0];
                let segs: [(f32, f32, f32, f32); 7] = [
                    (0.0, 11.0, 10.0, 3.0),
                    (6.5, 5.5, 3.0, 10.0),
                    (6.5, -5.5, 3.0, 10.0),
                    (0.0, -11.0, 10.0, 3.0),
                    (-6.5, -5.5, 3.0, 10.0),
                    (-6.5, 5.5, 3.0, 10.0),
                    (0.0, 0.0, 10.0, 3.0),
                ];
                for (slot, &sx) in slots.iter().enumerate() {
                    for (k, &(x, y, w, h)) in segs.iter().enumerate() {
                        parent.spawn((
                            Sprite::from_color(clear, Vec2::new(w, h)),
                            Transform::from_xyz(sx + x, ty + y, 9.51),
                            TimerPart { paper_id: id, kind: PartKind::Seg { slot, seg: k as u8 }, base_y: ty + y },
                        ));
                    }
                }
                for dy in [-6.0_f32, 6.0] {
                    parent.spawn((
                        Sprite::from_color(clear, Vec2::splat(4.0)),
                        Transform::from_xyz(0.0, ty + dy, 9.51),
                        TimerPart { paper_id: id, kind: PartKind::Colon, base_y: ty + dy },
                    ));
                }
            });
    sheet.id()
}

// ---------- Sauvegarde et reprise ----------

fn shape_id(s: CartonShape) -> u8 {
    match s {
        CartonShape::Disc => 0,
        CartonShape::Card => 1,
        CartonShape::Custom(_) => 2,
    }
}

fn spawn_frame_images(commands: &mut Commands, negs: &[Option<NegativeData>]) {
    for (i, n) in negs.iter().enumerate() {
        if let Some(neg) = n {
            let x = -350.0 + i as f32 * 140.0;
            commands.spawn((
                Sprite {
                    image: neg.preview.clone(),
                    custom_size: Some(fit(neg.w, neg.h, Vec2::new(112.0, 82.0))),
                    ..default()
                },
                Transform::from_xyz(x, 250.0, 3.0),
                FrameImage,
            ));
        }
    }
}

/// Démarre un projet depuis le menu : nouveau, ou reprise de la sauvegarde.
/// Politique de fermeture à la reprise :
/// - Strict   : les bains ont continué pendant l'absence (horloge murale).
/// - Tolérant : les épreuves en bac sont retirées à l'heure de la dernière sauvegarde.
/// Le séchage, lui, continue toujours. On reprend en lumière rouge.

/// Reconstruit une image latente à partir de ses données sauvegardées.
/// Les négatifs fournis servent uniquement à reconstruire les anciennes images couleur
/// qui ne disposent pas encore d'un fichier RGB.
fn restore_latent(
    l: LatentDisk,
    prints: &[Print],
    negatives: &[Option<NegativeData>],
) -> Latent {
    let (gw, gh, data, doses): (u32, u32, Vec<f32>, Vec<Dose>) = if l.paper_space {
        let doses = l
            .doses
            .into_iter()
            .enumerate()
            .map(|(k, (frame, d))| Dose {
                frame,
                scale: l.dose_scale.get(k).copied().unwrap_or(1.0)
                    * if l.geom_v2 { 1.0 } else { 20.0 * UNITS_PER_CM / PROJ_H1 },
                data: d,
                filt: l.dose_filt.get(k).copied().flatten(),
            })
            .collect();
        (l.w, l.h, l.data, doses)
    } else {
        // Ancienne sauvegarde : l'image remplissait le cadre 130×170 du papier.
        let (gw, gh) = grid_for(Vec2::new(15.0, 20.0) * UNITS_PER_CM);
        let rect = fit(l.w, l.h, Vec2::new(130.0, 170.0));
        let legacy_scale = rect.y / 200.0 * 20.0 * UNITS_PER_CM / PROJ_H1;
        let data = legacy_to_paper(&l.data, l.w, l.h, rect, gw, gh);
        let doses = l
            .doses
            .into_iter()
            .enumerate()
            .map(|(k, (frame, d))| Dose {
                frame,
                scale: legacy_scale,
                data: legacy_to_paper(&d, l.w, l.h, rect, gw, gh),
                filt: l.dose_filt.get(k).copied().flatten(),
            })
            .collect();
        (gw, gh, data, doses)
    };

    let mut rgb = l.rgb;

    // Compatibilité avec les anciennes sauvegardes couleur.
    if rgb.is_empty() && doses.iter().any(|d| d.filt.is_some()) {
        rgb = vec![[0.0; 3]; (gw * gh) as usize];

        for d in &doses {
            if let (Some(f), Some(Some(neg))) = (d.filt, negatives.get(d.frame)) {
                if !neg.trans_rgb.is_empty() {
                    let size_l = prints
                        .iter()
                        .find(|p| p.id == l.id)
                        .map(paper_units)
                        .unwrap_or(LEGACY_PAPER);

                    let (_, t_rgb) = project_neg(neg, d.scale, gw, gh, size_l);

                    expose_rgb(
                        &mut rgb,
                        &t_rgb,
                        Some(d.data.as_slice()),
                        &Filtration { c: f[0], m: f[1], y: f[2] },
                        1.0,
                        1.0,
                    );
                }
            }
        }
    }

    Latent {
        w: gw,
        h: gh,
        data,
        rgb,
        doses,
    }
}

#[allow(clippy::too_many_arguments)]
fn begin_project(
    mut commands: Commands,
    mut start: ResMut<StartRequest>,
    menu: Res<MenuState>,
    mut pending: ResMut<PendingSave>,
    mut lab: ResMut<Lab>,
    mut cfg: ResMut<Cfg>,
    mut latents: ResMut<Latents>,
    mut selected: ResMut<SelectedFrame>,
    mut en: ResMut<Enlarger>,
    mut easel: ResMut<Easel>,
    mut light: ResMut<LabLight>,
    mut cartons: Query<(&mut Transform, &Carton, &mut CartonStyle)>,
    mut negs: ResMut<Negatives>,
    mut images: ResMut<Assets<Image>>,
    mut target: ResMut<CameraTarget>,
    mut requests: ResMut<Requests>,
) {
    let Some(kind) = start.0.take() else { return };

    match kind {
        StartKind::New => {
            // Récupération de l'album du projet précédent, s'il existe.
            let (album_prints, album_order) = if let Some((sf, disk)) = pending.0.take() {
                // Recharger les anciens négatifs pour les éventuelles
                // reconstructions des images couleur des anciennes sauvegardes.
                let old_negatives: Vec<Option<NegativeData>> = (0..FRAME_COUNT)
                    .map(|i| {
                        sf.paths
                            .get(i)
                            .cloned()
                            .flatten()
                            .and_then(|p| {
                                load_negative(
                                    &p,
                                    &mut images,
                                    sf.project.mode == Mode::Color,
                                )
                            })
                    })
                    .collect();

                // Ne conserver que les épreuves rangées dans l'album.
                let album_prints: Vec<Print> = sf
                    .project
                    .prints
                    .iter()
                    .filter(|p| p.stored)
                    .cloned()
                    .collect();

                // Conserver l'ordre de rangement.
                let mut album_order: Vec<u64> = sf
                    .project
                    .album_order
                    .iter()
                    .copied()
                    .filter(|id| album_prints.iter().any(|p| p.id == *id))
                    .collect();

                // Compléter l'ordre pour les anciennes sauvegardes
                // qui ne possédaient pas encore album_order.
                for print in &album_prints {
                    if !album_order.contains(&print.id) {
                        album_order.push(print.id);
                    }
                }

                // Restaurer uniquement les images latentes des épreuves rangées.
                for l in disk {
                    let id = l.id;
                    if album_prints.iter().any(|p| p.id == id) {
                        let latent = restore_latent(
                            l,
                            &album_prints,
                            &old_negatives,
                        );
                        latents.0.insert(id, latent);
                    }
                }

                (album_prints, album_order)
            } else {
                (Vec::new(), Vec::new())
            };

            // Charger ensuite les négatifs du nouveau projet.
            let paths: Vec<Option<String>> =
                menu.selected
                    .iter()
                    .filter_map(|&i| menu.images.get(i).cloned())
                    .map(Some)
                    .collect();

            negs.0 = (0..FRAME_COUNT)
                .map(|i| {
                    paths
                        .get(i)
                        .cloned()
                        .flatten()
                        .and_then(|p| {
                            load_negative(
                                &p,
                                &mut images,
                                menu.mode == Mode::Color,
                            )
                        })
                })
                .collect();

            spawn_frame_images(&mut commands, &negs.0);

            // Créer le nouveau projet avec l'album conservé.
            lab.0 = Project::new("Nouveau projet", menu.mode);
            lab.0.prints = album_prints;
            lab.0.album_order = album_order;

            cfg.0 = Settings {
                close_policy: menu.policy,
                drying_secs: menu.dry_secs,
            };

            selected.0 = if negs.0.first().map_or(false, |n| n.is_some()) {
                Some(0)
            } else {
                None
            };

            println!(
                "Nouveau projet ({:?}) : {} épreuve(s) conservée(s) dans l'album, séchage {} s, fermeture {:?}.",
                menu.mode,
                lab.0.prints.len(),
                menu.dry_secs,
                menu.policy
            );
        }

        StartKind::Resume => {
            let Some((sf, disk)) = pending.0.take() else {
                println!("Aucune sauvegarde à reprendre.");
                return;
            };
            let mut settings = sf.settings.clone();
            settings.close_policy = menu.policy; // le choix du menu l'emporte
            cfg.0 = settings;
            negs.0 = (0..FRAME_COUNT)
                .map(|i| {
                    sf.paths
                        .get(i)
                        .cloned()
                        .flatten()
                        .and_then(|p| load_negative(&p, &mut images, sf.project.mode == Mode::Color))
                })
                .collect();
            spawn_frame_images(&mut commands, &negs.0);

            let SaveFile {
                saved_at,
                project,
                selected: sel,
                scale,
                secs,
                sheets,
                easel: easel_id,
                cartons: carton_saves,
                filt: saved_filt,
                ..
            } = sf;
            let now = UnixMillis::now();
            let tolerant = cfg.0.close_policy == ClosePolicy::Tolerant;

            lab.0 = project;
            lab.0.closed_at = None;

            for s in &sheets {
                let mut pos = Vec2::new(s.x, s.y);
                if tolerant {
                    if let Some(p) = lab.0.prints.iter_mut().find(|p| p.id == s.id) {
                        if let PrintState::InBath { bath, .. } = p.state.clone() {
                            p.leave_bath(saved_at); // temps figé à la fermeture
                            pos = Vec2::new(slot_x(bath, (s.id % 3) as usize), TRAY_Y - 190.0);
                        }
                    }
                }
                let Some(pr) = lab.0.prints.iter().find(|p| p.id == s.id).cloned() else { continue };
                let e = spawn_sheet(&mut commands, &mut images, &pr, pos);
                if easel_id == Some(s.id) {
                    easel.0 = Some((e, s.id));
                }
            }

            for l in disk {
                let id = l.id;
                let latent = restore_latent(l, &lab.0.prints, &negs.0);
                latents.0.insert(id, latent);
            }

            for (mut t, c, mut st) in &mut cartons {
                for cs in &carton_saves {
                    if cs.shape == shape_id(c.0) {
                        t.translation.x = cs.x;
                        t.translation.y = cs.y;
                        st.transmit = cs.transmit.clamp(0.0, 1.0);
                        st.texture = CartonTexture::from_id(cs.texture);
                        st.motion = MotionKind::from_id(cs.motion);
                    }
                }
            }
            for cs in carton_saves {
                if cs.shape == 2 && cs.path.is_some() {
                    requests.pending_customs.push(cs);
                }
            }
            selected.0 = sel;
            en.scale = scale;
            en.secs = secs;
            en.filt = Filtration { c: saved_filt[0], m: saved_filt[1], y: saved_filt[2] }.clamped();
            light.0 = Light::Red;

            println!(
                "Projet repris : {} épreuve(s), fermé depuis {:.0} s. {}",
                lab.0.prints.len(),
                saved_at.secs_until(now),
                if tolerant {
                    "Mode tolérant : les épreuves en bac ont été retirées, temps figé."
                } else {
                    "Mode strict : les bains ont continué pendant ton absence."
                }
            );
        }
    }
    target.zone = 0;
    target.menu = false;
}

/// Sauvegarde automatique toutes les 5 s. Elle sert aussi d'heure de fermeture :
/// au pire, 5 s d'imprécision pour le mode tolérant.
#[allow(clippy::too_many_arguments)]
fn autosave(
    time: Res<Time>,
    mut acc: Local<f32>,
    mut dirty: Local<bool>,
    persist: Res<Persist>,
    lab: Res<Lab>,
    cfg: Res<Cfg>,
    latents: Res<Latents>,
    negs: Res<Negatives>,
    selected: Res<SelectedFrame>,
    en: Res<Enlarger>,
    easel: Res<Easel>,
    sheets: Query<(&Transform, &PaperSheet)>,
    cartons: Query<(&Transform, &Carton, &CartonStyle, Option<&CustomCarton>)>,
    target: Res<CameraTarget>,
    mut requests: ResMut<Requests>,
) {
    if target.menu {
        return; // rien à sauvegarder tant qu'aucun projet n'est démarré
    }
    if latents.is_changed() {
        *dirty = true;
    }
    *acc += time.delta_secs();
    let force = std::mem::take(&mut requests.save_now);
    if *acc < 5.0 && !force {
        return;
    }
    *acc = 0.0;
    if force {
        *dirty = true;
    }

    if *dirty {
        let disk: Vec<LatentDisk> = latents
            .0
            .iter()
            .map(|(id, l)| LatentDisk {
                id: *id,
                w: l.w,
                h: l.h,
                data: l.data.clone(),
                rgb: l.rgb.clone(),
                doses: l.doses.iter().map(|d| (d.frame, d.data.clone())).collect(),
                dose_filt: l.doses.iter().map(|d| d.filt).collect(),
                dose_scale: l.doses.iter().map(|d| d.scale).collect(),
                paper_space: true,
                geom_v2: true,
            })
            .collect();
        if let Err(e) = persist::write_latents(&persist.dir, &disk) {
            println!("Sauvegarde impossible : {e}");
            return;
        }
        *dirty = false;
    }

    let save = SaveFile {
        version: SAVE_VERSION,
        saved_at: UnixMillis::now(),
        project: lab.0.clone(),
        settings: cfg.0.clone(),
        paths: negs.0.iter().map(|n| n.as_ref().map(|n| n.path.clone())).collect(),
        selected: selected.0,
        scale: en.scale,
        secs: en.secs,
        filt: [en.filt.c, en.filt.m, en.filt.y],
        sheets: sheets
            .iter()
            .map(|(t, s)| SheetSave { id: s.id, x: t.translation.x, y: t.translation.y })
            .collect(),
        easel: easel.0.map(|(_, id)| id),
        cartons: cartons
            .iter()
            .map(|(t, c, st, cc)| CartonSave {
                path: cc.map(|c| c.path.clone()),
                shape: shape_id(c.0),
                x: t.translation.x,
                y: t.translation.y,
                transmit: st.transmit,
                texture: st.texture.id(),
                motion: st.motion.id(),
            })
            .collect(),
        latents: latents
            .0
            .iter()
            .map(|(id, l)| LatentMeta {
                id: *id,
                w: l.w,
                h: l.h,
                dose_frames: l.doses.iter().map(|d| d.frame).collect(),
                dose_filt: l.doses.iter().map(|d| d.filt).collect(),
                dose_scale: l.doses.iter().map(|d| d.scale).collect(),
                paper_space: true,
                geom_v2: true,
            })
            .collect(),
    };
    if let Err(e) = persist::write_project(&persist.dir, &save) {
        println!("Sauvegarde impossible : {e}");
    } else {
        // Le JSON ne référence plus ces épreuves : on peut effacer leurs fichiers.
        for (id, _) in requests.retired.drain(..) {
            persist::remove_latent(&persist.dir, id);
        }
    }
}

/// Clic DROIT sur une épreuve :
/// - accrochée et sèche : la décroche (elle passe dans la main), l'exporte en PNG ;
/// - accrochée mais humide : indique le temps restant ;
/// - déjà décrochée : relance l'export.
#[allow(clippy::too_many_arguments)]
fn unhang_or_reexport(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    hotspots: Query<(Entity, &Transform, &Hotspot)>,
    sheets: Query<&PaperSheet>,
    mut lab: ResMut<Lab>,
    cfg: Res<Cfg>,
    latents: Res<Latents>,
    negs: Res<Negatives>,
    mut dragging: ResMut<Dragging>,
) {
    if !mouse.just_pressed(MouseButton::Right) || dragging.0.is_some() {
        return;
    }
    let Some(p) = cursor_world(&windows, &cams) else { return };
    let mut hit: Option<Entity> = None;
    for (e, t, h) in &hotspots {
        if h.kind == HotspotKind::Sheet && inside(p, t.translation.truncate(), h.half) {
            hit = Some(e);
        }
    }
    let Some(entity) = hit else { return };
    let id = sheets.get(entity).map(|s| s.id).unwrap_or(0);
    let now = UnixMillis::now();
    let Some(pr) = lab.0.prints.iter_mut().find(|p| p.id == id) else { return };

    match pr.state {
        PrintState::Drying { .. } => match pr.take_down(now, cfg.0.drying_secs) {
            Ok(()) => {
                match latents.0.get(&id) {
                    Some(lat) => export_print(pr, lat, &negs),
                    None => println!("Cette épreuve est vierge : rien à exporter."),
                }
                println!("Épreuve {id} décrochée. Clique pour la poser sur la table.");
                dragging.0 = Some(entity);
                dragging.1 = false;
            }
            Err(r) => println!("Encore humide : {:.0} s avant de pouvoir la décrocher.", r.ceil()),
        },
        PrintState::Finished => match latents.0.get(&id) {
            Some(lat) => export_print(pr, lat, &negs),
            None => println!("Cette épreuve est vierge : rien à exporter."),
        },
        _ => {}
    }
}

// ---------- Mode d'emploi (menu d'accueil) ----------

#[derive(Component)]
struct HelpItem;

fn spawn_help_label(commands: &mut Commands, images: &mut Assets<Image>, text: &str, pos: Vec3, scale: u32, color: [u8; 4]) {
    let (w, h, data) = font::render_text(text, scale, color);
    let handle = images.add(rgba_image(w, h, data));
    commands.spawn((
        Sprite { image: handle, custom_size: Some(Vec2::new(w as f32, h as f32)), ..default() },
        Transform::from_xyz(pos.x.round(), pos.y.round(), pos.z),
        HelpItem,
    ));
}

fn build_help(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    page: usize,
    language: preferences::Language,
) {
        let pages = match language {
        preferences::Language::French => help::PAGES,
        preferences::Language::English => help::PAGES_EN,
    };

let (title, lines) = pages[page];
let n = pages.len();
    commands.spawn((
        Sprite::from_color(Color::srgba(0.04, 0.05, 0.08, 0.99), ZONE_SIZE),
        Transform::from_xyz(MENU_X, 0.0, 30.0),
        HelpItem,
    ));
    let heading = match language {
        preferences::Language::French => "MODE D'EMPLOI",
        preferences::Language::English => "USER GUIDE",
    };
    spawn_help_label(commands, images, &format!("{heading} - {title}"), Vec3::new(MENU_X, 320.0, 30.1), 3, [255, 210, 120, 255]);
    spawn_help_label(commands, images, &format!("PAGE {}/{}", page + 1, n), Vec3::new(MENU_X + 560.0, 342.0, 30.1), 2, [150, 150, 160, 255]);
    for (k, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let (text, color) = match line.strip_prefix("# ") {
            Some(t) => (t, [255, 210, 120, 255]),
            None => (*line, [225, 225, 225, 255]),
        };
        let y = 278.0 - k as f32 * 22.0;
        let w = font::text_size(text, 2).0 as f32;
        spawn_help_label(commands, images, text, Vec3::new(MENU_X - 580.0 + w / 2.0, y, 30.1), 2, color);
    }
    let (prev, close, next) = match language {
        preferences::Language::French => ("< PRECEDENT", "FERMER", "SUIVANT >"),
        preferences::Language::English => ("< PREVIOUS", "CLOSE", "NEXT >"),
    };

    for (kind, label, x, w) in [
        (HotspotKind::HelpPrev, prev, -300.0_f32, 190.0_f32),
        (HotspotKind::HelpClose, close, 0.0, 150.0),
        (HotspotKind::HelpNext, next, 300.0, 190.0),
    ] {        
        let enabled = match kind {
            HotspotKind::HelpPrev => page > 0,
            HotspotKind::HelpNext => page + 1 < n,
            _ => true,
        };
        commands.spawn((
            Sprite::from_color(if enabled { Color::srgb(0.20, 0.20, 0.25) } else { Color::srgb(0.10, 0.10, 0.12) }, Vec2::new(w, 32.0)),
            Transform::from_xyz(MENU_X + x, -335.0, 30.1),
            Hotspot { kind, half: Vec2::new(w / 2.0, 16.0) },
            HelpItem,
        ));
        let col = if enabled { [240, 240, 240, 255] } else { [90, 90, 100, 255] };
        spawn_help_label(commands, images, label, Vec3::new(MENU_X + x, -335.0, 30.2), 2, col);
    }
}

/// Mode d'emploi : pages navigables (boutons, flèches gauche/droite), Échap ou clic droit pour fermer.
#[allow(clippy::too_many_arguments)]
fn help_system(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    items: Query<Entity, With<HelpItem>>,
    buttons: Query<(&Transform, &Hotspot), With<HelpItem>>,
    mut requests: ResMut<Requests>,
    target: Res<CameraTarget>,
    language: Res<preferences::Language>,
    mut page: Local<usize>,
) {
    let open_req = std::mem::take(&mut requests.open_help);
    let n = match *language {
        preferences::Language::French => help::PAGES.len(),
        preferences::Language::English => help::PAGES_EN.len(),
    };
    let mut rebuild = false;
    let mut close = false;

    if requests.help_open && language.is_changed() {
        rebuild = true;
    }
    if requests.help_open && !target.menu {
        close = true;
    }
    if open_req && !requests.help_open && target.menu {
        requests.help_open = true;
        *page = 0;
        rebuild = true;
    }
    if !requests.help_open {
        return;
    }
    if keys.just_pressed(KeyCode::ArrowRight) && *page + 1 < n {
        *page += 1;
        rebuild = true;
    }
    if keys.just_pressed(KeyCode::ArrowLeft) && *page > 0 {
        *page -= 1;
        rebuild = true;
    }
    if keys.just_pressed(KeyCode::Escape) || mouse.just_pressed(MouseButton::Right) {
        close = true;
    }
    if !open_req && !close && mouse.just_pressed(MouseButton::Left) {
        if let Some(p) = cursor_world(&windows, &cams) {
            for (t, h) in &buttons {
                if !inside(p, t.translation.truncate(), h.half) {
                    continue;
                }
                match h.kind {
                    HotspotKind::HelpPrev if *page > 0 => {
                        *page -= 1;
                        rebuild = true;
                    }
                    HotspotKind::HelpNext if *page + 1 < n => {
                        *page += 1;
                        rebuild = true;
                    }
                    HotspotKind::HelpClose => close = true,
                    _ => {}
                }
            }
        }
    }
    if close {
        for e in &items {
            commands.entity(e).despawn();
        }
        requests.help_open = false;
        return;
    }
    if rebuild {
        for e in &items {
            commands.entity(e).despawn();
        }
        build_help(&mut commands, &mut images, *page, *language);
    }
}

// ---------- Choix du papier, cartons importés, retour à l'accueil ----------

/// Format, sens et surface de la prochaine feuille prise dans la boîte.
#[derive(Clone, Copy, PartialEq)]
struct PaperChoice {
    fmt: usize,
    landscape: bool,
    surface: Surface,
}

impl Default for PaperChoice {
    fn default() -> Self {
        Self { fmt: 3, landscape: false, surface: Surface::Glossy }
    }
}

impl PaperChoice {
    fn size_cm(&self) -> [f32; 2] {
        let (w, h) = FORMATS[self.fmt];
        if self.landscape {
            [h, w]
        } else {
            [w, h]
        }
    }

    fn format_name(&self) -> String {
        let (w, h) = FORMATS[self.fmt];
        format!("{}X{}", w as i32, h as i32)
    }
}

#[derive(Resource)]
struct PaperLabels(Vec<Handle<Image>>);

#[derive(Resource)]
struct MenuDyn {
    resume: Handle<Image>,
    when: Handle<Image>,
}

#[derive(Component)]
struct FrameImage;

#[derive(Component)]
struct ImportItem;

/// Carton importé : mémorise le fichier d'origine pour la sauvegarde.
#[derive(Component)]
struct CustomCarton {
    path: String,
}

/// Masque d'un carton importé : part de lumière bloquée (0..1) sur une grille, et taille à l'écran.
struct CustomMask {
    w: u32,
    h: u32,
    cover: Vec<f32>,
    size: Vec2,
}

impl CustomMask {
    fn cover_at(&self, dx: f32, dy: f32) -> f32 {
        let u = dx / self.size.x + 0.5;
        let v = 0.5 - dy / self.size.y;
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
            return 0.0;
        }
        sample_bilinear(&self.cover, self.w, self.h, u * self.w as f32 - 0.5, v * self.h as f32 - 0.5)
    }
}

#[derive(Resource, Default)]
struct CustomMasks(Vec<CustomMask>);

fn paper_labels_system(
    requests: Res<Requests>,
    labels: Option<Res<PaperLabels>>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<Option<(PaperChoice, preferences::Language)>>,
    language: Res<preferences::Language>,
) {
    let Some(labels) = labels else { return };

    let key = (requests.paper, *language);
    if *last == Some(key) {
        return;
    }
    *last = Some(key);

    let c = requests.paper;
    let en = *language == preferences::Language::English;

    let texts = [
        format!("FORMAT: {} CM", c.format_name()),
        format!(
            "{}: {}",
            if en { "ORIENT" } else { "SENS" },
            if c.landscape {
                if en { "LANDSCAPE" } else { "PAYSAGE" }
            } else if en {
                "PORTRAIT"
            } else {
                "PORTRAIT"
            }
        ),
        format!(
            "SURFACE: {}",
            c.surface.name(en)
        ),
    ];

    for (handle, text) in labels.0.iter().zip(texts.iter()) {
        let (w, h, d) =
            font::render_text(&format!("{:^22}", text), 2, [235, 225, 200, 255]);

        if let Some(mut img) = images.get_mut(handle) {
            *img = rgba_image(w, h, d);
        }
    }
}

fn menu_resume_refresh(
    menu: Res<MenuState>,
    language: Res<preferences::Language>,
    dyn_labels: Option<Res<MenuDyn>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(dyn_labels) = dyn_labels else { return };

    if !menu.is_changed() && !language.is_changed() {
        return;
    }

    let en = *language == preferences::Language::English;

    let (a, b) = match menu.existing {
        Some((n, ago)) => {
            if en {
                (
                    format!("RESUME: {n} PRINT(S)"),
                    format!("SAVED {}", fmt_ago(ago)),
                )
            } else {
                (
                    format!("REPRENDRE: {n} EPREUVE(S)"),
                    format!("SAUVEGARDE IL Y A {}", fmt_ago(ago)),
                )
            }
        }
        None => (
            if en {
                "NO SAVED PROJECT".to_string()
            } else {
                "AUCUNE SAUVEGARDE".to_string()
            },
            String::new(),
        ),
    };

    for (handle, text, width) in [
        (&dyn_labels.resume, a, 28usize),
        (&dyn_labels.when, b, 34usize),
    ] {
        let (w, h, d) =
            font::render_text(&format!("{:^width$}", text), 2, [235, 225, 200, 255]);

        if let Some(mut img) = images.get_mut(handle) {
            *img = rgba_image(w, h, d);
        }
    }
}
/// Lit une image et en tire un masque : transparence (PNG) = lumière qui passe ; sans transparence,
/// le noir bloque la lumière et le blanc la laisse passer.
fn import_carton(path: &str) -> Result<(CustomMask, Vec<u8>), String> {
    let img = ::image::open(path).map_err(|e| e.to_string())?.to_rgba8();
    let (w0, h0) = img.dimensions();
    let img = if w0.max(h0) > 256 {
        let k = 256.0 / w0.max(h0) as f32;
        ::image::imageops::resize(
            &img,
            ((w0 as f32 * k).round() as u32).max(1),
            ((h0 as f32 * k).round() as u32).max(1),
            ::image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };
    let (w, h) = img.dimensions();
    let has_alpha = img.pixels().any(|p| p.0[3] < 250);
    let cover: Vec<f32> = img
        .pixels()
        .map(|p| {
            let [r, g, b, a] = p.0;
            if has_alpha {
                a as f32 / 255.0
            } else {
                1.0 - (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
            }
        })
        .collect();
    let rgba: Vec<u8> = cover.iter().flat_map(|c| [15u8, 15, 18, (c.clamp(0.0, 1.0) * 235.0) as u8]).collect();
    let size = fit(w, h, Vec2::new(200.0, 200.0));
    Ok((CustomMask { w, h, cover, size }, rgba))
}

fn spawn_custom_carton(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    masks: &mut CustomMasks,
    path: &str,
    pos: Vec2,
    style: CartonStyle,
) -> Result<(), String> {
    let (mask, rgba) = import_carton(path)?;
    let idx = masks.0.len();
    let size = mask.size;
    let handle = images.add(rgba_image(mask.w, mask.h, rgba));
    masks.0.push(mask);
    commands.spawn((
        Sprite { image: handle, custom_size: Some(size), ..default() },
        Transform::from_xyz(pos.x, pos.y, 6.0),
        Carton(CartonShape::Custom(idx)),
        style,
        MotionState(Vec2::ZERO),
        Hotspot { kind: HotspotKind::Carton(CartonShape::Custom(idx)), half: size / 2.0 },
        CustomCarton { path: path.to_string() },
    ));
    Ok(())
}

/// Recrée à la reprise d'un projet les cartons importés qu'il contenait.
fn spawn_pending_customs(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut requests: ResMut<Requests>,
    mut masks: ResMut<CustomMasks>,
) {
    if requests.pending_customs.is_empty() {
        return;
    }
    let list = std::mem::take(&mut requests.pending_customs);
    for cs in list {
        let Some(path) = cs.path.clone() else { continue };
        let style = CartonStyle {
            transmit: cs.transmit.clamp(0.0, 1.0),
            texture: CartonTexture::from_id(cs.texture),
            motion: MotionKind::from_id(cs.motion),
        };
        if let Err(e) = spawn_custom_carton(&mut commands, &mut images, &mut masks, &path, Vec2::new(cs.x, cs.y), style) {
            println!("Carton importé introuvable ({path}) : {e}");
        }
    }
}

const IMPORT_ROWS: usize = 12;

fn spawn_import_label(commands: &mut Commands, images: &mut Assets<Image>, text: &str, pos: Vec3, scale: u32, color: [u8; 4]) {
    let (w, h, data) = font::render_text(text, scale, color);
    let handle = images.add(rgba_image(w, h, data));
    commands.spawn((
        Sprite { image: handle, custom_size: Some(Vec2::new(w as f32, h as f32)), ..default() },
        Transform::from_xyz(pos.x.round(), pos.y.round(), pos.z),
        ImportItem,
    ));
}

fn build_import_overlay(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    files: &[String],
    language: preferences::Language,
) {
    let zx = ZONE_SPACING;
    let en = language == preferences::Language::English;

    commands.spawn((
        Sprite::from_color(Color::srgba(0.04, 0.04, 0.06, 0.97), ZONE_SIZE),
        Transform::from_xyz(zx, 0.0, 20.0),
        ImportItem,
    ));

    let cream = [235, 225, 200, 255];

    spawn_import_label(
        commands, images,
        if en { "IMPORT A MASK" } else { "IMPORTER UN CARTON" },
        Vec3::new(zx, 320.0, 21.0), 3, cream,
    );

    spawn_import_label(
        commands, images,
        if en {
            "TRANSPARENT PNG: OPAQUE = LIGHT BLOCKED"
        } else {
            "PNG AVEC TRANSPARENCE: OPAQUE = LUMIERE BLOQUEE"
        },
        Vec3::new(zx, 285.0, 21.0), 2, [180, 175, 160, 255],
    );

    spawn_import_label(
        commands, images,
        if en {
            "NO TRANSPARENCY: BLACK = LIGHT BLOCKED"
        } else {
            "SANS TRANSPARENCE: NOIR = LUMIERE BLOQUEE"
        },
        Vec3::new(zx, 264.0, 21.0), 2, [180, 175, 160, 255],
    );

    if files.is_empty() {
        spawn_import_label(
            commands, images,
            if en {
                "CARTONS/ FOLDER IS EMPTY: ADD PNG OR JPG IMAGES"
            } else {
                "LE DOSSIER CARTONS/ EST VIDE: AJOUTES-Y DES IMAGES PNG OU JPG"
            },
            Vec3::new(zx, 100.0, 21.0), 2, cream,
        );
    }

    for (i, name) in files.iter().take(IMPORT_ROWS).enumerate() {
        let y = 225.0 - i as f32 * 38.0;

        commands.spawn((
            Sprite::from_color(Color::srgb(0.20, 0.20, 0.25), Vec2::new(560.0, 32.0)),
            Transform::from_xyz(zx, y, 21.0),
            Hotspot {
                kind: HotspotKind::ImportRow(i),
                half: Vec2::new(280.0, 16.0),
            },
            ImportItem,
        ));

        let shown: String = name.chars().take(40).collect();
        spawn_import_label(
            commands, images, &shown,
            Vec3::new(zx, y, 21.1), 2, [240, 240, 240, 255],
        );
    }

    if files.len() > IMPORT_ROWS {
        let more = if en {
            format!("... AND {} MORE NOT SHOWN", files.len() - IMPORT_ROWS)
        } else {
            format!("... ET {} AUTRE(S) NON AFFICHE(S)", files.len() - IMPORT_ROWS)
        };

        spawn_import_label(
            commands, images, &more,
            Vec3::new(zx, -250.0, 21.0), 2, cream,
        );
    }

    spawn_import_label(
        commands,
        images,
        if en {
            "CLICK A FILE TO IMPORT  -  ESC OR CLICK OUTSIDE: CLOSE"
        } else {
            "CLIC SUR UN FICHIER POUR L'IMPORTER  -  ECHAP OU CLIC AILLEURS: FERMER"
        },
        Vec3::new(zx, -338.0, 21.0),
        2,
        [180, 175, 160, 255],
    );
}

/// Fenêtre d'import de cartons : liste des images du dossier `cartons/`.
#[allow(clippy::too_many_arguments)]
fn import_system(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    items: Query<Entity, With<ImportItem>>,
    rows: Query<(&Transform, &Hotspot), With<ImportItem>>,
    mut requests: ResMut<Requests>,
    mut masks: ResMut<CustomMasks>,
    target: Res<CameraTarget>,
    language: Res<preferences::Language>,
    mut files: Local<Vec<String>>,
) {
    let zx = ZONE_SPACING;
    let open_req = std::mem::take(&mut requests.open_import);
    let mut close = false;
    if requests.import_open && (target.zone != 1 || target.menu) {
        close = true;
    }
    
    if requests.import_open && !close && language.is_changed() {
    for e in &items {
        commands.entity(e).despawn();
        }
        build_import_overlay(&mut commands, &mut images, &files, *language);
        return;
    }

    if open_req && !requests.import_open && !requests.gallery_open && !target.menu {
        let _ = std::fs::create_dir_all("cartons");
        let mut found: Vec<String> = std::fs::read_dir("cartons")
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        let lower = name.to_lowercase();
                        if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                            Some(name)
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        found.sort();
        *files = found;
        requests.import_open = true;
        build_import_overlay(&mut commands, &mut images, &files, *language);
        return;
    }
    if !requests.import_open {
        return;
    }
    if !close && (keys.just_pressed(KeyCode::Escape) || mouse.just_pressed(MouseButton::Right)) {
        close = true;
    }
    if !close && mouse.just_pressed(MouseButton::Left) {
        let mut hit: Option<usize> = None;
        if let Some(p) = cursor_world(&windows, &cams) {
            for (t, h) in &rows {
                if let HotspotKind::ImportRow(i) = h.kind {
                    if inside(p, t.translation.truncate(), h.half) {
                        hit = Some(i);
                    }
                }
            }
        }
        if let Some(name) = hit.and_then(|i| files.get(i)) {
            let path = format!("cartons/{name}");
            let style = CartonStyle { transmit: 0.0, texture: CartonTexture::Plain, motion: MotionKind::Fixed };
            match spawn_custom_carton(&mut commands, &mut images, &mut masks, &path, Vec2::new(zx - 330.0, -250.0), style) {
                Ok(()) => println!("Carton importé : {name}. Déplace-le à la souris (Suppr. pour le retirer)."),
                Err(e) => println!("Import impossible ({name}) : {e}"),
            }
        }
        close = true;
    }
    if close {
        for e in &items {
            commands.entity(e).despawn();
        }
        requests.import_open = false;
    }
}

/// Retour à l'accueil : sauvegarde, remise à zéro de la scène, puis relecture de la sauvegarde pour « REPRENDRE ».
#[allow(clippy::too_many_arguments)]
fn go_home(
    mut commands: Commands,
    mut requests: ResMut<Requests>,
    mut lab: ResMut<Lab>,
    mut latents: ResMut<Latents>,
    mut pimgs: ResMut<PrintImages>,
    mut easel: ResMut<Easel>,
    mut dragging: ResMut<Dragging>,
    mut negs: ResMut<Negatives>,
    mut selected: ResMut<SelectedFrame>,
    mut en: ResMut<Enlarger>,
    mut target: ResMut<CameraTarget>,
    mut pending: ResMut<PendingSave>,
    mut menu: ResMut<MenuState>,
    persist_res: Res<Persist>,
    doomed: Query<
        Entity,
        Or<(With<PaperSheet>, With<FrameImage>, With<GalleryItem>, With<ImportItem>, With<CustomCarton>)>,
    >,
    mut masks: ResMut<CustomMasks>,
) {
    if requests.home {
        requests.home = false;
        if !target.menu && !requests.home_pending {
            requests.save_now = true; // l'autosauvegarde l'exécute, puis on revient ici
            requests.home_pending = true;
        }
        return;
    }
    if !requests.home_pending || requests.save_now {
        return;
    }
    requests.home_pending = false;

    for e in &doomed {
        commands.entity(e).despawn();
    }
    lab.0 = Project::new("Accueil", Mode::BlackAndWhite);
    latents.0.clear();
    pimgs.0.clear();
    easel.0 = None;
    dragging.0 = None;
    negs.0.clear();
    selected.0 = None;
    en.running = None;
    masks.0.clear();
    requests.gallery_open = false;
    requests.import_open = false;
    requests.discard = None;
    requests.store = None;
    requests.carton = None;

    match persist::read(&persist_res.dir) {
        Ok((sf, disk)) => {
            menu.existing = Some((sf.project.prints.len(), sf.saved_at.secs_until(UnixMillis::now())));
            menu.policy = sf.settings.close_policy;
            menu.dry_secs = sf.settings.drying_secs;
            pending.0 = Some((sf, disk));
        }
        Err(_) => {
            menu.existing = None;
            pending.0 = None;
        }
    }
    target.menu = true;
    target.zone = 0;
    println!("Retour à l'accueil : le projet est sauvegardé, tu peux le reprendre ou en commencer un autre.");
}

// ---------- Corbeille et album photo ----------

/// Traite les feuilles déposées dans la corbeille (suppression) ou dans l'album (rangement).
#[allow(clippy::too_many_arguments)]
fn archive_system(
    mut commands: Commands,
    mut requests: ResMut<Requests>,
    mut lab: ResMut<Lab>,
    mut latents: ResMut<Latents>,
    mut pimgs: ResMut<PrintImages>,
    mut easel: ResMut<Easel>,
    sheets: Query<&PaperSheet>,
) {
    if let Some(e) = requests.discard.take() {
        if let Ok(sh) = sheets.get(e) {
            let id = sh.id;
            let n_doses = latents.0.get(&id).map(|l| l.doses.len()).unwrap_or(0);
            lab.0.prints.retain(|p| p.id != id);
            lab.0.album_order.retain(|&stored_id| stored_id != id);
            latents.0.remove(&id);
            pimgs.0.remove(&id);
            if easel.0.map(|(_, i)| i) == Some(id) {
                easel.0 = None;
            }
            requests.retired.push((id, n_doses));
            commands.entity(e).despawn();
            println!("Épreuve {id} jetée à la corbeille (supprimée définitivement).");
        }
    }

    if let Some(e) = requests.store.take() {
        if let Ok(sh) = sheets.get(e) {
            let id = sh.id;
            if let Some(p) = lab.0.prints.iter_mut().find(|p| p.id == id) {
                p.stored = true;
                lab.0.album_order.retain(|&stored_id| stored_id != id);
                lab.0.album_order.push(id);
            }
            pimgs.0.remove(&id);
            commands.entity(e).despawn();
            let n = lab.0.prints.iter().filter(|p| p.stored).count();
            println!("Épreuve {id} rangée dans l'album ({n} épreuve(s)).");
        }
    }
}

fn spawn_gallery_label(commands: &mut Commands, images: &mut Assets<Image>, text: &str, pos: Vec3, scale: u32, color: [u8; 4]) {
    let (w, h, data) = font::render_text(text, scale, color);
    let handle = images.add(rgba_image(w, h, data));
    commands.spawn((
        Sprite { image: handle, custom_size: Some(Vec2::new(w as f32, h as f32)), ..default() },
        Transform::from_xyz(pos.x.round(), pos.y.round(), pos.z),
        GalleryItem,
    ));
}

/// Classe les épreuves selon leur format.
/// Petits formats : 4 épreuves par page.
/// Grands formats : 3 épreuves par page.
fn gallery_pages(stored: &[u64], prints: &[Print]) -> Vec<Vec<u64>> {
    let mut small = Vec::new();
    let mut large = Vec::new();

    for id in stored {
        if let Some(print) = prints.iter().find(|p| p.id == *id) {
            if print.size_cm[0].max(print.size_cm[1]) <= 21.0 {
                small.push(*id);
            } else {
                large.push(*id);
            }
        }
    }

    let mut pages = Vec::new();
    pages.extend(small.chunks(4).map(|chunk| chunk.to_vec()));
    pages.extend(large.chunks(3).map(|chunk| chunk.to_vec()));

    pages
}

/// Album photo ouvert : présentation des épreuves rangées.
/// Clic sur une épreuve = la ressortir (elle passe dans la main) ; clic ailleurs, clic droit ou Échap = fermer ;
/// flèches gauche/droite = changer de page.
#[allow(clippy::too_many_arguments)]
fn gallery_system(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    items: Query<Entity, With<GalleryItem>>,
    cards: Query<(&Transform, &Hotspot), With<GalleryItem>>,
    mut requests: ResMut<Requests>,
    mut lab: ResMut<Lab>,
    latents: Res<Latents>,
    target: Res<CameraTarget>,
    mut dragging: ResMut<Dragging>,
    mut page: Local<usize>,
    language: Res<preferences::Language>,
) {
    let en = *language == preferences::Language::English;
    let open_req = std::mem::take(&mut requests.open_gallery);
    let mut rebuild = false;
    let mut close = false;

    if requests.gallery_open && (target.zone != 0 || target.menu) {
        close = true;
    }
     if requests.gallery_open && !close && language.is_changed() {
        rebuild = true;
    }
    if open_req && !requests.gallery_open && dragging.0.is_none() && !target.menu {
        requests.gallery_open = true;
        *page = 0;
        rebuild = true;
    }
    if !requests.gallery_open {
        return;
    }

    // Les derniers tirages rangés sont consultés en premier.
    let mut stored: Vec<u64> = lab.0.album_order
        .iter()
        .rev()
        .copied()
        .filter(|id| lab.0.prints.iter().any(|p| p.id == *id && p.stored))
        .collect();

    // Récupération des tirages des anciennes sauvegardes
    // ou absents de album_order.
    for print in lab.0.prints.iter().rev().filter(|p| p.stored) {
        if !stored.contains(&print.id) {
            stored.push(print.id);
        }
    }

    let physical_pages = gallery_pages(&stored, &lab.0.prints);
    let pages = ((physical_pages.len() + 1) / 2).max(1);

    if *page >= pages {
        *page = pages - 1;
        rebuild = true;
    }
    if keys.just_pressed(KeyCode::ArrowRight) && *page + 1 < pages {
        *page += 1;
        rebuild = true;
    }
    if keys.just_pressed(KeyCode::ArrowLeft) && *page > 0 {
        *page -= 1;
        rebuild = true;
    }
    if keys.just_pressed(KeyCode::Escape) || mouse.just_pressed(MouseButton::Right) {
        close = true;
    }

    if !open_req && !close && mouse.just_pressed(MouseButton::Left) {
        let cursor = cursor_world(&windows, &cams);
        let mut hit: Option<u64> = None;
        if let Some(p) = cursor {
            for (t, h) in &cards {
                if let HotspotKind::GalleryCard(id) = h.kind {
                    if inside(p, t.translation.truncate(), h.half) {
                        hit = Some(id);
                    }
                }
            }
        }
        match (hit, cursor) {
            (Some(id), Some(p)) => {
                if let Some(pr) = lab.0.prints.iter_mut().find(|q| q.id == id) {
                    pr.stored = false;
                }
                lab.0.album_order.retain(|&stored_id| stored_id != id);
                if let Some(pr) = lab.0.prints.iter().find(|q| q.id == id).cloned() {
                    let e = spawn_sheet(&mut commands, &mut images, &pr, p);
                    dragging.0 = Some(e);
                    dragging.1 = false;
                    println!(
                        "{}",
                        if en {
                            format!("Print {id} taken out of the album: click to place it.")
                        } else {
                            format!("Épreuve {id} sortie de l'album : clique pour la poser.")
                        }
                    );
                }
                close = true;
            }
            _ => close = true,
        }
    }

    if close {
        for e in &items {
            commands.entity(e).despawn();
        }
        requests.gallery_open = false;
        return;
    }
    if !rebuild {
        return;
    }

    for e in &items {
        commands.entity(e).despawn();
    }
    let now = UnixMillis::now();
    commands.spawn((
        Sprite::from_color(Color::srgba(0.04, 0.04, 0.06, 0.97), ZONE_SIZE),
        Transform::from_xyz(0.0, 0.0, 20.0),
        GalleryItem,
    ));
    let en = *language == preferences::Language::English;

    let head = if pages > 1 {
        if en {
            format!("STORAGE BOX - {} PRINT(S) - PAGE {}/{}", stored.len(), *page + 1, pages)
        } else {
            format!("BOITE DE RANGEMENT - {} EPREUVE(S) - PAGE {}/{}", stored.len(), *page + 1, pages)
        }
    } else if en {
        format!("STORAGE BOX - {} PRINT(S)", stored.len())
    } else {
        format!("BOITE DE RANGEMENT - {} EPREUVE(S)", stored.len())
    };

    spawn_gallery_label(
        &mut commands,
        &mut images,
        &head,
        Vec3::new(0.0, 310.0, 21.0),
        3,
        [235, 225, 200, 255],
    );

    let hint = if stored.is_empty() {
        if en {
            "THE PHOTO ALBUM IS EMPTY - DROP A DRY PRINT HERE  -  CLICK OR ESC TO CLOSE"
        } else {
            "L'ALBUM PHOTO EST VIDE - DEPOSE-Y UNE EPREUVE SECHE  -  CLIC OU ECHAP POUR FERMER"
        }
    } else if en {
        "CLICK A PRINT TO TAKE IT OUT  -  CLICK OUTSIDE OR ESC TO CLOSE  -  ARROWS: PAGES"
    } else {
        "CLIC SUR UNE EPREUVE POUR LA SORTIR  -  CLIC AILLEURS OU ECHAP POUR FERMER  -  FLECHES: PAGES"
    };

    spawn_gallery_label(
        &mut commands,
        &mut images,
        hint,
        Vec3::new(0.0, -338.0, 21.0),
        2,
        [180, 175, 160, 255],
    );

    let spread_start = *page * 2;

    // Dimensions et positions des deux pages.
    let page_width = 530.0;
    let page_height = 570.0;
    let left_center = -270.0;
    let right_center = 270.0;

    // Fond sombre derrière l'album.
    commands.spawn((
        Sprite::from_color(Color::srgba(0.04, 0.04, 0.06, 0.97), ZONE_SIZE),
        Transform::from_xyz(0.0, 0.0, 20.0),
        GalleryItem,
    ));

    // Deux pages ivoire.
    for center_x in [left_center, right_center] {
        commands.spawn((
            Sprite::from_color(
                Color::srgb(0.91, 0.87, 0.77),
                Vec2::new(page_width, page_height),
            ),
            Transform::from_xyz(center_x, 0.0, 20.1),
            GalleryItem,
        ));
    }

    // Reliure centrale.
    commands.spawn((
        Sprite::from_color(Color::srgb(0.30, 0.20, 0.13), Vec2::new(22.0, page_height)),
        Transform::from_xyz(0.0, 0.0, 20.2),
        GalleryItem,
    ));

    // Pages physiques correspondant à cette double page.
    for side in 0..2 {
        let physical_index = spread_start + side;
        let Some(ids) = physical_pages.get(physical_index) else {
            continue;
        };

        let center_x = if side == 0 { left_center } else { right_center };
        let large_format = ids.iter().any(|id| {
            lab.0.prints.iter()
                .find(|p| p.id == *id)
                .is_some_and(|p| p.size_cm[0].max(p.size_cm[1]) > 21.0)
        });

        for (idx, id) in ids.iter().enumerate() {
            let (local_x, local_y) = if large_format {
                match idx {
                    0 => (-125.0, 125.0),
                    1 => (125.0, 125.0),
                    _ => (0.0, -135.0),
                }
            } else {
                let col = (idx % 2) as f32;
                let row = (idx / 2) as f32;
                ((col - 0.5) * 245.0, 125.0 - row * 255.0)
            };

            let x = center_x + local_x;
            let y = local_y;

            if let (Some(pr), Some(lat)) = (
                lab.0.prints.iter().find(|q| q.id == *id),
                latents.0.get(id),
            ) {
                let damage = pr.fixing_damage;

                let rgba = if lat.rgb.is_empty() {
                    gray_to_rgba_with_damage(&render_gray(pr, lat, now, 0.0), damage)
                } else {
                    render_rgba_color(pr, lat, now, 0.0, damage)
                };

                let handle = images.add(rgba_image(lat.w, lat.h, rgba));
                let photo_size = fit(lat.w, lat.h, Vec2::new(205.0, 205.0));

                // Photographie.
                commands.spawn((
                    Sprite {
                        image: handle,
                        custom_size: Some(photo_size),
                        ..default()
                    },
                    Transform::from_xyz(x, y, 20.3),
                    GalleryItem,
                ));


                // Quatre attaches triangulaires noires aux coins de la photographie.
                let corner_len = 28.0_f32;

                for sx in [-1.0_f32, 1.0] {
                    for sy in [-1.0_f32, 1.0] {
                        let mut pixels = Vec::with_capacity(32 * 32 * 4);

                        for py in 0..32 {
                            for px in 0..32 {
                                let edge_x = if sx < 0.0 { px } else { 31 - px };
                                let edge_y = if sy < 0.0 { 31 - py } else { py };

                                if edge_x + edge_y <= 31 {
                                    pixels.extend_from_slice(&[15, 13, 10, 255]);
                                } else {
                                    pixels.extend_from_slice(&[0, 0, 0, 0]);
                                }
                            }
                        }

                        let corner_image = images.add(rgba_image(32, 32, pixels));

                        commands.spawn((
                            Sprite {
                                image: corner_image,
                                custom_size: Some(Vec2::splat(corner_len)),
                                ..default()
                            },
                            Transform::from_xyz(
                                x + sx * (photo_size.x / 2.0 - corner_len / 2.0),
                                y + sy * (photo_size.y / 2.0 - corner_len / 2.0),
                                20.35,
                            ),
                            GalleryItem,
                        ));
                    }
                }

                commands.spawn((
                    Sprite::from_color(
                        Color::srgba(0.0, 0.0, 0.0, 0.0),
                        photo_size + Vec2::splat(18.0),
                    ),
                    Transform::from_xyz(x, y, 20.25),
                    Hotspot {
                        kind: HotspotKind::GalleryCard(*id),
                        half: (photo_size + Vec2::splat(18.0)) / 2.0,
                    },
                    GalleryItem,
                ));
            }

            let print_label = if en {
                format!("PRINT {id}")
            } else {
                format!("EPREUVE {id}")
            };

            spawn_gallery_label(
                &mut commands,
                &mut images,
                &print_label,
                Vec3::new(x, y - 120.0, 20.4),
                2,
                [40, 40, 40, 255],
            );
        }
    }
}

// ---------- Étiquettes et menu ----------

fn spawn_label(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    text: &str,
    pos: Vec3,
    scale: u32,
    color: [u8; 4],
) -> Entity {
    let (w, h, data) = font::render_text(text, scale, color);
    let handle = images.add(rgba_image(w, h, data));

    commands.spawn((
        Sprite {
            image: handle,
            custom_size: Some(Vec2::new(w as f32, h as f32)),
            ..default()
        },
        Transform::from_xyz(pos.x.round(), pos.y.round(), pos.z),
    )).id()
}

fn spawn_localized_label(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    language: preferences::Language,
    french: &'static str,
    english: &'static str,
    pos: Vec3,
    scale: u32,
    color: [u8; 4],
) -> Entity {
    let text = if language == preferences::Language::English {
        english
    } else {
        french
    };

    let (w, h, data) = font::render_text(text, scale, color);
    let handle = images.add(rgba_image(w, h, data));

    commands.spawn((
        Sprite {
            image: handle.clone(),
            custom_size: Some(Vec2::new(w as f32, h as f32)),
            ..default()
        },
        Transform::from_xyz(pos.x.round(), pos.y.round(), pos.z),
        LocalizedLabel {
            french,
            english,
            image: handle,
            scale,
            color,
        },
    )).id()
}

fn spawn_localized_plate_label(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    language: preferences::Language,
    french: &'static str,
    english: &'static str,
    pos: Vec3,
    scale: u32,
    color: [u8; 4],
    plate_color: Color,
) -> Entity {
    let text = if language == preferences::Language::English {
        english
    } else {
        french
    };

    let (w, h) = font::text_size(text, scale);

    let plate = commands.spawn((
        Sprite::from_color(
            plate_color,
            Vec2::new(w as f32 + 20.0, h as f32 + 12.0),
        ),
        Transform::from_xyz(pos.x.round(), pos.y.round(), pos.z - 0.05),
    )).id();

    let label = spawn_localized_label(
        commands,
        images,
        language,
        french,
        english,
        pos,
        scale,
        color,
    );

    commands.entity(label).insert(LocalizedPlate(plate));

    label
}

fn refresh_localized_labels(
    language: Res<preferences::Language>,
    mut images: ResMut<Assets<Image>>,
    mut labels: Query<(&mut Sprite, &LocalizedLabel, Option<&LocalizedPlate>)>,
    mut plates: Query<&mut Sprite, Without<LocalizedLabel>>,
) {
    if !language.is_changed() {
        return;
    }

    for (mut sprite, label, plate) in &mut labels {
        let text = if *language == preferences::Language::English {
            label.english
        } else {
            label.french
        };

        let (w, h, data) = font::render_text(text, label.scale, label.color);

        if let Some(mut image) = images.get_mut(&label.image) {
            *image = rgba_image(w, h, data);
        }

        sprite.custom_size = Some(Vec2::new(w as f32, h as f32));

        if let Some(LocalizedPlate(plate_entity)) = plate {
            if let Ok(mut plate_sprite) = plates.get_mut(*plate_entity) {
                plate_sprite.custom_size =
                    Some(Vec2::new(w as f32 + 20.0, h as f32 + 12.0));
            }
        }
    }
}

fn spawn_menu_label(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    text: &str,
    pos: Vec3,
    scale: u32,
    color: [u8; 4],
) {
    let entity = spawn_label(commands, images, text, pos, scale, color);
    commands.entity(entity).insert(MenuElement);
}

fn spawn_button(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    btn: Option<MenuBtn>,
    text: &str,
    center: Vec2,
    size: Vec2,
    scale: u32,
) {
    let mut e = commands.spawn((
        Sprite::from_color(Color::srgb(0.20, 0.20, 0.25), size),
        Transform::from_xyz(center.x, center.y, 12.1),
        MenuElement,
    ));

    let txt = match btn {
        Some(b) => {
            e.insert((
                MenuBg(b),
                Hotspot {
                    kind: HotspotKind::Menu(b),
                    half: size / 2.0,
                },
            ));
            [240, 240, 240, 255]
        }
        None => [110, 110, 120, 255],
    };

    let label = spawn_label(
        commands,
        images,
        text,
        Vec3::new(center.x, center.y, 12.2),
        scale,
        txt,
    );

    commands.entity(label).insert(MenuElement);
}
fn fmt_ago(secs: f32) -> String {
    if secs < 90.0 {
        format!("{:.0} S", secs)
    } else if secs < 5400.0 {
        format!("{:.0} MIN", secs / 60.0)
    } else {
        format!("{:.0} H", secs / 3600.0)
    }
}

fn spawn_menu(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    menu: &MenuState,
    language: preferences::Language,
) -> (Handle<Image>, Handle<Image>) {
    let c = |x: f32, y: f32| Vec2::new(MENU_X + x, y);
    let l = |x: f32, y: f32| Vec3::new(MENU_X + x, y, 12.2);
    let txt = [235u8, 235, 235, 255];
    let dim = [150u8, 150, 160, 255];
    let en = language == preferences::Language::English;

    commands.spawn((
        Sprite::from_color(Color::srgb(0.08, 0.08, 0.10), ZONE_SIZE),
        Transform::from_xyz(MENU_X, 0.0, 12.0),
    ));
   spawn_menu_label(
    commands,
    images,
    if en { "PHOTO LAB" } else { "LABO PHOTO" },
    l(0.0, 300.0),
    8,
    txt,
    );
    spawn_menu_label(
        commands,
        images,
        if en { "REAL-TIME FILM DARKROOM SIMULATOR" } else { "DEVELOPPEMENT ARGENTIQUE EN TEMPS REEL" },
        l(0.0, 245.0),
        2,
        dim,
    );
    // Mode
    spawn_menu_label(commands, images, if en { "MODE" } else { "MODE" }, l(-300.0, 190.0), 3, txt);
    spawn_button(commands, images, Some(MenuBtn::Mode(Mode::BlackAndWhite)), if en { "BLACK & WHITE" } else { "NOIR ET BLANC" }, c(-300.0, 135.0), Vec2::new(320.0, 48.0), 2);
    spawn_button(commands, images, Some(MenuBtn::Mode(Mode::Color)), if en { "COLOR" } else { "COULEUR" }, c(-300.0, 80.0), Vec2::new(320.0, 48.0), 2);

    // Fermeture
    spawn_menu_label(commands, images, if en { "CLOSING" } else { "FERMETURE" }, l(-300.0, 20.0), 3, txt);
    spawn_button(commands, images, Some(MenuBtn::Close(ClosePolicy::Strict)), if en { "STRICT" } else { "STRICT" }, c(-410.0, -35.0), Vec2::new(200.0, 48.0), 2);
    spawn_button(commands, images, Some(MenuBtn::Close(ClosePolicy::Tolerant)), if en { "TOLERANT" } else { "TOLERANT" }, c(-190.0, -35.0), Vec2::new(200.0, 48.0), 2);
    spawn_menu_label(commands, images, if en { "STRICT: BATHS KEEP RUNNING" } else { "STRICT: LES BAINS CONTINUENT" }, l(-300.0, -85.0), 2, dim);
    spawn_menu_label(commands, images, if en { "TOLERANT: TIME PAUSES WHEN CLOSED" } else { "TOLERANT: TEMPS FIGE A LA FERMETURE" }, l(-300.0, -110.0), 2, dim);

    // Séchage
    spawn_menu_label(commands, images, if en { "DRYING" } else { "SECHAGE" }, l(-300.0, -160.0), 3, txt);

    let presets: [(&str, &str, u64); 5] = [
        ("1 MIN", "1 MIN", 60),
        ("10 MIN", "10 MIN", 600),
        ("1 H", "1 HR", 3600),
        ("2 H", "2 HR", 7200),
        ("6 H", "6 HR", 21600),
    ];

    for (i, (fr, eng, secs)) in presets.iter().enumerate() {
        let x = -300.0 + (i as f32 - 2.0) * 120.0;
        spawn_button(
            commands,
            images,
            Some(MenuBtn::Dry(*secs)),
            if en { eng } else { fr },
            c(x, -215.0),
            Vec2::new(110.0, 44.0),
            2,
        );
    }

    spawn_menu_label(
        commands,
        images,
        if en {
            "BEFORE EXPORTING THE PRINT (1 MIN = TEST)"
        } else {
            "AVANT D'EXPORTER L'EPREUVE (1 MIN = TEST)"
        },
        l(-300.0, -262.0),
        2,
        dim,
    );
    // Mode d'emploi
    spawn_button(
        commands,
        images,
        Some(MenuBtn::Help),
        if en { "USER GUIDE" } else { "MODE D'EMPLOI" },
        c(490.0, 318.0),
        Vec2::new(240.0, 44.0),
        2,
    );
    // Choix de la langue
    spawn_button(
        commands,
        images,
        Some(MenuBtn::Language(preferences::Language::French)),
        "FR",
        c(410.0, 260.0),
        Vec2::new(100.0, 40.0),
        2,
    );
    spawn_button(
        commands,
        images,
        Some(MenuBtn::Language(preferences::Language::English)),
        "EN",
        c(570.0, 260.0),
        Vec2::new(100.0, 40.0),
        2,
    );
    // Repère de version : permet de vérifier d'un coup d'œil que la bonne version tourne
    spawn_menu_label(
        commands,
        images,
        if en { "COLOR VERSION 02/12 J" } else { "VERSION COULEUR 02/12 J" },
        l(-440.0, -335.0),
        2,
        [90, 90, 100, 255],
    );

    // Images
    spawn_menu_label(
        commands,
        images,
        if en { "IMAGES (6 MAX, IN ORDER)" } else { "IMAGES (6 MAX, DANS L'ORDRE)" },
        l(300.0, 190.0),
        2,
        txt,
    );

    if menu.images.is_empty() {
        spawn_menu_label(
            commands,
            images,
            if en {
                "NO JPG/PNG IMAGE IN THIS FOLDER"
            } else {
                "AUCUNE IMAGE JPG/PNG DANS CE DOSSIER"
            },
            l(300.0, 100.0),
            2,
            dim,
        );
    }
    for (i, name) in menu.images.iter().take(8).enumerate() {
        let y = 135.0 - i as f32 * 40.0;
        let shown: String = name.chars().take(26).collect();
        spawn_button(commands, images, Some(MenuBtn::Image(i)), &shown, c(300.0, y), Vec2::new(520.0, 34.0), 2);
    }

    // Démarrage
   spawn_button(
        commands,
        images,
        Some(MenuBtn::Start),
        if en { "NEW PROJECT" } else { "NOUVEAU PROJET" },
        c(300.0, -225.0),
        Vec2::new(300.0, 50.0),
        3,
    );
    let _ = menu.existing;
    spawn_button(commands, images, Some(MenuBtn::Resume), " ", c(300.0, -295.0), Vec2::new(440.0, 50.0), 2);
    let resume_label = spawn_menu_dyn_label(commands, images, Vec3::new(MENU_X + 300.0, -295.0, 12.3), 28);
    let when_label = spawn_menu_dyn_label(commands, images, Vec3::new(MENU_X + 300.0, -332.0, 12.2), 34);
    (resume_label, when_label)
}

fn menu_actions(
    mut requests: ResMut<Requests>,
    mut menu: ResMut<MenuState>,
    mut start: ResMut<StartRequest>,
    mut language: ResMut<preferences::Language>,
    target: Res<CameraTarget>,
    persist_res: Res<Persist>,
) {
    let Some(btn) = requests.menu.take() else { return };
    if !target.menu {
        return;
    }
    match btn {
        MenuBtn::Mode(m) => menu.mode = m,
        MenuBtn::Close(p) => menu.policy = p,
        MenuBtn::Dry(d) => menu.dry_secs = d,
        MenuBtn::Image(i) => {
            if let Some(pos) = menu.selected.iter().position(|&x| x == i) {
                menu.selected.remove(pos);
            } else if menu.selected.len() < FRAME_COUNT {
                menu.selected.push(i);
            }
        }
        MenuBtn::Start => {
            if menu.selected.is_empty() {
                println!("Choisis au moins une image.");
            } else {
                if menu.existing.is_some() {
                    persist::backup(&persist_res.dir); // l'ancienne sauvegarde reste dans <dossier>.bak
                }
                start.0 = Some(StartKind::New);
                requests.autopose = true;
            }
        }
        MenuBtn::Resume => start.0 = Some(StartKind::Resume),
        MenuBtn::Language(new_language) => {
        if *language != new_language {
            *language = new_language;

            if let Err(error) = preferences::save(new_language) {
                eprintln!("Impossible d'enregistrer la langue : {error}");
            }
        }
    }
        MenuBtn::Help => requests.open_help = true,
    }
}

fn menu_rebuild(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    menu: Res<MenuState>,
    language: Res<preferences::Language>,
    mut dyn_labels: ResMut<MenuDyn>,
    query: Query<Entity, With<MenuElement>>,
    mut previous_language: Local<Option<preferences::Language>>,
) {
    // Premier passage : mémoriser la langue initiale sans reconstruire.
    if previous_language.is_none() {
        *previous_language = Some(*language);
        return;
    }

    // Rien à faire si la langue n'a pas changé.
    if *previous_language == Some(*language) {
        return;
    }

    *previous_language = Some(*language);

    // Supprimer les anciens éléments du menu.
    for entity in &query {
        commands.entity(entity).despawn();
    }

    // Reconstruire le menu dans la nouvelle langue.
    let (resume, when) = spawn_menu(&mut commands, &mut images, &menu, *language);

    // Mettre à jour les références des textes dynamiques.
    dyn_labels.resume = resume;
    dyn_labels.when = when;
}

fn menu_visual(
    menu: Res<MenuState>,
    language: Res<preferences::Language>,
    mut q: Query<(&MenuBg, &mut Sprite)>,
) {
    for (bg, mut s) in &mut q {
        let on = match bg.0 {
            MenuBtn::Mode(m) => menu.mode == m,
            MenuBtn::Close(p) => menu.policy == p,
            MenuBtn::Dry(d) => menu.dry_secs == d,
            MenuBtn::Image(i) => menu.selected.contains(&i),
            MenuBtn::Start => !menu.selected.is_empty(),
            MenuBtn::Resume => menu.existing.is_some(),
            MenuBtn::Language(lang) => *language == lang,
            MenuBtn::Help => false,
        };
        s.color = match bg.0 {
            MenuBtn::Resume if on => Color::srgb(0.25, 0.35, 0.60),
            MenuBtn::Resume => Color::srgb(0.15, 0.15, 0.17),
            _ if on => Color::srgb(0.25, 0.55, 0.30),
            MenuBtn::Start => Color::srgb(0.15, 0.15, 0.17),
            _ => Color::srgb(0.20, 0.20, 0.25),
        };
    }
}

// ---------- Agitation des bains ----------

/// Clic DROIT maintenu au-dessus d'un bac + mouvements rapides = on agite le bac.
/// Les épreuves qui y baignent « gagnent » jusqu'à +30 % de temps de bain à fond.
fn agitate_trays(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut lab: ResMut<Lab>,
    mut ag: ResMut<Agitation>,
    mut last: Local<Option<Vec2>>,
) {
    let dt = time.delta_secs().max(1e-4);
    let cursor = cursor_world(&windows, &cams);
    let pressed = mouse.pressed(MouseButton::Right);
    let (Some(p), true) = (cursor, pressed) else {
        *last = None;
        ag.level = (ag.level - dt * 3.0).max(0.0);
        if ag.level == 0.0 {
            ag.tray = None;
        }
        return;
    };
    let moved = last.map_or(0.0, |l| (p - l).length());
    *last = Some(p);
    let target = (moved / dt / 600.0).clamp(0.0, 1.0); // 600 px/s = secousse à fond
    ag.level += (target - ag.level) * (1.0 - (-10.0 * dt).exp());

    let tray = tray_at(p);
    ag.tray = tray;
    if let Some(b) = tray {
        let level = ag.level;
        for pr in lab.0.prints.iter_mut() {
            if matches!(pr.state, PrintState::InBath { bath, .. } if bath == b) {
                pr.agitate(dt, level);
            }
        }
    }
}

/// Les feuilles du bac agité se balancent.
fn wobble_sheets(
    time: Res<Time>,
    ag: Res<Agitation>,
    lab: Res<Lab>,
    mut sheets: Query<(&PaperSheet, &mut Transform)>,
) {
    let t = time.elapsed_secs();
    for (s, mut tr) in &mut sheets {
        let wobbling = ag.tray.map_or(false, |b| {
            lab.0
                .prints
                .iter()
                .any(|p| p.id == s.id && matches!(p.state, PrintState::InBath { bath, .. } if bath == b))
        });
        let angle = if wobbling { (t * 14.0).sin() * 0.10 * ag.level } else { 0.0 };
        tr.rotation = Quat::from_rotation_z(angle);
    }
}

// ---------- Opacité et texture des cartons ----------

/// Molette sur un carton : opacité (de 100 % = carton épais à 0 % = transparent).
/// Touche T sur un carton : change la texture (uni, grain, trame).
fn carton_controls(
    mut commands: Commands,
    scroll: Res<AccumulatedMouseScroll>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut cartons: Query<(Entity, &Transform, &Hotspot, &mut CartonStyle, Option<&CustomCarton>), With<Carton>>,
) {
    let Some(p) = cursor_world(&windows, &cams) else { return };
    for (e, t, h, mut st, custom) in &mut cartons {
        if !inside(p, t.translation.truncate(), h.half) {
            continue;
        }
        if custom.is_some() && (keys.just_pressed(KeyCode::Delete) || keys.just_pressed(KeyCode::Backspace)) {
            commands.entity(e).despawn();
            println!("Carton importé retiré.");
            continue;
        }
        if scroll.delta.y != 0.0 {
            // molette vers le haut = plus opaque
            st.transmit = (st.transmit - 0.05 * scroll.delta.y.signum()).clamp(0.0, 1.0);
        }
        if keys.just_pressed(KeyCode::KeyT) {
            st.texture = st.texture.next();
        }
        if keys.just_pressed(KeyCode::KeyM) {
            st.motion = st.motion.next();
        }
    }
}

fn carton_visual(mut q: Query<(&Carton, &CartonStyle, &mut Sprite), Changed<CartonStyle>>) {
    for (c, st, mut s) in &mut q {
        let a = 0.95 - 0.7 * st.transmit;
        s.color = match c.0 {
            CartonShape::Disc => Color::srgba(1.0, 1.0, 1.0, a),
            CartonShape::Card => Color::srgba(0.05, 0.05, 0.06, a),
            CartonShape::Custom(_) => Color::srgba(1.0, 1.0, 1.0, a),
        };
    }
}

fn carton_label_text(
    shape: CartonShape,
    st: &CartonStyle,
    language: preferences::Language,
) -> String {
    let name = match (shape, language) {
        (CartonShape::Card, preferences::Language::French) => "CARTON",
        (CartonShape::Disc, preferences::Language::French) => "ROND  ",
        (CartonShape::Custom(_), preferences::Language::French) => "PERSO ",
        (CartonShape::Card, preferences::Language::English) => "CARD  ",
        (CartonShape::Disc, preferences::Language::English) => "ROUND ",
        (CartonShape::Custom(_), preferences::Language::English) => "CUSTOM",
    };

    let opacity = ((1.0 - st.transmit) * 100.0).round() as i32;

    format!(
        "{name} OPAC {opacity:3}% {} {}",
        st.texture.name(language),
        st.motion.name(language)
    )
}
fn carton_labels(
    styles: Query<(&Carton, &CartonStyle), Changed<CartonStyle>>,
    labels: Res<CartonLabels>,
    mut images: ResMut<Assets<Image>>,
    language: Res<preferences::Language>,
) {
    for (c, st) in &styles {
        let handle = match c.0 {
            CartonShape::Card => &labels.card,
            CartonShape::Disc => &labels.disc,
            CartonShape::Custom(_) => continue,
        };
        let (w, h, d) = font::render_text(
            &carton_label_text(c.0, st, *language),
            2,
            [235, 225, 200, 255],
        );
        #[allow(unused_mut)]
        if let Some(mut img) = images.get_mut(handle) {
            *img = rgba_image(w, h, d);
        }
    }
}

// ---------- Cartons animés et volet ----------

/// Pendant l'exposition, les cartons animés bougent autour de leur position.
/// Le décalage appliqué est mémorisé pour être retiré proprement à la fin.
fn animate_cartons(en: Res<Enlarger>, mut q: Query<(&mut Transform, &CartonStyle, &mut MotionState)>) {
    let t = en.running.as_ref().map(|r| r.elapsed);
    for (mut tr, st, mut ms) in &mut q {
        let off = match (t, st.motion) {
            (Some(t), MotionKind::Wiggle) => Vec2::new(40.0 * (t * TAU / 1.2).sin(), 0.0),
            (Some(t), MotionKind::Orbit) => {
                let a = t * TAU / 2.0;
                Vec2::new(30.0 * a.cos(), 30.0 * a.sin())
            }
            _ => Vec2::ZERO,
        };
        let delta = off - ms.0;
        tr.translation.x += delta.x;
        tr.translation.y += delta.y;
        ms.0 = off;
    }
}

/// Part de l'image découverte par le volet (0 = tout caché, 1 = tout découvert).
/// Bande d'essai : la 1re bande reçoit toute la pose, la dernière 1/N de la pose.
fn shutter_frac(mode: ShutterMode, steps: u32, elapsed: f32, total: f32) -> f32 {
    let u = (elapsed / total.max(1e-3)).clamp(0.0, 1.0);
    match mode {
        ShutterMode::Off => 1.0,
        ShutterMode::Strip => (((u * steps as f32).floor() + 1.0) / steps as f32).min(1.0),
        ShutterMode::Sweep => u,
    }
}

/// Clic sur le bouton : Off, bandes d'essai, balayage. Molette : nombre de bandes.
#[allow(clippy::too_many_arguments)]
fn shutter_controls(
    mut requests: ResMut<Requests>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    hotspots: Query<(&Transform, &Hotspot)>,
    mut sh: ResMut<Shutter>,
    labels: Res<InfoLabels>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<Option<(ShutterMode, u32, preferences::Language)>>,
    language: Res<preferences::Language>,
) {
    if requests.shutter {
        requests.shutter = false;
        sh.mode = match sh.mode {
            ShutterMode::Off => ShutterMode::Strip,
            ShutterMode::Strip => ShutterMode::Sweep,
            ShutterMode::Sweep => ShutterMode::Off,
        };
    }

    if scroll.delta.y != 0.0 {
        if let Some(p) = cursor_world(&windows, &cams) {
            for (t, h) in &hotspots {
                if h.kind == HotspotKind::Shutter && inside(p, t.translation.truncate(), h.half) {
                    let d = scroll.delta.y.signum() as i32;
                    sh.steps = (sh.steps as i32 + d).clamp(3, 10) as u32;
                }
            }
        }
    }

    let key = (sh.mode, sh.steps, *language);
    if *last == Some(key) {
        return;
    }
    *last = Some(key);

    let text = match sh.mode {
        ShutterMode::Off => {
            if *language == preferences::Language::English {
                "SHUTTER: OFF".to_string()
            } else {
                "VOLET: OFF".to_string()
            }
        }
        ShutterMode::Strip => {
            if *language == preferences::Language::English {
                format!("SHUTTER: STRIPS {:2}", sh.steps)
            } else {
                format!("VOLET: BANDES {:2}", sh.steps)
            }
        }
        ShutterMode::Sweep => {
            if *language == preferences::Language::English {
                "SHUTTER: SWEEP".to_string()
            } else {
                "VOLET: BALAYAGE".to_string()
            }
        }
    };

    let (w, h, d) = font::render_text(&text, 2, [240, 240, 240, 255]);
    if let Some(mut img) = images.get_mut(&labels.shutter) {
        *img = rgba_image(w, h, d);
    }
}


/// Le panneau sombre du volet suit son bord pendant l'exposition.
fn shutter_visual(
    en: Res<Enlarger>,
    sh: Res<Shutter>,
    negs: Res<Negatives>,
    mut q: Query<(&mut Sprite, &mut Transform), With<ShutterPanel>>,
) {
    for (mut s, mut t) in &mut q {
        let hidden = Color::srgba(0.05, 0.05, 0.06, 0.0);
        let Some(r) = en.running.as_ref().filter(|_| sh.mode != ShutterMode::Off) else {
            s.color = hidden;
            continue;
        };
        let Some(Some(neg)) = negs.0.get(r.frame) else {
            s.color = hidden;
            continue;
        };
        let proj_h = PROJ_H1 * en.scale;
        let proj_w = proj_h * neg.w as f32 / neg.h as f32;
        let f = shutter_frac(sh.mode, sh.steps, r.elapsed, en.secs);
        if f >= 1.0 {
            s.color = hidden;
            continue;
        }
        let left = EASEL_CENTER.x - proj_w / 2.0;
        let edge = left + f * proj_w;
        let right = left + proj_w + 120.0;
        s.custom_size = Some(Vec2::new((right - edge).max(0.0), proj_h + 60.0));
        t.translation.x = (edge + right) / 2.0;
        t.translation.y = EASEL_CENTER.y;
        s.color = Color::srgba(0.05, 0.05, 0.06, 0.88);
    }
}

// ---------- Analyse du négatif ----------

/// Affiche la qualité du négatif sélectionné et la pose conseillée
/// (en couleur : avec la filtration conseillée).
/// Touche A : applique la pose (et la filtration en couleur) au timer et aux molettes.
#[allow(clippy::too_many_arguments)]
fn negative_info(
    keys: Res<ButtonInput<KeyCode>>,
    selected: Res<SelectedFrame>,
    negs: Res<Negatives>,
    mut en: ResMut<Enlarger>,
    labels: Res<InfoLabels>,
    mut images: ResMut<Assets<Image>>,
    lab: Res<Lab>,
    mut requests: ResMut<Requests>,
    mut last: Local<Option<(Option<usize>, i32, bool, preferences::Language)>>,
    language: Res<preferences::Language>,
) {
    let color = lab.0.mode == Mode::Color;
    let english = *language == preferences::Language::English;

    let info = selected.0
        .and_then(|i| negs.0.get(i))
        .and_then(|n| n.as_ref())
        .map(|n| n.info);

    // Nouveau projet ou nouvelle vue choisie : en couleur, on part des réglages conseillés
    if requests.autopose {
        if let Some(inf) = info {
            if color {
                en.filt = inf.sug_filt;
                en.secs = recommended_secs_color(&inf, en.scale).round().clamp(1.0, 300.0);

                if english {
                    println!(
                        "Recommended settings applied: {:.0} s, C {:.0} M {:.0} Y {:.0} (press A to restore).",
                        en.secs, en.filt.c, en.filt.m, en.filt.y
                    );
                } else {
                    println!(
                        "Réglages conseillés appliqués : {:.0} s, C {:.0} M {:.0} J {:.0} (touche A pour les rétablir).",
                        en.secs, en.filt.c, en.filt.m, en.filt.y
                    );
                }
            }
            requests.autopose = false;
        }
    }

    if keys.just_pressed(KeyCode::KeyA) {
        if let Some(inf) = info {
            if color {
                en.filt = inf.sug_filt;
                en.secs = recommended_secs_color(&inf, en.scale).round().clamp(1.0, 300.0);

                if english {
                    println!(
                        "Recommended exposure and filtration applied: {:.0} s, C {:.0} M {:.0} Y {:.0}.",
                        en.secs, en.filt.c, en.filt.m, en.filt.y
                    );
                } else {
                    println!(
                        "Pose et filtration conseillées appliquées : {:.0} s, C {:.0} M {:.0} J {:.0}.",
                        en.secs, en.filt.c, en.filt.m, en.filt.y
                    );
                }
            } else {
                en.secs = recommended_secs(&inf, en.scale).round().clamp(1.0, 300.0);

                if english {
                    println!(
                        "Recommended exposure applied: {:.0} s (magnification x{:.2}).",
                        en.secs, en.scale
                    );
                } else {
                    println!(
                        "Pose conseillée appliquée : {:.0} s (grandissement x{:.2}).",
                        en.secs, en.scale
                    );
                }
            }
        }
    }

    // La langue fait partie de la clé pour rafraîchir le panneau lors du changement FR/EN.
    let key = (
        selected.0,
        (en.scale * 100.0).round() as i32,
        color,
        *language,
    );

    if *last == Some(key) {
        return;
    }
    *last = Some(key);

    let (l1, l2) = match info {
        Some(inf) => (
            if english {
                format!(
                    "NEGATIVE {}  CONTRAST {}",
                    inf.density_name(*language),
                    inf.contrast_name(*language)
                )
            } else {
                format!(
                    "NEGATIF {}  CONTRASTE {}",
                    inf.density_name(*language),
                    inf.contrast_name(*language)
                )
            },
            if color {
                format!(
                    "{} {:.0} S  C{:.0} M{:.0} {}{:.0} [A]",
                    if english { "EXPOSURE" } else { "POSE" },
                    recommended_secs_color(&inf, en.scale),
                    inf.sug_filt.c,
                    inf.sug_filt.m,
                    if english { "Y" } else { "J" },
                    inf.sug_filt.y
                )
            } else if english {
                format!(
                    "RECOMMENDED EXPOSURE: {:.0} S [A]",
                    recommended_secs(&inf, en.scale)
                )
            } else {
                format!(
                    "POSE CONSEILLEE: {:.0} S [A]",
                    recommended_secs(&inf, en.scale)
                )
            },
        ),
        None => (
            if english {
                "NO NEGATIVE SELECTED".to_string()
            } else {
                "AUCUN NEGATIF SELECTIONNE".to_string()
            },
            String::new(),
        ),
    };

    for (handle, text) in [(&labels.l1, l1), (&labels.l2, l2)] {
        let (w, h, d) = font::render_text(&format!("{:<36}", text), 2, [235, 225, 200, 255]);
        if let Some(mut img) = images.get_mut(handle) {
            *img = rgba_image(w, h, d);
        }
    }
}

// ---------- Interface couleur ----------

/// Les molettes de filtration n'apparaissent qu'en mode couleur.
fn color_ui_visual(lab: Res<Lab>, mut q: Query<(&ColorOnly, &mut Sprite)>) {
    let color = lab.0.mode == Mode::Color;
    for (c, mut s) in &mut q {
        let a = if color { c.0[3] } else { 0.0 };
        s.color = Color::srgba(c.0[0], c.0[1], c.0[2], a);
    }
}

/// Valeurs de filtration sous les molettes : « C 40 M 54 J 0 ».
fn filt_label(
    lab: Res<Lab>,
    en: Res<Enlarger>,
    labels: Res<InfoLabels>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<Option<(bool, i32, i32, i32, preferences::Language)>>,
    language: Res<preferences::Language>,
) {
    let color = lab.0.mode == Mode::Color;
    let key = (
        color,
        en.filt.c as i32,
        en.filt.m as i32,
        en.filt.y as i32,
        *language,
    );

    if *last == Some(key) {
        return;
    }
    *last = Some(key);

    let text = if color {
        format!(
            "C{:3.0} M{:3.0} {}{:3.0}",
            en.filt.c,
            en.filt.m,
            if *language == preferences::Language::English { "Y" } else { "J" },
            en.filt.y
        )
    } else {
        String::new()
    };

    let (w, h, d) = font::render_text(&format!("{:<14}", text), 2, [235, 225, 200, 255]);

    if let Some(mut img) = images.get_mut(&labels.filt) {
        *img = rgba_image(w, h, d);
    }
}

// ---------- Retour visuel des molettes ----------

fn spawn_dyn_label(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    pos: Vec3,
    chars: usize,
) -> Handle<Image> {
    let (w, h, d) = font::render_text(
        &" ".repeat(chars),
        2,
        [235, 225, 200, 255],
    );

    let handle = images.add(rgba_image(w, h, d));

    commands.spawn((
        Sprite {
            image: handle.clone(),
            custom_size: Some(Vec2::new(w as f32, h as f32)),
            ..default()
        },
        Transform::from_xyz(pos.x.round(), pos.y.round(), pos.z),
    ));

    handle
}
fn spawn_menu_dyn_label(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    pos: Vec3,
    chars: usize,
) -> Handle<Image> {
    let (w, h, d) = font::render_text(
        &" ".repeat(chars),
        2,
        [235, 225, 200, 255],
    );

    let handle = images.add(rgba_image(w, h, d));

    commands.spawn((
        Sprite {
            image: handle.clone(),
            custom_size: Some(Vec2::new(w as f32, h as f32)),
            ..default()
        },
        Transform::from_xyz(pos.x.round(), pos.y.round(), pos.z),
        MenuElement,
    ));

    handle
}

/// La tête monte et descend le long de la colonne avec le grandissement, et un cadre
/// lumineux montre la taille de l'image sur le chevalet (comme la lampe de mise au point).
fn enlarger_visual(
    en: Res<Enlarger>,
    selected: Res<SelectedFrame>,
    negs: Res<Negatives>,
    mut heads: Query<(&EnlargerHead, &mut Transform), Without<EnlargerColumn>>,
    mut column: Query<(&mut Transform, &mut Sprite), (With<EnlargerColumn>, Without<EnlargerHead>, Without<FrameGuide>)>,
    mut guide: Query<&mut Sprite, (With<FrameGuide>, Without<EnlargerColumn>)>,
) {
    let off = 25.0 * en.scale.ln();
    for (h, mut t) in &mut heads {
        t.translation.y = h.0 + off;
    }
    let head_y = 230.0 + off;
    let base_y = -300.0;
    for (mut t, mut s) in &mut column {
        s.custom_size = Some(Vec2::new(40.0, head_y - base_y));
        t.translation.y = (head_y + base_y) / 2.0;
    }
    let sel = selected.0.and_then(|i| negs.0.get(i)).and_then(|n| n.as_ref());
    for mut s in &mut guide {
        match sel {
            Some(neg) if en.running.is_none() => {
                let hh = PROJ_H1 * en.scale;
                let ww = hh * neg.w as f32 / neg.h as f32;
                s.image = neg.preview.clone();
                s.custom_size = Some(Vec2::new(ww, hh));
                s.color = Color::srgba(1.0, 0.92, 0.80, 0.85);
            }
            _ => s.color = Color::srgba(1.0, 0.85, 0.6, 0.0),
        }
    }
}

/// Valeurs sous les molettes : temps en secondes, grandissement et hauteur d'image en cm
/// (×1,00 = 12 cm de haut).
fn knob_value_labels(
    en: Res<Enlarger>,
    labels: Res<InfoLabels>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<Option<(i32, i32)>>,
) {
    let key = (en.secs.round() as i32, (en.scale * 100.0).round() as i32);
    if *last == Some(key) {
        return;
    }
    *last = Some(key);
    let timer = format!("{:^12}", format!("{:.0} S", en.secs));
    let size = format!("{:^12}", format!("X{:.2} H{:.0}CM", en.scale, 18.0 * en.scale));
    for (handle, text) in [(&labels.timer_val, timer), (&labels.size_val, size)] {
        let (w, h, d) = font::render_text(&text, 2, [255, 235, 160, 255]);
        #[allow(unused_mut)]
        if let Some(mut img) = images.get_mut(handle) {
            *img = rgba_image(w, h, d);
        }
    }
}

/// Message éphémère (≈ 2 s) : de combien la molette vient de modifier la valeur.
fn toast_label(
    time: Res<Time>,
    toast: Res<Toast>,
    labels: Res<InfoLabels>,
    mut images: ResMut<Assets<Image>>,
    mut last: Local<String>,
) {
    let text = if time.elapsed_secs() < toast.until { toast.text.clone() } else { String::new() };
    if *last == text {
        return;
    }
    *last = text.clone();
    let (w, h, d) = font::render_text(&format!("{:^36}", text), 2, [255, 235, 160, 255]);
    #[allow(unused_mut)]
    if let Some(mut img) = images.get_mut(&labels.toast) {
        *img = rgba_image(w, h, d);
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    fn paper() -> Vec2 {
        Vec2::new(13.0, 18.0) * UNITS_PER_CM
    }

    #[test]
    fn bigger_scale_shows_a_smaller_part_of_the_negative() {
        let c = paper_to_neg(0.0, 0.0, 0.75, 2.0, paper()).unwrap();
        assert!((c.0 - 0.5).abs() < 1e-6 && (c.1 - 0.5).abs() < 1e-6);
        let near = paper_to_neg(30.0, 0.0, 0.75, 0.8, paper()).unwrap().0 - 0.5;
        let far = paper_to_neg(30.0, 0.0, 0.75, 2.0, paper()).unwrap().0 - 0.5;
        assert!(near > far);
    }

    #[test]
    fn small_scale_leaves_white_borders() {
        assert!(paper_to_neg(35.0, 0.0, 0.75, 0.3, paper()).is_none());
        assert!(paper_to_neg(0.0, 0.0, 0.75, 0.3, paper()).is_some());
    }

    #[test]
    fn blades_keep_margins() {
        assert!(paper_to_neg(44.0, 0.0, 0.75, 5.0, paper()).is_none());
        assert!(paper_to_neg(0.0, 60.0, 0.75, 5.0, paper()).is_none());
    }
}
