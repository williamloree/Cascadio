# Spécification : orchestrer les sorties audio

**Dossier** : `001-routage-audio` | **Créée** : 2026-12-30 | **Statut** : en développement

**Demande** : refaire Splitwave de zéro, avec une sortie utilisable dans OBS, une interface plus agréable, une présence dans le tray et sans son en double.

## Scénarios

### 1. Choisir où joue chaque application (P1)
William relie Chrome à l'enceinte et son jeu au casque sur un schéma.

**Test indépendant** : relier une application qui joue à une autre sortie.

1. **Étant donné** Chrome sur le casque, **quand** on le relie à l'enceinte, **alors** le son passe sur l'enceinte en moins de 2 s et s'arrête sur le casque.
2. **Étant donné** ce lien, **quand** on le supprime, **alors** Chrome revient à sa sortie précédente.
3. **Étant donné** une application fermée puis rouverte, **alors** son lien s'applique de nouveau.

### 2. Une application sur plusieurs sorties (P1)
**Test indépendant** : relier une application à deux sorties.

1. **Quand** Chrome est relié au casque et à l'enceinte, **alors** on l'entend sur les deux, une seule fois sur chacune.

### 3. Une sortie pour OBS (P1)
**Test indépendant** : relier des applications à « Stream » et regarder le niveau dans OBS.

1. **Étant donné** un PC sans câble virtuel, **quand** on clique sur « Créer la sortie stream », **alors** l'origine de VB-CABLE est expliquée avant l'installation.
2. **Étant donné** la sortie créée, **quand** on relie un jeu au casque et au stream, et un micro au stream, **alors** OBS reçoit le mélange sur « CABLE Output ».

### 4. Rester dans le tray (P2)
1. **Quand** on ferme la fenêtre, **alors** les liens restent actifs et l'icône reste près de l'horloge.
2. **Quand** on clique sur l'icône, **alors** une petite fenêtre liste les applications, leurs sorties et leur volume.
3. **Quand** on choisit « Quitter », **alors** chaque application retrouve sa sortie précédente.

## Cas limites
- Casque débranché : Windows reprend la main ; le lien revient au rebranchement.
- Application qui ne sait pas changer de sortie en cours de lecture : l'interface propose de la relancer.
- Même programme avec plusieurs processus : tous suivent, sans double copie.
- Fichier de réglages illisible : mis de côté, l'application démarre vide.

## Exigences
- **FR-001** : lister applications sonores, micros et sorties, avec leur niveau en direct.
- **FR-002** : relier une application ou un micro à une ou plusieurs sorties.
- **FR-003** : déplacer l'application au lieu de la copier pour sa première sortie.
- **FR-004** : régler volume et muet des applications et des sorties, et le gain des micros.
- **FR-005** : enregistrer le schéma et le réappliquer au lancement.
- **FR-006** : installer VB-CABLE sur demande.
- **FR-007** : mettre en pause tous les liens d'un clic.
- **FR-008** : lancement avec Windows, au choix, désactivé par défaut.

## Critères de réussite
- **SC-001** : aucun son sur l'ancienne sortie après un déplacement.
- **SC-002** : le retard de la copie reste borné pendant des heures.
- **SC-003** : changer la sortie d'une application depuis le tray en deux clics.

## Hypothèses et limites
- Le volume d'une application agit aussi sur sa copie, donc sur le stream.
- Une seule sortie stream, au nom fixé par VB-CABLE.
- Les onglets d'un navigateur ne sont pas séparables par Windows.

## Suite (autres spécifications, pour rejoindre Splitwave)
002 effets et enregistrement · 003 plugins CLAP et VST3 · 004 Linux (PipeWire) · 005 macOS · 006 onglets, par extension de navigateur · 007 mise à jour automatique
