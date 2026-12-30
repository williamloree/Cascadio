# Plan : orchestrer les sorties audio

**Spécification** : [spec.md](./spec.md) | **Recherche** : [research.md](./research.md)

## Résumé
Un fil « moteur » compare toutes les secondes le schéma voulu à l'état de Windows, puis déplace les applications et lance les copies nécessaires.

## Contexte technique
Rust 1.99 et crate `windows`, Tauri 2, React 19, React Flow, Tailwind. Réglages dans un fichier JSON. Cible : Windows 10 2004 et suivants.

## Contrôle de la constitution
Conforme aux cinq principes. Aucune dérogation.

## Structure

| Fichier | Rôle |
| --- | --- |
| `src-tauri/src/model.rs` | Schéma et réglages, lecture et écriture |
| `src-tauri/src/plan.rs` | Décide : qui est déplacé, qui est copié (pur, testé) |
| `src-tauri/src/win.rs` | Périphériques, sessions, déplacement, icônes |
| `src-tauri/src/bridge.rs` | Copie d'une source vers une sortie |
| `src-tauri/src/engine.rs` | Applique le plan, publie l'état |
| `src-tauri/src/cable.rs` | Installation de VB-CABLE |
| `src-tauri/src/lib.rs` | Fenêtres, tray, commandes |
| `src/` | Interface : `Main.tsx` (schéma), `Mini.tsx` (tray) |

## Règle de décision
La première sortie physique reliée reçoit l'application elle-même ; les autres reçoivent une copie. Si seul le stream est relié, l'application y est déplacée. Windows mélange seul ce qui arrive sur une même sortie.
