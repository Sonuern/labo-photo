# Labo Photo

Simulateur de **chambre noire argentique en temps réel**, écrit en Rust avec [Bevy](https://bevyengine.org/) 0.20.

Tu exposes un papier sous l'agrandisseur, tu le développes dans trois bains, tu le fais sécher, puis tu l'exportes en PNG.
Tout suit l'horloge réelle : un bain de 2 minutes dure vraiment 2 minutes.

## Fonctionnalités

- **Noir et blanc ou couleur** : négatif à masque orangé, filtration cyan/magenta/jaune et papier à trois couches.
- **Exposition en temps réel** : réglage du temps et du grandissement, cartons de masquage (opacité, texture, mouvement), volet (bandes d'essai, balayage) et analyseur de négatif (pose et filtration conseillées).
- **Cartons personnalisés** : importe tes propres images dans le dossier `cartons/`.
- **Développement photographique** : révélateur, bain d'arrêt, fixateur, agitation des bacs et chronomètres LED.
- **Fixage progressif** : la sensibilité résiduelle du papier à la lumière diminue avec le temps passé dans le fixateur. Une épreuve suspendue trop tôt peut subir une détérioration progressive pendant le séchage.
- **Lumière de laboratoire** : blanche, rouge ou éteinte, avec voile photographique en lumière blanche.
- **Papiers photographiques** : formats standards (9×13 à 24×30 cm, portrait ou paysage) et surfaces (brillant, perlé, mat, gaufré, granuleux), avec reflet sur le papier brillant.
- **Séchage et album photo** : suspension des épreuves sur un fil avec des pinces, rangement dans un album avec classement automatique selon le format.
- **Export** : épreuves en PNG pleine résolution.
- **Sauvegarde automatique** et reprise du projet (fermeture stricte ou tolérante).
- **Interface bilingue français-anglais** et mode d'emploi intégré au simulateur.

## Téléchargement

La dernière version stable de **Labo Photo** est disponible sur GitHub :

**[Télécharger Labo Photo v0.2.0](https://github.com/Sonuern/labo-photo/releases/latest)**

Deux versions sont proposées :

- **Linux x86_64** : exécutable `labo-app`.
- **Windows x86_64** : exécutable `labo-app.exe`.

Chaque archive contient l'exécutable, la licence et les ressources graphiques nécessaires au fonctionnement du simulateur (images et cartons).

## Prérequis

- [Rust](https://rustup.rs/) récent (édition 2024).
- Sous Linux, les bibliothèques de Bevy (voir la [documentation Bevy](https://bevyengine.org/learn/quick-start/getting-started/setup/#linux)) :

  ```bash
  sudo apt install g++ pkg-config libx11-dev libasound2-dev libudev-dev libxkbcommon-x11-0 libwayland-dev libxkbcommon-dev
  ```

## Lancer

```bash
cargo run -p labo-app
```

Le premier démarrage est long (compilation de Bevy). Lance le programme **depuis la racine du dépôt** : le menu liste
les images JPG/PNG du dossier courant, qui deviennent tes négatifs. Mets-y tes propres photos : elles ne sont jamais
envoyées sur GitHub (voir `.gitignore`).

Dossiers et fichiers créés à l'exécution :

| Chemin | Contenu |
| --- | --- |
| `labo_projet/` | sauvegarde du projet (`LABO_PROJET=autre_dossier` pour en choisir un autre) |
| `labo_projet.bak/` | ancienne sauvegarde, mise de côté quand tu commences un nouveau projet |
| `cartons/` | images PNG/JPG à importer comme cartons (PNG transparent : l'opaque bloque la lumière ; sinon le noir bloque) |
| `epreuve_N.png` | épreuves exportées |

## Tests

```bash
cargo test
```

Planches de calibrage (courbe du papier, couleur) :

```bash
cargo run -p labo-render --example calibrate
cargo run -p labo-render --example calibrate_color
```

## Architecture

| Crate | Rôle |
| --- | --- |
| `labo-core` | états d'une épreuve, compteurs de bains, projet, réglages, horloge murale (sans dépendance graphique) |
| `labo-render` | modèle physique : exposition, courbe de développement, couleur (CPU, sans dépendance) |
| `labo-app` | application Bevy : scène, interactions, persistance, police bitmap, textures procédurales, mode d'emploi |

## Remerciements

Labo Photo a été conçu et développé par Sonuern avec l'assistance de **ChatGPT (GPT-6), l'intelligence artificielle d'OpenAI**.

Cette collaboration a notamment porté sur la conception du logiciel, l'architecture du projet, l'écriture et l'amélioration du code, la résolution des problèmes techniques, les tests et la préparation de sa distribution sous Linux et Windows.

Ce projet illustre les possibilités d'une collaboration entre un développeur humain et une intelligence artificielle.

## Licence

[MIT](LICENSE)
# labo-photo
