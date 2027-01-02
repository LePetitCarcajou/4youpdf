# La charte de 4YouPDF et ce qui la garantit

4YouPDF promet cinq choses. Une promesse ne vaut que si quelque chose la
fait tenir sans compter sur la bonne volonté de chacun : une licence, une
règle du code, ou une vérification que le robot de la CI (le programme qui
relit chaque modification avant qu'elle n'entre dans `main`) refait à
chaque fois. Cette page dit, pour chaque promesse, ce qui la garantit déjà
et ce qui manque encore, avec l'endroit de la feuille de route où le manque
est prévu.

À relire à chaque palier, avec la grille de sortie (`docs/paliers.md`) :
une ligne « en place » qui ne l'est plus est une documentation fausse.

État au 2 janvier 2027, version 0.6.3 du workspace (clôture du palier
v0.6.3).

## 1. Libre et gratuit, pour toujours

**En place**
- Licence AGPL-3.0-or-later pour tout le dépôt (`LICENSE`, ADR 0001) :
  quiconque redistribue une version modifiée, même comme service en ligne,
  doit en publier le code.
- Contributions sous DCO, sans CLA (`CONTRIBUTING.md`) : chaque
  contributeur garde ses droits, si bien que personne ne peut seul changer
  la licence plus tard. Le job `DCO sign-off` de la CI vérifie la
  signature de chaque commit d'une pull request.
- Licences des dépendances : `cargo deny check` (section `licenses` de
  `deny.toml`) refuse toute bibliothèque dont la licence n'est pas dans la
  liste compatible avec l'AGPL.

**Manque**
- Rien sur la licence elle-même.

## 2. Aucun fichier ne quitte la machine

**En place**
- Décision écrite : le cœur (noyau, hôte des modules, ligne de commande,
  application) n'ouvre jamais de connexion, sans réglage pour le permettre
  (ADR 0006). Ni télémétrie, ni mise à jour automatique : les mises à jour
  passeront par un gestionnaire de paquets (bloc E). Décidé par Martin le
  2 janvier 2027, pas encore écrit : un bouton de mise à jour, seule
  connexion de l'application, sur un clic (ADR 0010, session v0.7.0-D).
- Le noyau (`fyp-core`) compile pour `wasm32-wasip1`, une cible qui n'a
  pas de réseau.
- Un script de la page ne peut charger aucune ressource ni ouvrir aucune
  connexion hors de l'application par le navigateur intégré : la politique
  de sécurité du contenu (ADR 0007) en refuse une partie, et depuis le 27 décembre 2026 (session v0.6.1-F) le
  navigateur ne lui trouve plus aucun hôte et WebRTC n'émet plus
  (`BROWSER_ARGUMENTS`). `tools/ui_smoke/navigation.py` essaie dix chemins
  depuis un script de la page, dans la fenêtre réelle, sous Windows.
- Depuis le 10 décembre 2026, deux vérifications de la CI :
  `cargo deny check` refuse tout client HTTP, TLS ou WebSocket et les
  sockets de Tokio dans les dépendances des plateformes de bureau
  (`deny.toml`, `bans`), et `cargo clippy` refuse tout usage des sockets
  de la bibliothèque standard (`clippy.toml`).
- Depuis le 24 décembre 2026 (session v0.6.0-B), la fenêtre ne navigue
  jamais hors de l'interface et n'ouvre aucune autre fenêtre : le côté
  Rust refuse toute autre adresse (`on_navigation`, `on_new_window`), et
  `tools/ui_smoke/navigation.py` le vérifie dans la fenêtre réelle.
- Depuis la même session, le lien web d'un PDF est montré, son site mis à
  part, dans un bandeau ; seul le bouton « Ouvrir dans le navigateur » le
  confie au navigateur du système, par un seul appel au système, après une
  nouvelle vérification côté Rust (`http`, `https` et `mailto` seulement).
- Depuis le 27 décembre 2026 (session v0.6.1-C), un lien `mailto:` qui
  demande de joindre un fichier (`attach=`, `attachment=`, déguisements
  connus compris) est refusé, avec tout paramètre de sa requête étranger à
  un message ordinaire ; une adresse web sans site aussi, et la fenêtre
  refuse tout téléchargement (`on_download`). Ce que ce contrôle ne voit
  pas : `docs/backlog-technique.md`, « Limites du contrôle d'un
  `mailto:` ».
