# Plan 002

- `model.rs` : blocs, câbles par canal, réglages et leurs limites (mêmes que `src/effects.ts`, vérifié par un test), schémas nommés.
- `plan.rs` (pur) : ce que Windows joue seul, ce qui est copié, ce qui est baissé.
- `dsp.rs` (pur) : les effets.
- `mixer.rs` : un mélangeur par sortie ou enregistrement, une capture par source.
- `engine.rs` : applique le plan, rend tout à l'arrêt, publie les niveaux et les chiffres.
- `updater.rs` : mise à jour signée.

## Mesures qui ont décidé (30/12/2026, Windows 11)
- Le volume par canal d'une session s'applique avant la capture, sans perte jusqu'à 0,00001 (bruit inchangé à -51,9 dB) : on peut baisser l'original et rendre son niveau à la copie. Windows le garde après la fermeture de l'application, d'où E3.
- Une capture en stéréo perd 13 dB quand l'application joue sur un appareil 7.1. En 7.1, le niveau est exact : on capture en 7.1 et on mélange nous-mêmes.
- Le niveau d'une session ignore ses volumes : seul celui de l'appareil dit ce qu'on entend.
