# Sécurité

Revue de toute l'application le 30/12/2026 (version 0.2.0), faite par Claude, sans auditeur extérieur.

## Ce que Cascadio peut faire
Lire le son des applications reliées et des micros placés sur le schéma, changer les volumes et les sorties, écrire dans `Musique\Cascadio` et dans son dossier de réglages. Il ne demande pas les droits administrateur. Il n'envoie rien : ses seules connexions vont vers GitHub (mises à jour), vb-audio.com et myinstants.com (sur clic), youtube.com (vidéo envoyée par un téléphone).

## Corrigé pendant la revue
| Gravité | Problème | Correction |
| --- | --- | --- |
| Moyenne | Une vieille version, signée, pouvait être présentée comme une nouvelle | Le numéro est dans la signature et vérifié |
| Moyenne | Le lancement avec Windows écrivait un chemin sans guillemets : avec un espace dans le dossier, un autre programme pouvait démarrer | Chemin entre guillemets, écrit par Cascadio ; un composant extérieur en moins |
| Moyenne | L'installateur de VB-CABLE (administrateur) était préparé dans un dossier au nom prévisible, où une bibliothèque piégée pouvait attendre | Dossier neuf à chaque fois, refus s'il existe |
| Faible | Le nom d'une application était lu dans son fichier avec une longueur non contrôlée | Lecture limitée au bloc reçu |
| Faible | La clé de signature aurait côtoyé les dépendances pendant la compilation | Signature dans une étape à part ; actions GitHub fixées par empreinte |

## Vérifié, rien à corriger
- La page n'a droit qu'aux commandes de Cascadio et aux boutons de sa fenêtre : ni fichiers, ni programmes, ni adresses extérieures (CSP).
- Chaque schéma reçu ou relu est contrôlé (taille, limites des réglages, boucles). Un fichier de réglages abîmé est mis de côté.
- Aucun chemin de fichier ne vient de la page.
- Soundboard (ajoutée le 31/12/2026, hors de la revue du 30/12) : seuls les fichiers de `myinstants.com/media/sounds/` sont téléchargés, 10 Mo et 2 minutes au plus, décodés en Rust avant d'être gardés, sous un nom calculé par Cascadio.
- Page tablette (ajoutée le 31/12/2026, hors de la revue du 30/12) : éteinte tant qu'on ne l'active pas. Code à 5 chiffres, 5 essais par adresse puis attente croissante, blocage après 50 erreurs en une heure. Session de 30 jours, gardée hachée. Les autres sites sont refusés (`Host` et `Origin` vérifiés). Un appareil connecté ne peut appuyer que sur les boutons placés sur l'écran.
- Bloc YouTube (ajouté le 31/12/2026, hors de la revue du 30/12) : rien n'est ouvert tant qu'il n'est pas sur la table. Un appareil du réseau ne peut faire ouvrir que la page télé de `www.youtube.com`, jamais une autre adresse. Les sites web sont refusés (`Host` et `Origin` vérifiés). La fenêtre a son propre dossier de données et aucun droit sur Cascadio.
- Voix et sauvegardes importées (ajoutées le 01/01/2027, hors de la revue du 30/12) : le fichier est choisi dans la fenêtre de Windows, jamais par la page. Taille, réglages, sons et images sont contrôlés avant d'être écrits. Une sauvegarde ne peut pas allumer la page tablette.
- Raccourcis clavier (ajoutés le 01/01/2027, hors de la revue du 30/12) : Windows ne transmet à Cascadio que les combinaisons choisies, pas le reste de la frappe.
- Onglets du navigateur (ajoutés le 02/01/2027, hors de la revue du 30/12) : éteints au départ. Le port 4700 n'écoute que ce PC, et n'accepte que l'extension de Cascadio (`Origin` vérifié) : un site ne peut pas s'y connecter. L'extension n'a pas accès aux pages ; elle ne lit que le son de l'onglet où tu cliques, et ne l'envoie qu'à ce PC.
- Volumes sur la tablette (ajoutés le 02/01/2027) : un appareil connecté ne règle que les sorties et les micros placés sur l'écran.
- VB-CABLE : HTTPS et empreinte SHA-256 fixée dans le programme.
- Dépendances : aucune faille connue le 30/12/2026 (`pnpm audit`, base OSV pour Rust). Trois composants signalés « non maintenus » servent à Linux, pas à l'exe Windows.

## Risques acceptés
- Tant que le bloc YouTube est sur la table, tout appareil du même réseau peut lancer une vidéo, sans code : c'est le fonctionnement de « Caster » sur les télés.
- La page tablette est en HTTP : sur un Wi-Fi écouté, le code et la session peuvent être lus. Ils ne donnent accès qu'aux boutons placés.
- Un programme malveillant déjà lancé sur ta session peut modifier les réglages, l'exe, ou échanger l'installateur de VB-CABLE juste avant la question de Windows. Il a déjà les mêmes droits que toi.
- Une sauvegarde reçue de quelqu'un peut contenir le bloc YouTube, qui se montre alors sur le réseau si Cascadio est en marche.
- Un programme lancé sur ce PC peut se faire passer pour l'extension et envoyer du son, comme n'importe quelle application.
- Un micro placé sur l'écran de la tablette peut être rouvert depuis la tablette.
- L'exe n'a pas de certificat Microsoft : SmartScreen avertit au premier lancement.
- Qui vole la clé de signature **et** le compte GitHub peut publier une fausse version. Active la double authentification sur GitHub.