- Depuis le même jour (session v0.6.1-F), la page n'a plus
  `showSaveFilePicker`, `showOpenFilePicker` ni `showDirectoryPicker`, par
  lesquels un script pouvait lire ou écrire sans passer par le côté Rust ;
  `navigation.py` le vérifie dans la fenêtre réelle.
- Depuis le même jour (session v0.6.1-G), un plantage de WebView2 n'envoie
  plus de rapport à Microsoft, sous Windows. Avant, chaque plantage provoqué
  en déclenchait un, même réseau du navigateur coupé, et la copie de mémoire
  écrite à cette occasion contenait parfois le nom du fichier ouvert ou un
  bout de son texte. `tools/ui_smoke/crash_reports.py` fait planter la
  fenêtre réelle et vérifie, dans le registre de WebView2, qu'aucun envoi
  n'est tenté (WebView2 159).
- Depuis le même jour (session v0.6.1-H), WebView2 ne charge plus sa
  connexion au compte Microsoft, sous Windows. Avant, dès le deuxième
  lancement, elle ouvrait une connexion chiffrée vers Microsoft, sans action
  de l'utilisateur et sans qu'on sache ce qu'elle envoyait.
  `tools/ui_smoke/own_traffic.py` lance six fois la fenêtre réelle et ne voit
  aucune connexion hors de la machine (WebView2 159).

**Manque**
- WebView2, le composant de Windows qui affiche la fenêtre, est à
  Microsoft. D'après Microsoft
  (<https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy>,
  lu le 27 décembre 2026), il collecte toujours un minimum de données
  techniques, qu'aucune application ne peut couper. Ce qu'un service de
  Windows enverrait pour lui n'a pas été mesuré, ni ce qui se passe au-delà
  d'environ une minute et demie.
- Les fonctions coupées pour qu'il ne se connecte pas au compte Microsoft ne
  sont pas documentées, et peuvent changer avec une version de WebView2
  (`docs/backlog-technique.md`, « WebView2 se connecte à Microsoft dès le
  deuxième lancement »).
- Un plantage que Windows traite lui-même, ou celui de 4YouPDF et non de
  WebView2, suit les réglages de Windows, qui peut en envoyer un rapport :
  non essayé.
- L'argument qui coupe les rapports de plantage n'est pas documenté par
  Microsoft, qui peut le changer avec une version de WebView2
  (`docs/backlog-technique.md`, « La coupure des rapports de plantage tient
  à un argument non documenté »). Un plantage laisse toujours une copie
  partielle de la mémoire dans le profil, sur la machine.
- Un script glissé dans la page (un PDF ne peut pas en faire exécuter)
  pourrait lire ou écrire sur un partage réseau
  (`\\hôte\…`) par les commandes de l'application, qui acceptent tout chemin
  (`docs/backlog-technique.md`, « Les commandes acceptent un chemin que
  l'utilisateur n'a pas choisi »).
- Un tel script pourrait aussi ouvrir l'aperçu d'impression, qui propose d'enregistrer
  en PDF, et la boîte de lecture d'un champ `<input type="file">` ; rien
  n'est lu ni écrit sans que l'utilisateur choisisse
  (`docs/backlog-technique.md`, « Boîtes du navigateur que la page peut
  encore ouvrir »).

**Hors du logiciel livré** : les scripts de développement
`tools/fetch_*.py` téléchargent le corpus de test, PDFium, les outils de
l'interface et la voix des bilans. Ils servent à construire et à tester,
pas à l'utilisateur, et aucun n'est appelé par le logiciel.

## 3. Aucun tiers ne le contrôle

**En place**
- Gouvernance par les mainteneurs, décisions consignées en ADR
  (`MAINTAINERS.md`, `docs/adr/`). Aucune entité commerciale n'a de droit
  sur le projet (DCO, point 1).
- Aucun compte, aucun serveur du projet n'est nécessaire pour utiliser le
  logiciel (point 2).
- Les binaires publiés sont construits par `release.yml` à partir du tag,
  avec leurs empreintes (`SHA256SUMS.txt`) et une attestation de
  provenance : chacun peut vérifier qu'un fichier vient bien de ce code.

**Manque**
- Le miroir Codeberg que prévoit l'ADR 0001 n'a aucune trace dans le
  dépôt : le projet dépend aujourd'hui du seul GitHub pour son hébergement.
  Brief décidé le 10 décembre 2026 : `docs/sessions/miroir-codeberg.md`.
- Installeur Windows signé (piste : SignPath Foundation, gratuit pour le
  libre) et paquets Linux : bloc E.

