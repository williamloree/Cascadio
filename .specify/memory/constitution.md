# Constitution d'Aiguillage

## Principes

### I. Jamais de son en double
Une application reliée à une sortie ne s'entend que sur les sorties reliées. Le déplacement natif de Windows passe toujours avant la copie du son.

### II. Rendre le PC comme on l'a trouvé
Quitter, mettre en pause ou supprimer un lien rend à chaque application sa sortie précédente. Après un arrêt brutal, le ménage se fait au lancement suivant.

### III. Vérifié sur du vrai matériel
La logique pure a des tests unitaires. Tout ce qui touche Windows a un test réel (`tests/live.rs`) qui n'agit que sur un programme lancé par le test.

### IV. Le plus simple qui marche
Pas d'option ni d'abstraction non demandée. Code écrit de zéro : Splitwave (MIT) sert de référence fonctionnelle, son code n'est pas recopié.

### V. Rien d'installé sans accord
Le pilote VB-CABLE n'est téléchargé que sur un clic, son empreinte SHA-256 est vérifiée, et son origine (donationware VB-Audio) est affichée.

## Contraintes
Rust et Tauri 2, licence MIT. Windows d'abord ; `model.rs` et `plan.rs` ne dépendent d'aucun système, pour accueillir Linux et macOS. Code en anglais, interface et documents en français.

## Qualité
Avant chaque commit : `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`.

**Version** : 1.0.0 | **Adoptée** : 2026-12-30
