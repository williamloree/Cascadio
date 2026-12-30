# Cascadio

Choisis sur quelle sortie audio joue chaque application : le navigateur sur l'enceinte, le jeu sur le casque, et ce que tu veux dans OBS. Une appli Windows, un seul fichier, libre et gratuite.

Version 0.2.0, Windows 10 (2004) ou 11.

## Ce que ça fait

- **Relier** une application à une ou plusieurs sorties, sur une table : ce qui joue en haut, les sorties en bas, les effets à gauche. Un câble rouge pour la gauche, un bleu pour la droite.
- **Sans retard** quand c'est direct : Windows déplace lui-même l'application, il n'y a ni copie ni doublon.
- **Une sortie stream** pour OBS, avec le pilote VB-CABLE de VB-Audio (donationware, www.vb-cable.com). Chaque application y a son propre volume. Dans OBS : source « Capture audio (entrée) », « CABLE Output ».
- **Dix effets** à glisser sur un câble : volume, gauche / droite, égaliseur, anti-bruit, porte de bruit, compresseur, limiteur, saturation, écho, réverbération.
- **Enregistrer** en WAV, dans `Musique\Cascadio`.
- **Plusieurs schémas**, annuler et rétablir, et une petite fenêtre près de l'horloge.
- **La barre du haut** montre le retard ajouté, les coupures, la part du processeur.
- **Tout rendre** : à l'arrêt, chaque application ouverte retrouve sa sortie et son volume d'avant.
- **Mises à jour silencieuses et signées** : voir [docs/mises-a-jour.md](docs/mises-a-jour.md).

## Comment ça marche

| Situation | Ce que fait Cascadio | Retard ajouté |
| --- | --- | --- |
| Une application, une sortie | Windows la déplace | aucun |
| La même sur une deuxième sortie ou le stream | elle est copiée | environ 50 ms sur la copie |
| Avec un effet, ou un seul canal | l'original est baissé de 80 dB, la version transformée est jouée | environ 50 ms |
| Windows ne la déplace pas (vieille application) | elle est copiée, sans la relancer | environ 50 ms |

Le déplacement passe par une interface de Windows que Microsoft ne documente pas (celle du mélangeur de volume, qu'utilise aussi EarTrumpet). Si une version de Windows la retire, Cascadio passe tout par la copie, qui n'emploie que des fonctions documentées.

## Lancer

```powershell
pnpm install
pnpm tauri dev                 # développement
pnpm tauri build --no-bundle   # src-tauri\target\release\cascadio.exe
```

`pnpm dev` puis http://localhost:1430 montre l'interface avec des données d'exemple.

## Vérifier

```powershell
pnpm lint; pnpm typecheck; pnpm test
cd src-tauri; cargo clippy --all-targets -- -D warnings; cargo test
cargo test --test live -- --ignored --test-threads=1   # vrai matériel, deux sorties silencieuses
```

## Limites connues

- Une application avec effet, **fermée pendant que Cascadio tourne**, garde son volume baissé dans Windows. Cascadio le lui rend dès qu'il la revoit. Avant de désinstaller Cascadio, clique sur « Arrêter » avec ces applications ouvertes.
- Couper le son d'une application le coupe aussi dans le stream (baisser son volume à 0, non).
- Une seule sortie stream, au nom fixé par VB-CABLE.
- Un navigateur est une seule application pour Windows : ses onglets ne se séparent pas.
- Pas de plugins VST ou CLAP, pas de son par le réseau.
- Linux et macOS ne sont pas faits. `model.rs`, `plan.rs` et `dsp.rs` ne dépendent d'aucun système.

Les réglages sont dans `%APPDATA%\fr.williamloree.cascadio\config.json`. Spécifications, plans et tâches : `specs/`. Sécurité : [docs/securite.md](docs/securite.md).

Les fonctions sont inspirées de [Splitwave](https://github.com/Horuse/Splitwave) (MIT) ; l'interface et le code sont écrits de zéro. Licence MIT.