## 4. Le public peut écrire des modules

Un module est une extension écrite par n'importe qui et compilée en
WebAssembly, un format qui s'exécute dans un « bac à sable » : une boîte
fermée qui ne voit que ce que l'hôte lui donne.

**En place**
- Un contrat public et stable pour les auteurs, `fyp-plugin-api`, versionné
  à part du logiciel (ADR 0002, ADR 0003) : un auteur n'a pas à suivre
  chaque version de 4YouPDF.
- L'hôte (`fyp-host`) exécute chaque module dans le bac à sable Wasmtime,
  avec des limites de temps, de mémoire et de taille de sortie. Il refuse
  les propositions WebAssembly dont aucun module n'a besoin (depuis
  `fyp-host` 0.3.0), et, avant de le compiler, un module trop gros ou trop
  complexe (depuis 0.4.0, ADR 0003, « Limites connues »). Un module tiers
  n'est jamais du code natif.
- Depuis `fyp-host` 0.5.0, un module n'est lancé que s'il porte la
  signature du projet, vérifiée sans réseau : changer un octet de son code
  ou de ses permissions l'annule. Un auteur essaie son propre module, non
  signé, en mode développeur (`fyp run --allow-unsigned`), qui le rappelle
  à chaque exécution.
- Permissions déclarées dans le `manifest.toml` du module
  (`docs/plugin-manifest.md`) ; une permission que l'hôte ne sait pas
  encore accorder fait refuser le module plutôt que de le lancer à moitié.
- Tout document qu'un module renvoie est relu et revérifié par le noyau.
- Un exemple complet dans le dépôt, `plugins/merge`, lancé par `fyp run` ;
  construit depuis le dépôt, il n'est pas signé et demande
  `--allow-unsigned`.
- Sens des dépendances imposé (`docs/diagrams.md`, diagramme 1) : un
  module ne parle à l'hôte que par le contrat.

**Manque** (bloc C de la feuille de route)
- Remplacer une clé volée ou perdue, et refuser un ancien module signé
  mais défectueux (ADR 0003, « Limites connues »).
- Compiler un module dans un processus à part, qu'on peut arrêter : la seule
  borne complète, à décider pour la 1.0.
- Installer un module depuis un fichier, avec un écran qui montre ses
  permissions ; lancer les modules depuis la fenêtre.
- `fyp-plugin-api` 1.0, documentation pour les auteurs, gabarit de module.

## 5. Respect de la norme PDF

**En place**
- Un noyau écrit pour le projet, `fyp-core` : lecture tolérante (il ouvre
  et répare les fichiers abîmés), écriture stricte et conforme.
- Le code cite la norme sous la forme `ISO 32000-2, 7.3.8`.
- Corpus public de 4 529 fichiers réels, relus et réécrits
  (`docs/architecture.md`, « État du corpus ») ; fuzzing (le robot envoie
  des millions de fichiers volontairement cassés) dans la CI ; chaque cas
  malformé géré a sa fixture dans `tests/fixtures/`.

**Manque**
- Découper un petit PDF fabriqué exprès en milliers de parties peut encore
  occuper le logiciel longtemps (`docs/backlog-technique.md`, « Chaque
  partie d'un découpage a sa propre borne de temps »). L'ouvrir ou lire ses
  liens ne le fige plus depuis la v0.6.3.
- `fyp-conformance` ne définit encore que des types : rapports PDF/A et
  PDF/UA après la 1.0 (décidé par Martin le 27 décembre 2026).
- Enregistrer un PDF signé électroniquement rend sa signature invalide. La
  fenêtre et la ligne de commande le disent depuis le 27 décembre 2026
  (session v0.6.1-G, seconde partie ; palier v0.6.2). 4YouPDF ne vérifie
  aucune signature et ne sait pas enregistrer sans invalider : bloc D.
- Une fusion perd les pièces jointes, les calques et la structure
  d'accessibilité des fichiers ajoutés, sans le dire
  (`docs/backlog-ui.md`) : palier v0.7.1 pour les pièces jointes, v0.7.2
  pour avertir du reste.
- Écriture en PDF 2.0, chiffrement à l'écriture : blocs B et suivants.
- Réécriture sans perte de tout le corpus rendue bloquante en CI : critère
  de la 1.0.

## Où vit chaque partie

Le schéma des couches et de leurs dépendances est dans `docs/diagrams.md`
(diagramme 1), le détail dans `docs/architecture.md`, l'ordre des travaux
dans `docs/feuille-de-route.md`.
