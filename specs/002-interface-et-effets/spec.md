# 002 : interface de Splitwave, effets et mises à jour

**Demande (30/12/2026)** : même interface que Splitwave, plus pratique et plus belle ; un nom moins fade ; une barre du haut avec les chiffres utiles ; gauche et droite séparées ; ce qui manquait à la 0.1 ; des mises à jour invisibles ; une revue de sécurité.

**Changement (30/12/2026)** : l'interface ne doit plus ressembler à Splitwave. Elle devient une table de studio : le son descend des sources (étagère du haut) aux sorties (étagère du bas), effets à gauche, modules clairs, boutons rotatifs, curseurs qui montrent le niveau, câbles pleins sans animation. Mêmes fonctions.

## Scénarios
1. **Schéma (P1)** : glisser une source, une sortie ou un effet depuis son étagère ; tirer un câble par canal. Le premier câble droit amène l'autre. Un effet lâché sur un câble se place dessus.
2. **Barre du haut (P1)** : durée, retard ajouté, coupures, fréquence, processeur, annuler et rétablir, arrêt, choix du schéma.
3. **Volume du stream (P1)** : baisser une application chez soi ne change pas ce qu'entendent les spectateurs.
4. **Vieilles applications (P1)** : celle que Windows ne déplace pas est copiée au bout de 3 secondes, sans la relancer.
5. **Effets et enregistrement (P2)**.
6. **Mise à jour silencieuse (P1)** : aucune question, aucune coupure de son.

## Exigences
- E1 : une application transformée ne s'entend jamais en double (original baissé de 80 dB).
- E2 : jamais de son plus fort que prévu : un son qui n'a pas encore été baissé n'est pas amplifié.
- E3 : ce qui doit être rendu à Windows est écrit sur le disque avant d'être changé.
- E4 : sans l'interface non documentée de Windows, tout marche encore, par copie.
- E5 : aucune version non signée, ou signée pour un autre numéro, n'est installée.

## Hors périmètre
Plugins, réseau et WebRTC, onglets de navigateur, analyseurs (LUFS, spectre), thème clair, Linux et macOS.
