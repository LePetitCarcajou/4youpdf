# ADR 0010 — Mise à jour au clic : la seule connexion de l'application

**Statut** : accepté — 2027-01-02 (Martin) ; fait une exception à l'ADR 0006
(décision 1 et « Aucune mise à jour qui téléphone à la maison »). Aucun code
n'accompagne cet ADR : le brief est `docs/sessions/v0.7.0-D.md`.

## Contexte
Martin veut, avec le nouveau visuel, un bouton qui met 4YouPDF à jour
lui-même, en gardant les fichiers qui n'ont pas changé. L'ADR 0006
l'interdisait. Question posée, réponse du 2 janvier 2027 : « Oui il faut
juste que ça se connecte au clic sur le bouton ».

Mesuré le même jour sur les fichiers publiés des 0.6.1 et 0.6.2 :

| Ce qu'on télécharge de la 0.6.1 à la 0.6.2 | Taille |
|---|---|
| L'installeur complet | 7,4 Mo |
| Le seul fichier changé (`4YouPDF.exe`), tel qu'il est compressé dans l'archive portable | 3,6 Mo |
| Une différence binaire de ce fichier (bsdiff) | 0,7 Mo |

Des 19 entrées de l'archive, seul `4YouPDF.exe` a changé ; `pdfium.dll`, la
moitié du poids, est identique. GitHub sert un morceau d'un fichier publié
(réponse 206, deux redirections) : `4YouPDF.exe` de la 0.6.2, pris seul dans
l'archive, s'est décompressé à l'identique.

## Décision
1. **Une connexion, sur un clic.** Seul le bouton de mise à jour en ouvre
   une. Ni au lancement, ni en arrière-plan, ni rappel, ni réglage qui le
   ferait. Sans Internet, tout le reste marche à l'identique.
2. **Rien n'est envoyé** sur l'utilisateur, ses documents ou sa version :
   l'application demande un fichier public à une adresse fixe du dépôt
   GitHub et compare elle-même. GitHub voit, comme pour toute visite,
   l'adresse Internet de l'ordinateur.
3. **Aucun code réseau dans 4YouPDF.** Le téléchargement est confié à
   `curl.exe`, livré avec Windows, appelé par son chemin complet dans le
   dossier système, sans passer par un interpréteur de commandes. Les
   interdictions de `deny.toml` et de `clippy.toml` restent entières, et la
   page garde son réseau coupé (ADR 0007).
4. **Seuls les fichiers changés sont pris.** Chaque version publie une
   liste : numéro de version, puis pour chaque fichier son chemin, sa
   taille, son empreinte SHA-256 et sa place dans l'archive portable ; elle
   porte aussi le résumé des nouveautés, signé avec le reste.
   L'application garde les fichiers dont l'empreinte est déjà bonne et ne
   demande que les morceaux des autres.
5. **La signature fait foi, pas GitHub.** La liste est signée par la clé du
   projet, sur le PC de Martin, avec un en-tête propre aux mises à jour :
   une signature de module ne peut pas servir ici, ni l'inverse. Rien n'est
   remplacé avant que la signature et toutes les empreintes soient
   vérifiées. Une version égale ou plus ancienne est refusée.
6. **Tout ou rien.** Les fichiers sont préparés à part, puis échangés ; au
   moindre échec, l'ancienne version est remise en place et se lance.
7. **Ce qui n'est pas dans la liste n'est pas touché** : documents,
   réglages, modules, dossier `data\` de la version portable.

## Alternatives écartées
- **Ouvrir la page de téléchargement dans le navigateur** (plan du matin
  même) : ne met pas le logiciel à jour. Reste le recours en cas d'échec.
- **`tauri-plugin-updater`** : sa documentation ne décrit que des paquets
  complets, et il ferait entrer un client HTTP dans le produit.
- **winget lancé au clic** : demande d'être inscrit au catalogue de
  Microsoft, donc de dépendre d'un tiers pour chaque version, et ne sert pas
  la version portable. Il reste prévu en plus (feuille de route, bloc E).
- **Différences binaires** : 3 Mo de moins, mais un fichier par ancienne
  version et une bibliothèque de plus. À rouvrir si le poids grandit.

## Conséquences
- Une version n'est proposée par le bouton qu'une fois sa liste signée :
  une commande de plus pour Martin à chaque publication. Sans elle, le
  bouton dit qu'il n'y a rien de nouveau de prêt.
- La première version qui a le bouton s'installe encore à la main ; il sert
  à partir de la suivante.
- Qui vole la clé du projet pourrait publier une fausse mise à jour : le
  remplacement d'une clé volée, déjà exigé avant la 1.0, devient plus
  important. Qui contrôle la page GitHub sans la clé peut seulement cacher
  une nouvelle version.
- Un fichier pris par `curl.exe` n'est pas examiné par SmartScreen comme un
  téléchargement du navigateur : la signature est la seule protection, d'où
  la décision 5.
- Windows seulement. Linux et macOS auront leur propre voie.
- La charte et le README changent avec le code, pas avant : tant que la
  session D n'est pas fusionnée, 4YouPDF ne se connecte jamais.
