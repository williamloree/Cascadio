<p align="center"><img src="assets/logo.svg" width="96" height="96" alt=""></p>

<h1 align="center">Cascadio</h1>

<p align="center">Choisis où joue chaque application : le navigateur sur l'enceinte, le jeu sur le casque, et ce que tu veux dans OBS. Un seul exe Windows, libre et gratuit.</p>

<p align="center">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-24c8db?logo=tauri&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-b7410e?logo=rust&logoColor=white">
  <img alt="Plateforme" src="https://img.shields.io/badge/plateforme-Windows%2010%2F11-0078d4">
  <a href="https://github.com/williamloree/Cascadio/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/williamloree/Cascadio?label=release"></a>
  <a href="https://github.com/williamloree/Cascadio/actions/workflows/ci.yml"><img alt="Build" src="https://github.com/williamloree/Cascadio/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Taille" src="https://img.shields.io/badge/exe-7%2C9%20Mo-5fa04e">
  <img alt="Licence" src="https://img.shields.io/badge/licence-MIT-blue">
</p>

<p align="center">Fait par William Loree.</p>

![La table de Cascadio, avec des données d'exemple. En haut, ce qui joue : Google Chrome, Rocket League et un micro. En bas, les sorties : haut-parleurs, casque, sortie stream et enregistrement. Entre les deux, des câbles rouges et bleus passent par les effets Gauche / droite, Anti-bruit et Compresseur.](assets/screenshots/table.png)

Cascadio est une table de studio où le son descend : ce qui joue en haut, les sorties en bas, les effets entre les deux. Tu tires un câble, et l'application change de sortie. Quand le lien est direct, Windows la déplace lui-même : aucun retard, aucun son en double.

## Installer

Télécharge `cascadio-setup.exe` depuis la [dernière release](https://github.com/williamloree/Cascadio/releases/latest) et lance-le. Cascadio arrive dans le menu Démarrer et se désinstalle depuis les paramètres de Windows, sans droits administrateur.

Sans installation : télécharge `cascadio.exe`, range-le où tu veux et lance-le. Pour passer ensuite à l'installeur, quitte d'abord Cascadio (clic droit près de l'horloge), puis supprime l'ancien exe : tes réglages restent. Si « Lancer avec Windows » était coché, décoche-le et recoche-le.

Dans les deux cas, Cascadio se met à jour tout seul et marche sans Internet, sauf YouTube, la recherche de sons, les mises à jour et l'installation de la sortie stream. Il faut Windows 10 (2004) ou 11, en 64 bits.

L'exe n'a pas de certificat Microsoft : au premier lancement, SmartScreen peut afficher un avertissement. Pour vérifier le fichier, compare son empreinte à celle de `cascadio.exe.sha256` :

```powershell
(Get-FileHash cascadio.exe -Algorithm SHA256).Hash.ToLower()
```

## Premiers pas

1. Clique sur une application en haut, puis sur une sortie en bas : les deux se posent sur la table.
2. Tire un câble de l'une à l'autre. Le rouge est la gauche, le bleu la droite ; le premier câble amène l'autre.
3. Mets l'interrupteur sur « En marche ».

Pour envoyer du son dans OBS, clique sur « Créer la sortie stream ». Cascadio installe [VB-CABLE](https://www.vb-cable.com), le câble virtuel de VB-Audio (donationware), après ton accord. Dans OBS, ajoute une source « Capture audio (entrée) » et choisis « CABLE Output ».

## Ce que tu vois

| Dans la fenêtre | Signification |
|---|---|
| **Ce qui joue**, en haut | Les applications qui utilisent le son, et les micros. Clique ou glisse pour les poser. |
| **Où ça sort**, en bas | Les sorties du PC, la sortie stream et l'enregistrement. |
| **Effets**, à gauche | Un effet lâché sur un câble se place dessus. |
| **Curseurs** | Le volume, avec le niveau de chaque canal dans la rainure. Double-clic pour revenir à la valeur de départ. |
| **Boutons rotatifs** | Glisse vers le haut ou le bas (`Maj` pour être précis), ou clique sur la valeur pour la taper. |
| **Volume dans le stream** | Ce qu'entendent tes spectateurs, sans changer ce que tu entends. |
| **retard, pertes, qualité, processeur** | Le retard ajouté aux sons copiés, les petites coupures, la fréquence de travail et la part du processeur. |
| **Onglets** | Un schéma par situation. Clique sur le nom de l'onglet ouvert pour le renommer. |

| Raccourci | Effet |
|---|---|
| `Ctrl+Z`, `Ctrl+Y` | Annuler, rétablir |
| `Suppr` | Retirer le bloc ou le câble choisi |
| `Alt` + clic sur un câble | Choisir un seul canal |

### Les effets

| Effet | À quoi il sert |
|---|---|
| Volume | Monter ou baisser le son à cet endroit |
| Gauche / droite | Placer le son dans l'espace, régler chaque côté |
| Égaliseur | Un curseur « Basses », et dix bandes de 32 Hz à 16 kHz |
| Sélecteur | Brancher deux micros (ou plus) et choisir lequel passe |
| Anti-bruit | Garder la voix, enlever ventilateur et clavier (RNNoise) |
| Porte de bruit | Couper le micro quand tu ne parles pas |
| Compresseur, limiteur | Rapprocher sons forts et faibles, fixer un plafond |
| Saturation, écho, réverbération | Donner du grain ou de l'espace |
| Modificateur de voix | Changer la hauteur, ajouter robot, radio ou écho |

### Soundboard

Le bouton **Soundboard**, en haut à droite, ouvre une grille de sons à lancer d'un clic. Cherche un son sur [Myinstants](https://www.myinstants.com), ajoute-le, puis relie le bloc Soundboard aux sorties qui doivent l'entendre. Les sons se superposent, et « Tout arrêter » les coupe tous.

Les sons sont publiés par les utilisateurs de Myinstants : vérifie que tu as le droit de les diffuser dans un stream.

### Voix

Le bouton **Voix** place le modificateur entre ton micro et ses sorties, puis change de voix d'un clic : grave, aiguë, hélium, géant, démon, robot, alien, radio, grotte. Dans Discord ou un jeu, choisis « CABLE Output » comme micro et relie ta voix à la sortie stream.

### Tablette et téléphone

Le bouton **Tablette** ouvre une page où tu composes un écran de boutons : sons, voix et « Tout arrêter ». Coche « Ouvrir la page tablette », puis scanne le QR code avec ta tablette ou ton téléphone, sur le même Wi-Fi. Tu peux aussi taper l'adresse et le code à 5 chiffres. Rien à installer sur la tablette, qui reste connectée 30 jours. Chaque bouton se déplace à la souris, et peut avoir sa couleur et sa photo. Les blocs de ton schéma se posent aussi sur la tablette : un volume devient un curseur, un sélecteur change de micro, un autre effet s'active ou se coupe. « Sorties et micros » ajoute le volume de chaque appareil et un bouton pour le couper, dans tout Windows. Un double-clic sur le nom d'un bloc le renomme.

La première fois, Windows demande l'autorisation de passer le pare-feu : accepte pour les **réseaux privés**.

### YouTube depuis le téléphone

En haut, clique sur **YouTube du téléphone** : le bloc se pose sur la table, et ton PC apparaît dans l'appli YouTube, sous **Caster**. Relie le bloc à une sortie, comme une application, avec des effets si tu veux. Seul le son arrive, commandé par le téléphone ; l'icône en forme d'œil, sur le bloc, montre ou cache la vidéo. Un double-clic sur le nom du bloc change le nom vu par les téléphones.

Le téléphone et le PC doivent être sur le même réseau. Tant que le bloc est sur la table, toute personne de ce réseau peut lancer une vidéo : retire le bloc pour disparaître de la liste. Cette fonction dépend de YouTube, qui peut la changer sans prévenir.

### Onglets du navigateur

Chaque onglet de Chrome, Edge, Brave ou Opera peut devenir un bloc à part : la musique sur l'enceinte, la vidéo dans le casque. En haut, clique sur **Onglets du navigateur**, coche « Recevoir le son des onglets » et suis les étapes pour ajouter la petite extension, une seule fois. Ensuite, clique sur l'icône Cascadio dans un onglet : il apparaît dans « Ce qui joue », sous le nom de son site. Un nouveau clic l'arrête.

Tant que son bloc n'est relié à rien, ou quand Cascadio est arrêté, l'onglet joue normalement dans le navigateur. Le son passe toujours par la copie, avec son petit retard : sur une vidéo, l'image peut avoir un peu d'avance.

### Tes voix

Règle le bloc **Modificateur de voix**, ouvre le panneau **Voix**, donne un nom et clique sur **Enregistrer**. L'icône de partage met la voix dans un petit fichier `.cascadio-voix`, à envoyer à qui tu veux ; **Importer une voix** ajoute celle d'un autre.

### Raccourcis clavier

Menu ☰, **Raccourcis clavier** : une combinaison pour chaque son, chaque voix, « Arrêter tous les sons » et le micro. Ils marchent dans tous les programmes. Celui du micro coupe ou rouvre les micros de la table ou, s'il n'y en a pas, le micro par défaut de Windows. Deux notes descendent quand le micro se coupe, et montent quand il se rouvre ; un point rouge reste sur l'icône près de l'horloge tant qu'il est coupé.

### Sauvegarder, changer de PC

Menu ☰, **Tout sauvegarder** met les schémas, les voix, les raccourcis, l'écran de la tablette, les sons et les images dans un fichier `.cascadio`. **Restaurer** remplace tout ; les réglages d'avant sont gardés dans `avant-restauration.cascadio`, à côté de `config.json`. Sur un autre PC, les sorties et les micros sont différents : remplace leurs blocs.

### Appareils audio

En bas, **Gérer les appareils** active ou désactive les sorties et les micros de Windows. Un appareil décoché disparaît de toutes les applications, jusqu'à ce que tu le recoches. Le bouton micro d'un bloc le coupe dans tout Windows, sans le désactiver.

Le curseur d'une sortie dit ce qu'il règle : « Volume de l'appareil » quand Windows commande directement l'enceinte ou le casque, « Volume de Windows » sinon. Windows ne donne qu'un seul des deux par appareil.

Un clic droit sur une sortie ou un micro, en haut, en bas ou sur la table, permet d'en faire l'appareil **par défaut de Windows**.

### Près de l'horloge

<img align="right" width="285" src="assets/screenshots/mini.png" alt="La petite fenêtre de Cascadio : pour chaque application, son volume et des boutons pour choisir ses sorties.">

Fermer la fenêtre laisse Cascadio près de l'horloge. Un clic sur son icône ouvre une petite fenêtre avec chaque application, son volume et ses sorties. Le clic droit permet de mettre en pause ou de quitter.

Quand tu arrêtes ou quittes Cascadio, chaque application ouverte retrouve sa sortie et son volume d'avant.

<br clear="right">

## Comment ça marche

| Situation | Ce que fait Cascadio | Retard ajouté |
|---|---|---|
| Une application, une sortie | Windows la déplace | aucun |
| La même, sur une deuxième sortie ou dans le stream | Elle est copiée | environ 50 ms sur la copie |
| Avec un effet, ou un seul canal | L'original est baissé de 80 dB, la version transformée est jouée | environ 50 ms |
| Windows ne la déplace pas (vieille application) | Elle est copiée, sans la relancer | environ 50 ms |

Le déplacement passe par une interface de Windows que Microsoft ne documente pas, celle de son propre mélangeur de volume. Si elle disparaît un jour, Cascadio passe tout par la copie, qui n'emploie que des fonctions documentées.

| Fichier | Rôle |
|---|---|
| `src-tauri/src/model.rs` | Blocs, câbles, réglages et leurs limites |
| `src-tauri/src/plan.rs` | Décide de ce qui est déplacé, copié ou baissé |
| `src-tauri/src/dsp.rs` | Les effets |
| `src-tauri/src/voice.rs` | Le modificateur de voix et ses préréglages |
| `src-tauri/src/sounds.rs` | La soundboard et la recherche sur Myinstants |
| `src-tauri/src/tablet.rs`, `auth.rs` | La page tablette, son serveur et son code d'accès |
| `src-tauri/src/cast.rs` | Le PC dans la liste « Caster » de YouTube |
| `src-tauri/src/tabs.rs`, `extension/` | Les onglets du navigateur et leur extension |
| `src-tauri/src/mixer.rs` | Capture, mélange, lecture et fichiers WAV |
| `src-tauri/src/engine.rs` | Applique le plan et rend tout à l'arrêt |
| `src-tauri/src/win.rs` | Les appels à Windows |
| `src-tauri/src/updater.rs` | Mises à jour signées |
| `src-tauri/src/backup.rs` | Sauvegarde et restauration en un fichier |
| `src-tauri/windows/hooks.nsi` | L'installeur ferme Cascadio proprement |
| `src/` | L'interface (React, React Flow, Tailwind) |

## Ce que ça coûte

| | Mesure |
|---|---|
| Taille de l'exe | 7,9 Mo |
| Processeur, près de l'horloge | environ 2 % d'un seul cœur |
| Processeur, fenêtre ouverte | environ 8 % d'un seul cœur |
| Mémoire | environ 250 Mo, presque tout pour WebView2, le moteur d'affichage de Windows |
| Retard des sons copiés | 52 ms |

Relevés le 30/12/2026 sur une seule machine sous Windows 11, sans effet actif : à titre indicatif.

## Mises à jour

Une minute après le lancement, puis toutes les 6 heures, Cascadio regarde la dernière release de ce dépôt. Une version plus récente est téléchargée, vérifiée (SHA-256 et signature ed25519), puis mise en place sans rien demander. Il redémarre quand aucune fenêtre n'est ouverte et qu'aucun son ne passe par lui ; sinon, elle servira au prochain lancement.

Pour publier une version : augmenter `version` dans `src-tauri/Cargo.toml` et `package.json`, puis pousser sur `main`. Détails et clé de signature : [docs/mises-a-jour.md](docs/mises-a-jour.md).

## Sécurité

- **Lu** : le son des applications et des micros posés sur la table.
- **Écrit** : `%APPDATA%\fr.williamloree.cascadio\config.json`, les sons ajoutés dans le dossier `sounds` voisin, les enregistrements dans `Musique\Cascadio`, et l'exe lui-même lors d'une mise à jour.
- **Réseau** : GitHub pour les mises à jour, vb-audio.com seulement si tu demandes la sortie stream, et myinstants.com seulement quand tu cherches ou ajoutes un son. La page tablette, éteinte au départ, ouvre un port (4680 à 4689) sur ton réseau local. Le bloc YouTube, absent au départ, répond aux recherches d'appareils (UDP 1900), ouvre un port (4690 à 4699) et affiche youtube.com quand un téléphone le demande. Les onglets, éteints au départ, arrivent par le port 4700, fermé au réseau. Aucune télémétrie.
- **Droits** : aucun droit administrateur, sauf pour l'installateur de VB-CABLE, dont l'empreinte est vérifiée avant.

La revue complète et les risques acceptés : [docs/securite.md](docs/securite.md).

## Compiler

Il faut Rust stable, Node LTS, pnpm et la chaîne d'outils MSVC.

```powershell
pnpm install
pnpm tauri dev                 # développement
pnpm tauri build               # src-tauri\target\release\cascadio.exe, et l'installeur dans bundle\nsis
```

`pnpm dev`, puis http://localhost:1430, montre l'interface avec des données d'exemple.

```powershell
pnpm lint; pnpm typecheck; pnpm test
cd src-tauri; cargo clippy --all-targets -- -D warnings; cargo test
cargo test --test live -- --ignored --test-threads=1   # vrai matériel, deux sorties silencieuses
```

Les spécifications, écrites avec [Spec Kit](https://github.com/github/spec-kit), sont dans `specs/`.

## Limites connues

- Une application avec effet, **fermée pendant que Cascadio tourne**, garde son volume baissé dans Windows jusqu'à ce que Cascadio la revoie. Avant de supprimer Cascadio, arrête-le avec ces applications ouvertes.
- Quand le processeur est très chargé, un son copié peut avoir de petites coupures.
- Couper le son d'une application le coupe aussi dans le stream. Baisser son volume à 0, non.
- Une seule sortie stream, au nom fixé par VB-CABLE. Le trajet jusqu'à OBS n'a pas encore été testé de bout en bout.
- Pour Windows, un navigateur est une seule application : ses onglets ne se séparent qu'avec l'extension. Firefox ne permet pas cette capture.
- La page tablette passe en HTTP non chiffré : quelqu'un qui écoute ton Wi-Fi peut lire le code. À garder pour ton réseau à la maison.
- Pas de plugins VST ou CLAP, ni de son par le réseau.
- Windows seulement. `model.rs`, `plan.rs` et `dsp.rs` ne dépendent d'aucun système, pour accueillir Linux et macOS un jour.

## Licence

[MIT](LICENSE). Les fonctions sont inspirées de [Splitwave](https://github.com/Horuse/Splitwave) ; l'interface et le code sont écrits de zéro.
