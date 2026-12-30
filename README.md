# Aiguillage

Choisis sur quelle sortie audio joue chaque application : le navigateur sur l'enceinte, le jeu sur le casque, et ce que tu veux dans OBS.

Version 0.1.0, Windows 10 (2004) ou 11. Nom provisoire.

## Ce que ça fait

- **Relier** une application à une ou plusieurs sorties, sur un schéma. Le son quitte l'ancienne sortie : pas de doublon.
- **Créer une sortie stream** pour OBS, avec le pilote VB-CABLE de VB-Audio (donationware, www.vb-cable.com). Dans OBS : source « Capture audio (entrée) », « CABLE Output ».
- **Rester dans le tray** : un clic ouvre une petite fenêtre avec les applications, leurs volumes et leurs sorties.
- **Tout rendre** : en pause ou en quittant, chaque application retrouve sa sortie d'avant.

## Lancer

```powershell
pnpm install
pnpm tauri dev                 # développement
pnpm tauri build --no-bundle   # src-tauri\target\release\aiguillage.exe
```

`pnpm dev` puis http://localhost:1430 montre l'interface avec des données d'exemple.

## Vérifier

```powershell
pnpm lint; pnpm typecheck; pnpm test
cd src-tauri; cargo clippy --all-targets -- -D warnings; cargo test
cargo test --test live -- --ignored --test-threads=1   # vrai matériel, deux sorties
```

## Limites connues

- Le volume d'une application change aussi son volume dans le stream.
- Une seule sortie stream, au nom fixé par VB-CABLE.
- Certaines applications anciennes ne changent de sortie qu'après un redémarrage : Aiguillage le signale.
- Un navigateur est une seule application pour Windows : ses onglets ne se séparent pas.
- Linux et macOS ne sont pas encore faits.

Les réglages sont dans `%APPDATA%\fr.williamloree.aiguillage\config.json`. Spécification, plan et tâches : `specs/`.

Fonctions inspirées de [Splitwave](https://github.com/Horuse/Splitwave) ; le code est écrit de zéro. Licence MIT.
