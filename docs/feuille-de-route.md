# 4YouPDF — Feuille de route vers la 1.0

> **À lire en premier** par toute nouvelle discussion avec une IA et par toute
> session Claude Code. Ce document dit où en est le projet, ce qu'on vise, et
> quel est le prochain petit pas. Il est mis à jour à la fin de chaque jalon.
>
> Dernière mise à jour : 2 janvier 2027, palier v0.6.3 clos (version
> 0.6.3), annotation et dessin ajoutés au plan (§ 5) ; prochain jalon : la rampe v0.7.0 « nouveau visuel » (§ 5), dont
> les briefs sont écrits. Ordre des versions revu le 27 décembre 2026 avec
> Martin (§ 5), puis au bilan du soir : une « version à montrer » avant la 1.0 (§ 4), le texte avancé, deux
> chantiers repoussés après la 1.0. Ce que
> garantit chaque promesse du projet, et ce qui lui manque :
> `docs/charte.md`. L'ordre des prochaines sessions sur le PC, avec les
> commandes à coller : `docs/reprise-pc.md`.

---

## 1. Le projet en dix lignes

4YouPDF, le « VLC du PDF » : un logiciel pour lire et modifier des PDF,
gratuit, libre (AGPL-3.0-or-later, contributions sous DCO, pas de CLA),
100 % local (le cœur n'accède jamais au réseau : ni télémétrie, ni mise à
jour automatique), hors du contrôle de tout organisme lucratif, et
extensible par des modules tiers sandboxés (WebAssembly, permissions
explicites).

- Dépôt : `github.com/LePetitCarcajou/4youpdf`, local `E:\CODE\4YouPDF`.
- Crates : `fyp-core` (noyau, zéro réseau, `forbid(unsafe)`), `fyp-crypto`,
  `fyp-conformance`, `fyp-plugin-api` (contrat des modules, **versionné à
  part**, 0.2.0), `fyp-host` (sandbox Wasmtime), `fyp-cli` (`fyp`), `app/`
  (Tauri 2, interface TypeScript sans framework).
- Rendu : **PDFium** en production. Décision mesurée (`docs/mesure-hayro.md`),
  à ne rouvrir qu'avec une nouvelle mesure du banc `tools/render_bench/`.

## 2. Méthode de travail (ne pas déroger)

**Rampes et paliers.** Une rampe ajoute des fonctionnalités et se tague en
version mineure (`v0.N.0`). Un palier n'ajoute rien : il solde la dette, la
sécurité et la documentation fausse, et se tague en correctif (`v0.N.1`).
Détail dans `docs/paliers.md`.

**La spec d'abord, le code ensuite.** Dit par Martin le 27 décembre 2026 :
« on fait des specs et on vibe code, mais suivant la spec ». Le code de
4YouPDF est écrit par une IA (Claude Code) et relu par des IA ; aucun
expert humain ne le relit, et Martin a choisi le même jour de ne pas en
faire une condition de la 1.0. Ce qui tient le code à ce qui a été décidé
n'est donc pas une relecture humaine, mais quatre contrôles qui existent
déjà :
- la spec : un brief par session, avec ses décisions, son périmètre et son
  critère de fin (`docs/sessions/_gabarit.md`) ;
- deux contradicteurs qui ne voient pas la conversation : le testeur, qui
  cherche à mettre le travail en défaut, et le relecteur, qui le compare au
  brief (`CLAUDE.md`, « Sous-agents ») ;
- les vérifications de la CI à chaque pull request (tests, lint, licences,
  fuzz chaque nuit) ;
- le palier après chaque rampe, avec sa grille de sortie et la charte
  relue promesse par promesse (`docs/paliers.md`, `docs/charte.md`).

**Taille d'un jalon.** Un jalon = **une seule capacité** visible ou un seul
chantier de dette, **1 à 3 sessions** Claude Code, un **critère de fin
vérifiable**. Un jalon estimé à plus de 3 sessions est découpé avant de
commencer.

**Une session Claude Code = un brief** (`docs/sessions/<id>.md`), écrit à
l'ouverture du jalon avec les décisions d'architecture déjà prises par
Martin. `/session <id>` la mène de bout en bout : état des lieux, code, un
sous-agent testeur qui cherche à la mettre en défaut, un sous-agent
relecteur en lecture seule, au plus deux tours de correction, le rapport
et un script de commits vérifié. Elle ne s'arrête pour Martin que sur les
arrêts que listent `CLAUDE.md` et le brief ; `/brief <id>` reste là pour
une session qui doit attendre son go après l'état des lieux. Les règles
communes à toutes les sessions (périmètre, backlog, vérifications au
vert, rapport, checklist manuelle, ni commit ni tag) sont dans
`CLAUDE.md`.

**Commits.** Martin les fait en lançant le script relu que produit la
session (`git commit -s`, Conventional Commits en anglais, corps qui
explique le pourquoi), puis pousse et tague lui-même.
Une session dans le cloud, que Martin pilote depuis son téléphone,
committe sur sa branche `claude/…`, pousse et ouvre une pull request.
Elle finit par un bilan parlé en mp3 (`/bilan-vocal`) : Martin l'écoute,
répond en dictant, puis fusionne la pull request en *squash*
(`CLAUDE.md`, « Session dans le cloud »).

**Clôture d'un jalon.** Checklist manuelle faite → commits → CI verte sur
`main` → tag → `release.yml` publie (binaires nommés à la bonne version,
`SHA256SUMS.txt`, attestation de provenance) → mise à jour de ce document.

## 3. Où on en est

