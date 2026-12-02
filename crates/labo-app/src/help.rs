//! Mode d'emploi affiché depuis le menu d'accueil.
//! Lignes commençant par « # » : sous-titres. Largeur maximale : 96 caractères (police 5x7 à l'échelle 2).

pub const MAX_COLS: usize = 96;
pub const MAX_LINES: usize = 25;

pub const PAGES: &[(&str, &[&str])] = &[
    ("BIENVENUE", &[
        "# PRINCIPE",
        "Le Labo Photo simule une chambre noire argentique en temps réel : tu exposes un papier sous",
        "l'agrandisseur, tu le développes dans trois bains, tu le fais sécher, puis tu l'exportes en PNG.",
        "Tout suit l'horloge réelle : un bain de 2 minutes dure vraiment 2 minutes.",
        "",
        "# DÉMARRER UN PROJET (CETTE PAGE)",
        "- MODE : NOIR ET BLANC ou COULEUR (négatif à masque orangé, filtration cyan/magenta/jaune).",
        "- IMAGES : jusqu'à 6 images JPG/PNG du dossier du programme, ce sont tes négatifs.",
        "- FERMETURE : STRICT = les bains continuent pendant ton absence (horloge murale).",
        "  TOLERANT = le temps des bains est figé à la fermeture.",
        "- SÉCHAGE : durée avant de pouvoir exporter une épreuve (1 min pour tester, jusqu'à 6 h).",
        "- NOUVEAU PROJET démarre. REPRENDRE retrouve la dernière sauvegarde.",
        "",
        "# RETOUR AU MENU",
        "Le bouton MENU, en haut à gauche de chaque zone, sauvegarde le projet et revient ici.",
        "Tu peux alors reprendre ce projet, ou en commencer un autre (couleur ou noir et blanc).",
        "Un nouveau projet met l'ancienne sauvegarde de côté dans le dossier labo_projet.bak.",
    ]),
    ("SE DÉPLACER ET LA LUMIÈRE", &[
        "# LES 4 ZONES",
        "- 1 = TABLE : négatifs, boîte de papier, corbeille, boîte de rangement, sélecteur de lumière.",
        "- 2 = AGRANDISSEUR : réglages, chevalet, cartons, volet.",
        "- 3 = PAILLASSE : les trois bacs (révélateur, arrêt, fixateur).",
        "- 4 = FIL À LINGE : séchage des épreuves.",
        "Navigue avec les touches 1 à 4, ou avec les barres < et > sur les côtés de l'écran.",
        "",
        "# LA LUMIÈRE (touche L, ou sélecteur sur la table : clique BLANC, ROUGE ou ÉTEINT)",
        "- BLANCHE : tout est visible, mais le papier est voilé très vite !",
        "- ROUGE : lumière inactinique, le papier la craint à peine. C'est la lumière de travail.",
        "- ÉTEINTE : noir complet, rien ne peut voiler le papier.",
        "Le papier reste sensible à la lumière tant qu'il n'a pas reçu 3 minutes de fixateur.",
        "Un papier sorti de la boîte en lumière blanche est déjà voilé.",
    ]),
    ("LA TABLE", &[
        "# NÉGATIFS",
        "Les vignettes en haut sont tes négatifs. Clique sur l'une d'elles pour la choisir :",
        "elle est alors projetée sur le chevalet de l'agrandisseur.",
        "",
        "# PAPIER",
        "- Trois boutons au-dessus de la boîte de papier règlent le FORMAT, le SENS (portrait ou",
        "  paysage) et la SURFACE de la prochaine feuille. Un clic passe à la valeur suivante.",
        "- Clique sur la boîte de papier : une feuille est dans ta main et suit la souris.",
        "  Clique pour la poser : sur le chevalet, dans un bac, sur le fil, ou sur la table.",
        "",
        "# CORBEILLE",
        "Dépose-y une épreuve ratée : elle est supprimée définitivement, fichiers compris.",
        "",
        "# BOÎTE DE RANGEMENT",
        "- Dépose-y une épreuve sèche et décrochée pour la ranger.",
        "- Clique sur la boîte pour l'ouvrir : tu revois toutes tes épreuves (flèches : pages).",
        "- Clique sur une épreuve pour la ressortir. Échap ou clic droit : fermer.",
    ]),
    ("L'AGRANDISSEUR : RÉGLAGES", &[
        "# NÉGATIF ET ANALYSEUR",
        "L'encadré en haut à droite décrit le négatif choisi et la pose conseillée.",
        "Touche A : applique les réglages conseillés (la pose et, en couleur, la filtration).",
        "",
        "# RÉGLAGES (molette de la souris sur la molette, ou touches du clavier)",
        "- TEMPS : molette ou flèches haut/bas. Pas de 1 s jusqu'à 30 s, puis de 5 s (300 s max).",
        "- TAILLE : molette ou flèches gauche/droite, de X0.5 à X2.5. À X1.00 l'image fait 18 cm",
        "  de haut. Plus l'image est grande, moins elle est lumineuse : la pose augmente avec le",
        "  carré du grandissement.",
        "- COULEUR : trois molettes CYAN, MAGENTA, JAUNE (filtration en unités CC, par pas de 5,",
        "  de 0 à 200). Ajouter de la filtration d'une couleur la diminue sur l'épreuve.",
        "",
        "# CADRAGE",
        "La tête monte avec le grandissement. Le cadre lumineux sur le chevalet montre la taille et",
        "le cadrage de l'image. Le chevalet laisse une petite marge blanche : un grandissement fort",
        "recadre la photo, un grandissement faible l'entoure de blanc.",
    ]),
    ("L'AGRANDISSEUR : EXPOSER", &[
        "# EXPOSER",
        "1. Prends une feuille sur la table, amène-la sur le chevalet et clique pour la poser.",
        "2. Règle le temps, la taille (et la filtration en couleur), place des cartons si besoin.",
        "3. Passe en lumière rouge, puis appuie sur le bouton poussoir (ou sur ESPACE).",
        "Pendant l'exposition, le cadran du minuteur redescend vers zéro. Les réglages sont figés",
        "au lancement. Tu peux exposer plusieurs fois la même feuille, même avec un autre négatif.",
        "",
        "# CARTONS (en bas de la zone)",
        "Déplace un carton sur l'image pour retenir la lumière.",
        "- MOLETTE : opacité.  T : texture (uni, grain, trame).  M : mouvement pendant la pose",
        "  (fixe, va-et-vient, orbite).",
        "- + CARTON PERSO : importe tes propres cartons. Mets des images PNG ou JPG dans le dossier",
        "  cartons/ (à côté du programme). PNG transparent : l'opaque bloque la lumière. Sans",
        "  transparence : le noir bloque la lumière. Suppr. retire un carton importé.",
        "",
        "# VOLET (bouton VOLET)",
        "Clic : OFF, BANDES (bande d'essai), BALAYAGE. Molette : nombre de bandes. La bande d'essai",
        "donne à chaque bande une pose différente (la première reçoit toute la pose). Le balayage",
        "découvre l'image de gauche à droite.",
    ]),
    ("LA PAILLASSE : DÉVELOPPEMENT", &[
        "# LES TROIS BAINS",
        "- RÉVÉLATEUR : 2 min (de 90 à 150 s). L'image apparaît. Trop court : pâle et plate.",
        "  Trop long : voile gris dans les blancs.",
        "- ARRÊT : 30 s. Il stoppe le développement.",
        "- FIXATEUR : 3 min au moins. L'image devient stable et insensible à la lumière.",
        "",
        "# GESTES",
        "- Clique sur une feuille pour la prendre, puis sur un bac pour la plonger. Clique sur la",
        "  feuille pour la ressortir.",
        "- Un chronomètre à LED sous chaque feuille compte son temps dans le bac. Si tu sors la",
        "  feuille trop tôt, replonge-la : le compteur reprend là où il en était.",
        "- AGITATION : maintiens le clic droit au-dessus d'un bac et secoue la souris. Le bain agit",
        "  jusqu'à 30 % plus vite.",
        "- Plusieurs feuilles dans un même bac : leurs chronomètres sont décalés pour rester lisibles.",
    ]),
    ("LE FIL À LINGE ET L'EXPORT", &[
        "# SÉCHAGE",
        "Dépose une épreuve fixée sur le fil : deux pinces l'accrochent. Elle sèche pendant la durée",
        "choisie au menu, et un chronomètre indique le temps restant.",
        "- Clic droit sur une épreuve sèche : elle est décrochée et exportée. Clique ensuite pour",
        "  la poser sur la table.",
        "- Clic droit sur une épreuve de la table : nouvel export.",
        "",
        "# EXPORT",
        "Le fichier epreuve_N.png est écrit dans le dossier du programme, en pleine résolution",
        "(3000 px de large au maximum), au format du papier et avec sa surface (mat, grain...).",
        "Le journal affiché dans la console suit l'export.",
    ]),
    ("LES PAPIERS", &[
        "# FORMATS (en cm)",
        "9X13, 10X15, 13X13, 13X18, 15X21, 18X24, 20X25, 20X30 et 24X30, en portrait ou en paysage.",
        "Les feuilles sont à l'échelle. Les plus grandes se chevauchent un peu dans les bacs.",
        "",
        "# SURFACES",
        "- BRILLANT : les noirs les plus profonds, avec un reflet.",
        "- PERLE : presque brillant, grain très fin.",
        "- MAT : noirs moins profonds, aucun reflet.",
        "- GAUFRÉ : trame de toile en relief.",
        "- GRANULEUX : grain marqué.",
        "La surface change le rendu à l'écran et dans l'export.",
        "",
        "# CADRER LA PHOTO",
        "Règle la TAILLE jusqu'à ce que le cadre lumineux corresponde à la feuille. Une image 3:4",
        "sur une feuille 3:4 demande un grandissement un peu inférieur pour être vue en entier.",
    ]),
    ("SAUVEGARDE ET CONSEILS", &[
        "# SAUVEGARDE",
        "Le projet est sauvegardé automatiquement toutes les 5 secondes dans le dossier labo_projet",
        "(variable d'environnement LABO_PROJET pour en choisir un autre). Les feuilles dans les bacs,",
        "sur le fil, sur la table ou dans la boîte sont conservées, ainsi que les cartons importés.",
        "",
        "# CONSEILS",
        "- Valeurs de départ en noir et blanc : pose 20 s à X1.00, révélateur 120 s, arrêt 30 s,",
        "  fixateur 180 s.",
        "- Épreuve trop claire : expose plus longtemps. Trop sombre : expose moins.",
        "- Pour trouver la bonne pose, fais une bande d'essai avec le volet.",
        "- Couleur : la touche A donne la filtration d'un gris neutre. Affine ensuite C, M et J.",
        "- Un voile gris sur toute l'épreuve vient souvent d'une lumière blanche ou d'un révélateur",
        "  trop long.",
        "- Si tu ne vois rien, vérifie la lumière (touche L).",
    ]),
    ("TOUCHES ET GESTES", &[
        "# CLAVIER",
        "- 1 à 4 : changer de zone.            - L : changer la lumière.",
        "- A : réglages conseillés.            - ESPACE : lancer l'exposition.",
        "- FLÈCHES HAUT/BAS : temps.           - FLÈCHES GAUCHE/DROITE : taille.",
        "- T / M sur un carton : texture / mouvement.   - SUPPR. sur un carton importé : le retirer.",
        "- ÉCHAP : fermer une fenêtre (boîte, import, ce mode d'emploi).",
        "",
        "# SOURIS",
        "- Clic : choisir, prendre une feuille, la poser, ouvrir la boîte.",
        "- Molette sur une molette ou un carton : régler.",
        "- Clic droit maintenu sur un bac, en secouant : agiter le bain.",
        "- Clic droit sur une épreuve du fil ou de la table : décrocher et exporter.",
        "",
        "Bon tirage !",
    ]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_fit_the_screen() {
        for (title, lines) in PAGES {
            assert!(lines.len() <= MAX_LINES, "{title}: trop de lignes");
            for l in lines.iter() {
                let body = l.strip_prefix("# ").unwrap_or(l);
                assert!(body.chars().count() <= MAX_COLS, "ligne trop longue : {body}");
            }
        }
    }

    #[test]
    fn only_characters_known_by_the_font() {
        let ok = ":-.,/()!?'+_=<>% ";
        let accents = "ÉÈÊËÀÂÄÔÖÎÏÛÙÜÇ";
        for (title, lines) in PAGES {
            for c in title.chars().chain(lines.iter().flat_map(|l| l.chars())) {
                let u = c.to_uppercase().next().unwrap_or(c);
                assert!(
                    u.is_ascii_alphanumeric() || ok.contains(u) || accents.contains(u),
                    "caractère non géré par la police : {c:?}"
                );
            }
        }
    }
}
