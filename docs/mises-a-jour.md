# Mises à jour

## Pour l'utilisateur
Rien à faire. Une minute après le lancement, puis toutes les 6 heures, Cascadio regarde la dernière release de `williamloree/Cascadio`. Une version plus récente est téléchargée, vérifiée, et prend la place du fichier en service. Cascadio redémarre dessus quand personne ne peut le remarquer : aucune fenêtre ouverte et aucun son qui passe par lui. Sinon, elle servira au prochain lancement. Pour ne pas attendre : menu ☰, **Chercher une mise à jour**.

## Ce qui est vérifié
1. L'empreinte SHA-256, contre un téléchargement abîmé.
2. La signature ed25519 (format minisign), avec la clé publique inscrite dans le programme.
3. Le numéro de version écrit **dans** la signature : une vieille version ne peut pas être présentée comme une nouvelle.

Au moindre écart, rien n'est installé.

## Publier une version
Augmenter `version` dans `src-tauri/Cargo.toml` et `package.json`, puis pousser sur `main`. GitHub vérifie, compile, signe et publie.

L'installeur `cascadio-setup.exe` ne sert qu'à la première installation : ensuite, seul `cascadio.exe` est remplacé. La liste des applications de Windows garde donc le numéro de la version installée au départ.

## La clé (une seule fois)
La clé privée est dans `%USERPROFILE%\.cascadio-signing\cascadio.key`, hors du dépôt (`scripts/gen-signing-key.ps1` l'a créée). À faire avant la première publication :

```powershell
Get-Content -Raw "$env:USERPROFILE\.cascadio-signing\cascadio.key" | gh secret set CASCADIO_SIGNING_KEY --repo williamloree/Cascadio
```

En garder une copie dans un gestionnaire de mots de passe. Perdue, plus aucune application installée ne pourra se mettre à jour toute seule. Volée, il faut publier une version avec une nouvelle clé, signée avec l'ancienne.