| Version | Type | Contenu |
|---|---|---|
| v0.1.0 | rampe | Noyau : xref classique et flux, `/Prev`, filtres, object streams, reconstruction par scan, écriture, chiffrement RC4/AES en lecture, corpus public |
| v0.2.0 | rampe | Opérations de pages dans le noyau et la CLI (fusion, extraction, découpage, rotation, suppression) |
| v0.3.0 – v0.3.3 | rampe | Chargeur de modules WASM audité, première fenêtre Tauri : vignettes PDFium, réordonner, supprimer, vue d'une page, rotation avec annuler/refaire |
| v0.3.4 | palier | Release publiant de vrais binaires, CI épinglée, actionlint, fuzz étendu (0 crash / ~1,3 M exécutions), signalement privé de vulnérabilités — plus palette ambre, icône du carcajou, panneau F4, zoom, raccourcis navigateur neutralisés, avertissement avant perte |
| v0.4.0 | rampe | Fusion multi-documents depuis l'interface, vignettes alignées quelle que soit l'orientation, marqueur « — DEV » dans le titre, README/CONTRIBUTING en anglais |
| v0.4.1 | palier | WebView durcie (CSP stricte, capabilities réduites, port de débogage et menu contextuel natif fermés en release, ADR 0007) ; documentation rendue vraie ; fixture `mixed12.pdf` et son générateur ; fins de ligne du dépôt |
| v0.5.0 | rampe | Outils de pages complets depuis la fenêtre : choisir les pages de chaque fichier fusionné (et `fyp merge --pages`), extraire la sélection vers un nouveau fichier, découper le document ; une extraction refuse d'écrire sur le fichier ouvert |
| v0.5.1 | palier | Reconstruction d'un fichier hostile en temps linéaire ; PDFium dans un processus de rendu à part et borné (ADR 0008) ; écriture atomique dans la CLI (refus de remplacer sans `--force`) et dans la fenêtre, le dernier fichier enregistré protégé ; propositions WebAssembly inutilisées refusées (`fyp-host` 0.3.0) ; tag égal à la version du workspace exigé par l'outil. Contient aussi la lecture des signets et des liens par le noyau et la CLI (v0.6.0-A et A2), sans effet dans la fenêtre |
| v0.6.0 | rampe | Navigation dans la fenêtre : panneau des signets (F6), liens internes cliquables, lien web montré dans un bandeau, son site à part, puis ouvert par le navigateur ou la messagerie du système sur un bouton seulement ; la fenêtre ne navigue jamais. Plafonds mémoire contre les fichiers piégés pour signets, liens, fusion et découpage, dans le noyau, la CLI et la fenêtre. La lecture par le noyau et `fyp outline`, `fyp links` étaient sortis en v0.5.1 |
| v0.6.1 | palier | Protection de l'utilisateur : un fichier fait de quelques pages ne garde plus ce qui ne tenait qu'aux autres, aux limites près que donne `SECURITY.md` (ressources partagées : v0.6.2) ; liens `mailto:` piégés refusés ; ni téléchargement, ni sélecteurs du navigateur, ni réseau pour la page ; WebView2 ne signale plus ses plantages à Microsoft et ne s'y connecte plus de lui-même ; modules trop complexes refusés avant compilation (`fyp-host` 0.4.0) |
| v0.6.2 | palier | Modules signés et suites de l'audit : un module que le projet n'a pas signé est refusé, sans réseau (`fyp-host` 0.5.0) ; la fenêtre et `fyp` préviennent qu'enregistrer un PDF signé invalide sa signature ; une page extraite n'emporte plus les images, polices et dessins des autres, aux limites près que donne `SECURITY.md` ; les flux piégés qui figeaient l'ouverture sont bornés |
| **v0.6.3** | palier | Lecture des pages et des liens : ce qu'une opération lit est borné, un petit PDF piégé ne fige plus la fenêtre à l'ouverture et n'occupe plus la lecture des liens ; reste le découpage d'un tel fichier en milliers de parties |

Note : les binaires de la Release v0.3.4 portent le nom 0.3.3 (version du
workspace non montée avant le tag) ; ceux de v0.4.0, publiée le
18 septembre 2026, portent le numéro de leur release. `release.yml` appelle
désormais `tools/check_version.py --tag`, et depuis v0.4.1 la version du
workspace avance au patch du palier ; depuis le palier v0.5.1, l'outil
refuse tout tag qui ne nomme pas exactement cette version
(`docs/paliers.md`, « Nommage ») : la récidive est empêchée des deux
côtés.

### Dettes connues, par ordre de gravité

1. **Dette WASM** : la signature des modules est vérifiée depuis `fyp-host`
   0.5.0 (session v0.6.1-B), avec la clé de Martin, mais la révocation
   d'une clé ou d'un module reste à écrire. La compilation est bornée par la
   forme du module, pour les formes connues, depuis `fyp-host` 0.4.0
   (session v0.6.1-A). Acceptable tant qu'aucun module tiers n'est
   installable depuis un fichier. → révocation avant la 1.0.
2. **Processus de rendu aux droits de l'utilisateur : isolé, pas encore
   sandboxé.** Un défaut de PDFium exploité ne fait plus tomber la fenêtre
   et ne donne la main que sur ce processus, mais celui-ci lit et écrit
   encore les fichiers de l'utilisateur. → à faire avant d'annoncer un
   rendu sandboxé, ou sur un rapport de vulnérabilité de PDFium
   exploitable (`docs/backlog-technique.md`, « Restreindre les droits du
   processus de rendu ») ; voir § 7.

Soldées au palier v0.4.1 : la WebView non durcie, qui avait une CSP mais
trop permissive (ADR 0007), et la documentation fausse. Soldée au palier
v0.5.1 (sessions A et B, 3 et 4 octobre 2026) : PDFium dans le processus
principal, où un crash sur un fichier hostile tuait l'application ; il
tourne désormais dans un processus de rendu à part (ADR 0008), ce qui
laisse la dette n° 2.

