# Tâches : orchestrer les sorties audio

## Socle
- [x] T001 Projet Tauri 2, React et outils de vérification
- [x] T002 Schéma et réglages, `src-tauri/src/model.rs`
- [x] T003 Périphériques et sessions, `src-tauri/src/win.rs`

## Scénarios 1 et 2 : choisir où joue chaque application (P1)
- [x] T004 Test réel : déplacement sans doublon et copie, `src-tauri/tests/live.rs`
- [x] T005 Déplacement natif, `src-tauri/src/win.rs`
- [x] T006 Copie avec retard borné, `src-tauri/src/bridge.rs`
- [x] T007 Règle de décision et ses tests, `src-tauri/src/plan.rs`
- [x] T008 Moteur, et sortie rendue en quittant (test réel), `src-tauri/src/engine.rs`
- [x] T009 Schéma, `src/Main.tsx`, `src/blocks.tsx`

## Scénario 3 : sortie pour OBS (P1)
- [x] T010 Installation de VB-CABLE, `src-tauri/src/cable.rs`, `src/CableDialog.tsx`
- [ ] T011 Essai réel : installer, puis niveau reçu dans OBS (William)

## Scénario 4 : tray (P2)
- [x] T012 Icône, menu et petite fenêtre, `src-tauri/src/lib.rs`, `src/Mini.tsx`
- [ ] T013 Essai réel de la petite fenêtre et du menu (William)

## Avant publication
- [ ] T014 Essai avec Chrome et un jeu (William)
- [ ] T015 Essai d'un micro vers le stream (William)
- [ ] T016 Revue de sécurité, puis publication GitHub