## 4. Ce que promet la 1.0 (critères de sortie)

La 1.0 est une promesse de stabilité. Chaque critère doit être vérifiable.

**Avant la 1.0 : la version à montrer.** Décidée par Martin le 27 décembre
2026, et obligatoire : le but est un outil PDF libre, complet et sûr, face
à Adobe, et cette version en est la première marche. C'est celle qu'on
peut mettre entre les mains de quelqu'un. Elle sait, en plus de ranger les
pages et de naviguer :
- lire confortablement (ajustement à la largeur, plein écran), dans le
  nouveau visuel ;
- rechercher, sélectionner et copier du texte ;
- imprimer ;
- écrire du texte sur une page et y poser l'image de sa signature.
Ces quatre points sont aussi des critères de la 1.0, ci-dessous ; l'ordre
qui y mène est au § 5. Chercher des utilisateurs n'est pas une priorité
tant qu'elle n'existe pas (Martin, le même jour) : on prévoit pour eux,
sans les attendre.

**Aux utilisateurs — « vous pouvez désinstaller votre lecteur actuel »**
- [ ] Le banc de fidélité ne signale aucune perte de contenu silencieuse
      sur le corpus de référence.
- [ ] Le noyau réécrit 100 % du corpus ouvrable sans perte (jalon
      « round-trip », `FYP_CORPUS_STRICT=1` bloquant en CI).
- [ ] Rechercher, sélectionner et copier du texte.
- [ ] Imprimer.
- [ ] Naviguer : signets, liens internes, ajustement à la largeur, plein écran (signets et liens : faits en v0.6.0).
- [ ] Remplir un formulaire et l'enregistrer.
- [ ] Écrire du texte sur une page et y poser l'image de sa signature
      (ajouté par Martin le 27 décembre 2026).
- [x] Être averti avant de modifier un PDF signé électroniquement : fait au
      palier v0.6.2.
- [x] Opérations de pages complètes depuis l'interface : fusion par plages,
      extraction, découpage, rotation, réordonnancement, suppression
      (fusion vers un nouveau fichier et duplication d'une page : backlog).
- [ ] Surligner, souligner, barrer, ajouter une note.
- [ ] Dessiner à main levée, avec une palette de couleurs (ajouté par Martin
      le 2 janvier 2027).
- [ ] Protéger un document par mot de passe (chiffrement à l'écriture).
- [x] Un enregistrement ne peut jamais laisser un fichier à moitié écrit :
      fait au palier v0.5.1 (sessions v0.5.1-C1 pour la ligne de commande,
      v0.5.1-C2 pour la fenêtre).

**Sécurité — aucune dette connue à la sortie**
- [x] WebView durcie (CSP, capabilities minimales, DevTools absents en
      release) : fait au palier v0.4.1, ADR 0007.
- [x] Rendu isolé dans un processus séparé : fait au palier v0.5.1,
      ADR 0008 (ses droits restent ceux de l'utilisateur : § 3, dette n° 2).
- [ ] Compilation des modules bornée (pour les formes connues, session
      v0.6.1-A ; borne complète : un processus à part, ADR 0003),
      modules signés et vérifiés hors ligne (vérification : faite, session
      v0.6.1-B ; révocation : à faire).
- [ ] Fuzzing continu en CI ; politique de sécurité publiée (versions suivies).

**Aux auteurs de modules**
- [ ] `fyp-plugin-api` en 1.0 : contrat figé, changement cassant = 2.0.
- [ ] Installation d'un module depuis un fichier, vérification de signature
      sans réseau, écran de consentement aux permissions (ADR 0003, 0006).
- [ ] Documentation pour auteurs, gabarit de module, un exemple complet.

**Normes**
- [ ] Validation des signatures PAdES présentes dans un document.

**Distribution — ressembler à VLC**
- [ ] Installeur Windows signé (piste : SignPath Foundation, gratuit pour le
      libre) ; paquets Linux (AppImage et `.deb`).
- [ ] Distribution par un gestionnaire de paquets qui porte les mises à
      jour, puisque le cœur n'a pas de réseau : winget. Flathub est
      souhaité, sans que la 1.0 en dépende (`docs/etude-linux-macos.md`).
- [ ] Interface en français et en anglais ; entièrement utilisable au
      clavier ; testée avec un lecteur d'écran.
- [ ] Peut devenir le lecteur PDF par défaut ; écran « À propos » avec
      version et commit.
- [ ] Documentation utilisateur.

**Explicitement repoussé en 1.x** : rapports de conformité PDF/A et PDF/UA
et catalogue signé de modules (décidé par Martin le 27 décembre 2026 ; la
signature des modules et leur installation depuis un fichier restent des
critères de la 1.0), conformité PDF/X, PDF/E, PDF/VT et
correction assistée, signature PAdES (signer, pas seulement valider), OCR,
gras et italique sur un texte déjà dans le PDF (Martin, 2 janvier 2027 ;
`docs/etude-annotation.md`), rédaction irréversible, filigrane et numérotation des pages, macOS (décidé
par Martin le 27 décembre 2026, `docs/etude-linux-macos.md`), téléphone
(écarté le même jour), bascule éventuelle vers hayro.

## 5. Les prochains jalons (horizon détaillé)

Seuls les jalons proches sont numérotés et détaillés. Les autres (§ 6) sont
dans un ordre indicatif, revu à chaque palier.

### v0.4.1 — Palier « WebView et documentation vraie » : fait
Session A (19 septembre 2026) : WebView durcie, ADR 0007. Session B
(20 septembre 2026) : documentation vraie, `mixed12.pdf`, workspace à 0.4.1.

### v0.5.0 — Rampe « outils de pages complets » (3 sessions) : faite
- Session A, noyau (20 septembre 2026) : `ops::merge_selected` prend une
  sélection de pages par document, et `fyp merge` un `--pages` par fichier.
- Session B, extraction et découpage (23 septembre 2026) : « Extraire la
  sélection… » vers un nouveau fichier et « Découper… » (toutes les N pages
  ou avant les pages sélectionnées) depuis la fenêtre, d'après l'ordre
  affiché.
- Session C, fusion par pages (3 octobre 2026) : un bandeau choisit les
  pages de chaque fichier fusionné, lues comme la ligne de commande les
  lit ; une extraction refuse d'écrire sur le fichier ouvert. La fusion
  ajoute les pages à la grille, comme une modification que Ctrl+Z annule,
  plutôt que d'écrire un nouveau fichier : la grille montre déjà le fichier
  final, que `Enregistrer sous…` écrit. La fusion vers un nouveau fichier
  est au backlog.
- Fin : chaque opération de la rampe a un test qui écrit son résultat puis
  le relit sans réparation ; checklist manuelle des trois gestes
  (`docs/sessions/v0.5.0-cloture-rapport.md`).

### v0.5.1 — Palier « rendu isolé et écritures sûres » : fait
Sessions recover, A et B (octobre 2026) : reconstruction d'un fichier
hostile en temps linéaire, PDFium dans un processus de rendu à part,
borné en mémoire et arrêté avec la fenêtre (ADR 0008). Sessions C1
(6 décembre 2026) et C2 (15 décembre 2026) : écriture atomique dans la
CLI et dans la fenêtre, dernier fichier enregistré protégé, pages citées
à partir de 1, propositions WebAssembly inutilisées refusées. Clôture
(15 décembre 2026) : grille de sortie (`docs/sessions/v0.5.1-cloture-rapport.md`),
tag égal à la version du workspace exigé par l'outil, avis de sécurité
vérifiés chaque nuit, `fyp-host` 0.3.0 ; le palier porte aussi la lecture
des signets et des liens de v0.6.0-A et A2.

Hors série, session `securite-bombes` le 24 décembre 2026 (pull request),
issue de l'audit de sécurité du 23 décembre : la mémoire qu'un PDF peut
demander au noyau est plafonnée, `wasmtime` passe à 48.0.12
(`docs/sessions/securite-bombes.md`). Ses deux suites sont sorties en
v0.6.0 (ci-dessous).

### v0.6.0 — Rampe « navigation » (2 sessions) : faite
Session A (6 décembre 2026) : le module `navigation` du noyau lit signets
et liens, `fyp outline` et `fyp links` ; correctif A2 (10 décembre) : une
adresse de lien toujours rendue en ASCII visible. Ces deux parts sont
sorties avec v0.5.1. Session B (24 décembre 2026) : panneau des signets
(F6), liens cliquables dans la vue d'une page, bandeau d'un lien web avec
son site à part, ouverture par `tauri-plugin-opener` depuis Rust seulement,
fenêtre qui ne navigue jamais. Hors série, le même 24 décembre,
issues de l'audit de sécurité du 23 : `securite-bombes-2` plafonne la
mémoire des signets, des liens, de la fusion et du découpage dans le noyau
et la CLI, et `securite-bombes-fenetre` le découpage et la fusion de la
fenêtre (`docs/sessions/securite-bombes-2.md`,
`securite-bombes-fenetre.md`). Clôture (24 décembre 2026) : tests noyau,
fenêtre et script `tools/ui_smoke/navigation.py`, checklist manuelle
faite par Martin (`docs/sessions/v0.6.0-B-rapport.md`, § 8 ; rapport de
clôture : `docs/sessions/v0.6.0-cloture-rapport.md`). La dette de la rampe est au
backlog (vue de destination non appliquée, liste figée des seconds
niveaux…).

### v0.6.1 — Palier « protéger l'utilisateur » : clos
Ouvert le 10 décembre 2026 sous le nom « modules bornés et signés », élargi
le 27 décembre après la revue de la charte et l'audit de sécurité, puis
publié plus tôt que prévu, avec l'accord de Martin le même jour, pour ne pas
faire attendre la session E. Sessions du 27 décembre 2026 :
- A : plafonds de forme vérifiés avant de compiler un module.
- C : un lien `mailto:` ne demande plus de pièce jointe, une adresse web
  sans site n'est plus suivie, la fenêtre ne télécharge rien.
- E : un fichier fait de quelques pages ne garde plus ce qui ne tenait
  qu'aux autres, aux limites près que donne `SECURITY.md`.
- F : la page n'a plus les sélecteurs de fichiers du navigateur, et son
  navigateur n'a plus de réseau.
- G, première partie : les plantages de WebView2 ne sont plus signalés à
  Microsoft.
- H, sur le PC : WebView2 ne se connecte plus de lui-même à Microsoft.
- Clôture : `docs/sessions/v0.6.1-cloture-rapport.md`.

La lettre D a servi de nom provisoire et n'a pas de session. B et la fin de
G passent en v0.6.2 ; leurs briefs gardent leur nom.

### v0.6.2 — Palier « modules signés et suites de l'audit » : clos
Ce que la v0.6.1 n'a pas attendu, juste après son tag et avant le visuel.
- Session v0.6.1-B, dans le cloud : modules signés par la clé du projet,
  vérifiés sans réseau. Faite le 27 décembre 2026
  (`docs/sessions/v0.6.1-B-rapport.md`), pull request #36, clé publique de
  Martin comprise. Module de fusion signé par Martin le 28 décembre 2026.
- Session v0.6.1-G, seconde partie, sur le PC : avertir qu'enregistrer un PDF
  signé invalide sa signature (`docs/sessions/v0.6.1-G.md`). **Faite** le
  27 décembre 2026 (`docs/sessions/v0.6.1-G2-rapport.md`).
- Session `copie-partielle-ressources`, dans le cloud : une page extraite
  n'emporte pas les images ni les dessins des autres. Faite le 28 décembre
  2026 (`docs/sessions/copie-partielle-ressources-rapport.md`).
- Session `chaine-de-filtres`, sur le PC, ajoutée le 1er janvier 2027 : un
  flux piégé par ses filtres ne fige plus l'ouverture. Faite le même jour
  (`docs/sessions/chaine-de-filtres-rapport.md`).
- Session `budget-de-decodage`, sur le PC, ajoutée le 1er janvier 2027 : un
  petit fichier fait de dizaines de tels flux non plus. Faite le même jour
  (`docs/sessions/budget-de-decodage-rapport.md`).
- Clôture : `docs/sessions/v0.6.2-cloture-rapport.md`.
- Hors palier, dans le cloud aussi : le miroir Codeberg de l'ADR 0001
  (`docs/sessions/miroir-codeberg.md`).

### v0.6.3 — Palier « lecture des pages et des liens » : clos
Décidé par Martin le 1er janvier 2027 : la 0.6.2 sort d'abord. Un petit PDF
fabriqué exprès y figeait la fenêtre à l'ouverture (60 Ko, 16 secondes ;
238 Ko, une minute) et occupait `fyp links` bien plus (moins de 3 Ko, deux minutes),
sans que rien ne sorte du PC. Une même cause, corrigée :
`docs/backlog-technique.md`, « `ops::pages` ne compte pas le texte qu'il
parcourt ». Martin a choisi le même jour une version à part, la v0.6.3,
avant le nouveau visuel.
- Session `lecture-des-pages`, sur le PC : l'ouverture, l'extraction, les
  liens et la réécriture sont bornés. Faite le 1er janvier 2027
  (`docs/sessions/lecture-des-pages-rapport.md`).
- Clôture : `docs/sessions/v0.6.3-cloture-rapport.md`.

### v0.7.0 — Rampe « nouveau visuel » (4 sessions et la clôture)
Demandée par Martin le 27 décembre 2026 : une fenêtre plus belle, moins
austère et plus accueillante, qui reste un logiciel de travail. Il a
approuvé les maquettes de `docs/maquettes/v0.7.0/`, dans leurs deux
ambiances (la claire par défaut, la sombre au choix), et les fait passer
avant les calques. Sur le PC, après la v0.6.3. Il voit chaque écran et
l'accepte avant que le suivant commence.
- Session A : couleurs claires, barre d'outils aux boutons nommés, barre
  de sélection, grille des pages (`docs/sessions/v0.7.0-A.md`).
- Session B : lecture d'une page, signets et vignettes, zoom en pinçant le
  pavé tactile (demandé par Martin le 2 janvier 2027), écran d'accueil
  (`docs/sessions/v0.7.0-B.md`).
- Session C : thème sombre, au choix de l'utilisateur, où seules les couleurs
  changent (demandé par Martin le 1er janvier 2027 ;
  `docs/sessions/v0.7.0-C.md`).
- Session D : bouton qui met 4YouPDF à jour, en ne prenant que les fichiers
  changés ; seule connexion de l'application, sur un clic ; « Quoi de
  neuf », les changements en quelques puces sans mot technique (demandés par
  Martin le 2 janvier 2027 ; ADR 0010, `docs/sessions/v0.7.0-D.md`).
- Clôture : `docs/sessions/v0.7.0-cloture.md`.
- Aucune commande Tauri nouvelle, hors session D ; aucun état signalé par la couleur
  seule ; seule chose retenue par la fenêtre, le thème choisi.
- Fin : scripts de `tools/ui_smoke/` sur un bureau Windows invisible, rien
  de coupé à la taille d'ouverture ni à la taille minimale, captures du
  build release comparées aux maquettes.

### v0.7.1 — Palier « protéger et ne rien perdre » (3 sessions)
Sécurité d'abord. Contenu décidé le 27 décembre 2026 : Martin veut rester
à la page plutôt que prendre de la dette, et suit les options recommandées.
Avec le visuel, le palier dépassait trois sessions : il est coupé en deux,
et la consolidation du visuel devient la v0.7.2.
- Session A, sur le PC : la fenêtre ne lit et n'écrit que les fichiers que
  l'utilisateur a choisis (sélecteur, dépôt, ligne de commande). Le côté
  Rust refuse tout autre chemin, partages réseau compris
  (`docs/backlog-technique.md`, « Les commandes de la fenêtre acceptent
  n'importe quel chemin venu de la page »).
- Session B, sur le PC : PDFium passé à une version récente, qui affiche la
  compression Brotli. Aujourd'hui, une page ainsi compressée s'affiche
  blanche, sans un mot (`docs/backlog-technique.md`, « Lire la compression
  Brotli »).
- Session C, dans le cloud : le noyau lit Brotli, et une fusion reprend les
  pièces jointes des fichiers ajoutés, perdues aujourd'hui sans un mot
  (`docs/backlog-ui.md`, « Une fusion perd les pièces jointes »). Le brief
  autorise pour cela à toucher à `fyp-core`. Peut passer avant A et B.
- La charte relue promesse par promesse contre le code, comme à chaque
  palier. Fin : grille de `docs/paliers.md`.

### v0.7.2 — Palier « consolidation du visuel » (1 à 2 sessions)
Ajouté le 27 décembre 2026, avec l'accord de Martin sur l'ordre des
versions, d'abord sous le numéro v0.7.1.
- La CI lance `tools/build_ui.py` à chaque pull request : types et tests de
  l'interface, qui ne tournent qu'au moment d'une release
  (`docs/backlog-technique.md`, « Vérifier l'interface dans la CI »).
- Lecteur d'écran : signets et vignettes annoncés comme des boutons.
- Défauts de la fenêtre notés au backlog : titre sans le nom du document,
  Échap qui ferme trop de bandeaux, fusion qui perd calques et structure
  d'accessibilité sans le dire.
- Fin : grille de `docs/paliers.md`.

### v0.8.0 — Rampe « confort de lecture » (2 sessions)
- Ajustement à la largeur et à la hauteur ; mode plein écran (où vont les
  bandeaux, comment Échap se partage) ; écran « À propos » (version, commit,
  licence), qui reprend le bouton « Chercher une mise à jour » de la v0.7.0.
- Documents récents à l'accueil, à cadrer d'abord (`docs/backlog-ui.md`) :
  la liste reste sur la machine, s'efface et se coupe.
- Numéros de page imprimés (« iv », « 12 ») montrés à côté du rang dans le
  fichier (`/PageLabels`, ISO 32000-2, 12.4.2).
- Fin : checklist manuelle ; rien de modifié dans `render.rs` hors besoin
  démontré.

### Le texte dans le noyau — dans le cloud, dès la fin de la v0.6.2
Décidé par Martin le 27 décembre 2026 : le texte est le chantier le plus
long et presque tout en dépend, et ses premières étapes ne touchent pas la
fenêtre. Elles avancent donc dans le cloud pendant que le PC fait le
visuel, **une seule session cloud à la fois**, et seulement une fois la
v0.6.2 finie.
- Les étapes 1 à 3 du bloc A (§ 6) : extraction du texte et `fyp text`,
  palier de l'interpréteur de contenu, polices composites et position de
  chaque caractère.
- Sans effet dans la fenêtre : chaque étape sort avec la version taguée à
  ce moment-là, comme la lecture des signets est sortie en v0.5.1.
- Le brief de chaque étape autorise à toucher à `fyp-core`.

### v0.9.0 — Rampe « imprimer » (à découper à son ouverture)
Avancée du bloc B le 27 décembre 2026 : presque tout le monde imprime.
- D'abord un ADR sur l'approche (§ 7), puis Ctrl+P et le bouton.
- Fin : une impression réelle ou vers un fichier, comparée à la page
  affichée ; choix des pages et de l'orientation.

### v0.10.0 — Rampe « chercher et copier du texte » (à découper à son ouverture)
Les étapes 4 et 5 du bloc A (§ 6), dans la fenêtre, sur le PC : la
recherche (Ctrl+F rendu à l'application), puis la sélection et la copie.
Elles s'appuient sur le texte lu par le noyau (ci-dessus).

### Le modèle d'édition — dans le cloud, après le texte dans le noyau
Décidé par Martin le 28 décembre 2026 (ADR 0009) : le fichier d'origine
n'est jamais modifié ; le noyau tient à côté une couche de changements et
un journal des gestes, qui porte l'annulation. Écrire sur une page en a
besoin : les étapes 1 à 4 de l'ADR sont finies avant la v0.11.0.
- Étapes 1 (la couche), 2 (le journal et son budget mémoire) et
  4 (enregistrer par ajout, pour garder une signature) : dans le cloud,
  **une seule session cloud à la fois**, après les étapes 1 à 3 du bloc A.
- Étape 3 (l'historique de la fenêtre s'appuie sur celui du noyau) : sur
  le PC.
- Chaque étape touche `fyp-core` : un brief par étape, qui dit exactement
  ce qu'il ouvre (ADR 0009, « Règle pour toucher le noyau »).

### v0.11.0 — Rampe « écrire sur une page » (à découper à son ouverture)
Écrire du texte n'importe où sur une page et y poser l'image de sa
signature manuscrite (bloc B, point 3, § 6). Avec elle, la **version à
montrer** du § 4 est atteinte.
Elle s'appuie sur le modèle d'édition (ci-dessus, ADR 0009).
- **La signature est enregistrée pour resservir, sur la machine et sans
  compte** (Martin, 2 janvier 2027). On la dessine ou on choisit une image
  une fois, puis on la pose d'un clic. C'est une image, pas une signature
  électronique, et l'interface le dit.
- Elle reste dans le dossier de données de 4YouPDF, jamais envoyée ni
  accessible à un module. Rien n'est retenu sans l'accord de l'utilisateur,
  qui peut l'effacer à tout moment.
- Proposé, à trancher dans le brief : la chiffrer avec la session Windows
  (DPAPI, portée de l'utilisateur), pour qu'une copie du fichier ne serve
  pas ailleurs. Cela ne protège pas d'un programme lancé dans cette même
  session. Le projet interdisant `unsafe`, il faut une dépendance, à
  autoriser dans le brief : `windows-dpapi` ou `keyring`, non essayées. Si
  la signature ne se déchiffre plus, l'interface propose de la refaire.
- **Windows demande son code avant de poser la signature enregistrée**
  (Martin, 2 janvier 2027) : code PIN, empreinte ou visage, par Windows
  Hello (`UserConsentVerifier`). 4YouPDF ne voit jamais le code, seulement
  la réponse. Vérifié dans la documentation de Microsoft, pas essayé :
  l'appel prévu pour une application de bureau
  (`RequestVerificationForWindowAsync`) demande la build 22000, donc
  Windows 11, et il est `unsafe` en Rust : même question de dépendance que
  ci-dessus.
- Proposé, à trancher dans le brief : le code est demandé une fois par
  document ouvert ; sans Windows Hello (non configuré, interdit par
  l'entreprise, Windows 10), la signature n'est pas enregistrée, et on la
  dessine ou on choisit son image à chaque fois.
- Limite à dire à l'utilisateur : ce code protège la signature gardée par
  4YouPDF. Il ne prouve rien à celui qui reçoit le PDF, et n'empêche pas
  quelqu'un de poser une autre image ; seule une signature électronique le
  ferait (1.x).

Un palier suit chacune de ces rampes si la dette le demande, et au plus
tard la v0.11.0.

### Rampe « annoter le texte » (3 sessions), juste après la v0.11.0
Demandée par Martin le 2 janvier 2027, avec le dessin (rampe suivante) ;
numéro donné à l'ouverture. Techniques vérifiées et essayées :
`docs/etude-annotation.md`. S'appuie sur la position du texte (v0.10.0) et
sur le modèle d'édition (ADR 0009).
- Session A, noyau, dans le cloud : écrire surlignage, soulignement, texte
  barré et note (ISO 32000-2, 12.5.6), toujours avec leur apparence ; les
  retirer.
- Session B, fenêtre, sur le PC : la barre d'outils se partage en trois
  onglets, **Pages**, **Lire** et **Annoter** ; ouvrir, annuler, refaire,
  enregistrer et imprimer restent visibles dans les trois. Martin approuve
  une maquette avant le code.
- Session C, fenêtre, sur le PC : sélectionner du texte fait apparaître
  surligner, souligner, barrer et copier, avec le choix de la couleur ; un
  clic sur une annotation permet de la retirer.
- Fin : un fichier annoté, relu par le noyau, s'affiche pareil dans un
  second moteur que PDFium ; chaque geste s'annule.

### Rampe « dessiner » (2 sessions), juste après la précédente
- Session A, noyau, dans le cloud : écrire un trait (annotation `Ink`) avec
  son apparence lissée ; nombre de points borné.
- Session B, fenêtre, sur le PC : crayon, palette de couleurs, épaisseur,
  gomme qui retire un trait entier, dans l'onglet Annoter ; souris, doigt et
  stylet. Retard du trait mesuré avant d'optimiser. Aucune dépendance.
- Fin : comme la rampe précédente.

### Rampe « ce que contient le fichier » (2 à 3 sessions), après la version à montrer
Décidée par Martin le 27 décembre 2026, après comparaison de la norme avec
ce document : quatre oublis, dont un (les numéros de page) est en v0.8.0.
D'abord numérotée v0.9.0, elle passe après la version à montrer au bilan
du même jour : chercher un mot et imprimer servent à tout le monde, ces
trois points à moins de gens. Choix du coordinateur sur la recommandation
du bilan, que Martin peut renverser ; numéro donné à l'ouverture. Détail
de chaque point : `docs/backlog-ui.md`.
- Pièces jointes : les lister et en enregistrer une sur demande, dont les
  données d'une facture Factur-X. Jamais ouvertes ni lancées par 4YouPDF.
- Commentaires déjà présents : une liste, un clic mène à la page.
- Informations du fichier (auteur, dates, logiciel) : les voir, et les
  effacer dans le fichier enregistré.
- Session A, noyau et CLI, dans le cloud ; session B, et C au besoin, la
  fenêtre, sur le PC.
- Fin : tests noyau sur des fixtures, dont des pièces jointes au nom ou à
  la taille piégés ; un fichier dont on a effacé les informations, relu,
  n'en contient plus.

### Rampe « calques » (2 sessions), après le texte
Demandée par Martin le 6 décembre 2026, placée après la lecture,
l'impression et le texte le 27 décembre 2026 ; numéro donné à
l'ouverture. Au bilan du même jour, la repousser après la 1.0 a été
proposé ; Martin n'a pas tranché, elle garde sa place. Cocher et décocher les calques d'un PDF (contenu optionnel, ISO 32000-2, 8.11), par exemple les couches
d'un plan de salle.
- Noyau : lire les calques (`/OCProperties` : groupes `/OCGs`, leur nom,
  la configuration par défaut `/D` avec `/BaseState`, `/ON`, `/OFF`,
  `/Order` pour l'arborescence, `/Locked`, `/RBGroups` pour les choix
  exclusifs) ; produire en mémoire une copie du document dont seule la
  configuration `/D` change. Dans le cloud.
- Interface : panneau des calques, à côté de celui des signets ; décocher
  un calque redessine la page sans lui. Rien n'est écrit sur le disque
  tant que l'utilisateur n'enregistre pas. Sur le PC.
- Vérifié le 6 décembre 2026 : l'API publique de PDFium (release
  `chromium/8044`) n'a aucune fonction pour masquer un calque ; PDFium
  dessine selon la configuration `/D` du fichier. D'où la copie en
  mémoire à la configuration changée, que le processus de rendu reçoit à
  la place du fichier. À mesurer dans la session : que PDFium respecte
  bien `/OFF` et `/BaseState`, et le temps d'un nouveau chargement sur un
  gros plan.
- Lié : la fusion perd les calques d'un fichier fusionné
  (`docs/backlog-ui.md`, « Dire ce qu'une fusion ne reprend pas »).
- Fin : tests noyau sur des fixtures à calques (dont des choix
  exclusifs) ; checklist manuelle sur un vrai plan.

## 6. Au-delà : les blocs jusqu'à la 1.0 (ordre indicatif)

Chaque ligne deviendra un jalon numéroté quand elle entrera dans l'horizon
détaillé. Un palier s'intercale au moins après chaque bloc.

**Bloc A — Le texte** *(clé de voûte : recherche, sélection, annotations,
PDF/UA et, plus tard, OCR et rédaction en dépendent ; étapes 1 à 3 dans le
cloud dès la fin de la v0.6.2, étapes 4 et 5 en v0.10.0 : § 5)*
1. Extraction du texte par le noyau, polices simples et `/ToUnicode` ;
   commande `fyp text` ; comparaison avec `pdftotext` sur un sous-ensemble
   du corpus ; nouvelle cible de fuzz.
2. Palier : robustesse et performance de l'interpréteur de contenu.
3. Polices composites (Type0/CID) et position de chaque caractère.
4. Recherche dans l'interface (Ctrl+F rendu à l'application).
5. Sélection et copie du texte.

**Palier mémoire** (après le bloc A, avant tout travail sur plusieurs
documents ouverts) : lecture du fichier par blocs à la demande et budget
mémoire de l'hôte, que l'ADR 0004 demandait. `Document` emprunte
aujourd'hui les octets du fichier entier, ce qui touche presque tout le
dépôt : un palier à lui seul. Depuis v0.5.1, la copie de PDFium vit dans
le processus de rendu.

**Bloc B — Interagir avec le document**
1. Impression : avancée en v0.9.0 (§ 5).
2. Annotations de balisage : surligner, souligner, barrer, note
   (ISO 32000-2, 12.5.6), puis le dessin à main levée : deux rampes, juste
   après la v0.11.0 (§ 5).
3. Remplir un formulaire AcroForm et l'enregistrer.
   - Écrire du texte n'importe où sur une page, pour un formulaire sans
     champs, comme un papier scanné. Avancé en v0.11.0, avec l'image de la
     signature (§ 5). Gras et italique sur ce texte ajouté : au choix de
     l'utilisateur, dès la v0.11.0.
   - Poser l'image de sa signature manuscrite. Ce n'est pas une signature
     électronique, et l'interface le dit. L'image reste sur la machine.
4. Protéger par mot de passe (chiffrement AES-256 à l'écriture).
5. Enregistrement atomique garanti : acquis au palier v0.5.1.

**Bloc C — Ouvrir aux modules tiers**
1. Borne de compilation (v0.6.1) et signature des modules (v0.6.2) : faites
   pour l'essentiel. Restent la révocation et la compilation dans un
   processus à part (§ 4).
2. Installer un module depuis un fichier, écran des permissions.
3. `fyp-plugin-api` 1.0 candidat, documentation pour auteurs, gabarit,
   exemple complet.
4. Catalogue signé hors application : après la 1.0 (§ 4).

**Bloc D — Normes**
1. Validation des signatures PAdES (hors ligne, et dit comme tel).
2. Rapports de conformité PDF/A et PDF/UA : après la 1.0 (§ 4).

**Bloc E — Distribution** *(Linux et macOS : `docs/etude-linux-macos.md`)*
1. Installeur Windows signé.
2. Linux, la fenêtre (1 session) : processus de rendu arrêté avec elle,
   gardien de la mémoire complété, liens web ouverts, PDFium en CI.
3. Linux, les paquets (1 session) : AppImage et `.deb`.
4. winget ; Flathub à part, son dossier devant être écrit par un humain.
5. Traduction anglaise de l'interface ; accessibilité clavier et lecteur
   d'écran ; association comme lecteur par défaut.
6. Documentation utilisateur.

**1.0.0-rc — Palier de sortie**
- Gel des fonctionnalités ; tous les critères du § 4 cochés ; revue de
  sécurité par les moyens du projet (§ 2), une relecture humaine extérieure
  restant bienvenue sans être une condition (Martin, 27 décembre 2026) ;
  round-trip du corpus bloquant ; banc de fidélité propre ; puis 1.0.0.

**Après la 1.0 — normes et catalogue** : rapports de conformité PDF/A et
PDF/UA, catalogue signé de modules (§ 4).

**Après la 1.0 — gras et italique sur un texte existant**
*(`docs/etude-annotation.md`)*. Règle fixée par Martin le 2 janvier 2027 :
ne pas enlaidir le PDF par un changement de police. Les lettres du document
sont donc gardées, épaissies ou penchées, et la ligne ne bouge pas. Demande
de savoir réécrire le contenu d'une page ; essai à refaire sur le corpus
avant le brief.

**Après la 1.0 — macOS** *(`docs/etude-linux-macos.md`)*
1. La fenêtre (1 session) : plafond de mémoire, processus de rendu arrêté
   avec elle, liens web, touche Cmd, ouverture depuis le Finder.
2. Le paquet (1 session) : `.dmg` signé et notarisé (99 $/an), hors du
   Mac App Store, puis Homebrew.

## 7. Décisions ouvertes

| Question | Options | Quand trancher |
|---|---|---|
| OCR en 1.0 ou 1.x ? | Proposé : 1.x (dépend du bloc A et des modules natifs) | Après le bloc A |
| PAdES : signer en 1.0 ? | Proposé : valider seulement en 1.0, signer en 1.x | Avant le bloc D |
| Impression | Rendu PDFium vers l'impression du système, ou autre | ADR au début du bloc B |
| Restreindre les droits du processus de rendu pour la 1.0 ? | Bac à sable du système (jeton restreint sous Windows, espaces de noms sous Linux) ou 1.x | Avant le bloc E |

Tranché au palier v0.4.1 : un ADR garde le numéro de jalon qu'il citait,
daté et suivi du bloc de ce document qui le remplace.

## 8. Reprendre dans une nouvelle discussion

Lancer, depuis la racine du dépôt :

```
powershell -ExecutionPolicy Bypass -File tools\etat_depot.ps1
```

et donner à l'IA le fichier qu'il écrit dans `..\4YouPDF-patches\` : état
Git, ce document, les backlogs, les règles de Claude Code et la fin des
derniers rapports. Puis lui demander : « découpe le prochain jalon en
briefs au format de `docs/sessions/_gabarit.md` ».

À la fin de chaque jalon, mettre à jour : le tableau du § 3, les dettes,
les cases du § 4, et faire glisser l'horizon du § 5 (le prochain bloc du
§ 6 devient des jalons numérotés).
