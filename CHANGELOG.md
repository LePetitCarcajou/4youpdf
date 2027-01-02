# Changelog

Toutes les modifications notables de 4YouPDF, une section par version à
partir de la 0.4.0, d'après les Conventional Commits du dépôt depuis le tag
précédent. Les versions antérieures, jusqu'à v0.3.4, n'ont que les notes de
leur Release GitHub, que `release.yml` produit par git-cliff (`cliff.toml`)
à partir des sujets des commits ; les groupes ci-dessous sont les siens.

## [0.6.3] — 2 janvier 2027

Une petite version corrective : des PDF piégés qui occupaient encore le
logiciel dans la 0.6.2 sont refusés ou lus vite. Aucune fonction nouvelle.

**Si vous avez extrait, supprimé ou découpé des pages, ou fusionné une
partie d'un fichier, avec une version antérieure à la 0.6.2** : le fichier
obtenu peut contenir des données des pages laissées de côté. Avant de le
partager, refaites l'opération **depuis le document d'origine**. Ce qui peut
encore rester est dans la section 0.6.2.

### Sécurité

- **core :** un petit PDF fabriqué exprès, dont chaque page est longue à
  lire, ne fige plus la fenêtre à l'ouverture (238 Ko la bloquaient une
  minute) et n'occupe plus la lecture des liens (moins de 3 Ko l'occupaient
  deux minutes). L'extraction, la rotation, la fusion et la réécriture sont
  bornées de même. Un tel fichier est refusé en quelques secondes au plus,
  par une erreur qui nomme la limite. Un petit fichier sain qui aurait la
  même forme, plus de 32 Mio de texte à parcourir pour lire ses pages, le
  serait aussi : aucun des 4 529 PDF de notre corpus public n'est dans ce
  cas. Ils donnent le même résultat qu'avant, sauf un, trop long à lire
  jusqu'ici, qui passe.
- **Ce qui peut encore durer** : découper en milliers de parties un fichier
  du même genre, mais assez léger pour être ouvert, chaque partie ayant sa
  propre limite. N'ouvrez pas d'autre fichier avant la fin : la fenêtre se
  figerait jusque-là.

### Performances

- **cli :** `fyp links` lit une fois les pages et les destinations d'un
  document, et non une fois par page : un document de 10 000 pages passe de
  plus de trois minutes à moins d'une seconde.

### Documentation

- Le plan et les maquettes du nouveau visuel (v0.7.0) sont ajustés.

## [0.6.2] — 1er janvier 2027

Un palier : modules signés et suites de l'audit (`docs/paliers.md`). La
fenêtre gagne un avertissement pour les PDF signés électroniquement.

### Sécurité

- **core :** un fichier fait de quelques pages d'un document (extraction,
  suppression de pages, découpage, fusion d'une partie d'un fichier) ne
  garde plus l'image, la police ou le dessin, texte compris, que seule une
  autre page employait, même quand le document range ceux de toutes ses
  pages dans une même liste. C'était la limite annoncée en 0.6.1. **Si vous
  avez extrait des pages avec une version antérieure pour en cacher
  d'autres, refaites l'opération depuis le document d'origine.**
- **Ce qui peut encore rester** : une page que 4YouPDF ne sait pas lire
  jusqu'au bout, ou un document trop gros, garde toute sa liste. La ligne
  de commande nomme ces pages (« attention ») ; la fenêtre ne le dit pas
  encore. Les autres limites de la 0.6.1 demeurent : informations du
  fichier, noms de calques, préfixes de numérotation, ce qui est sur une
  page gardée même invisible à l'écran.
- **core :** deux familles de petits PDF piégés ne figent plus l'ouverture :
  ceux qui enchaînent les décompressions sur un même flux (moins d'un
  kilo-octet pouvait occuper le logiciel plus de 25 secondes) et ceux qui
  rassemblent des dizaines de tels flux (22 Ko, une vingtaine de secondes).
  Ces fichiers-là s'ouvrent ou sont refusés en une ou deux secondes.
  Au-delà de la borne, une erreur nomme la limite ; dans un fichier dont la
  table est abîmée, ce qui dépasse manque sans avertissement. Les 4 529 PDF
  de notre corpus public donnent le même résultat qu'avant.
- **Ce qui peut encore bloquer** : un autre petit PDF fabriqué exprès peut
  toujours figer la fenêtre à l'ouverture, ou occuper la lecture des liens,
  de quelques secondes à plusieurs minutes, parfois bien plus. C'était déjà
  le cas avant cette version. Il fait perdre du temps, et il faut parfois
  fermer 4YouPDF de force ; il n'ouvre aucun accès à vos fichiers ni au
  réseau. La correction du cas le plus lent est la prochaine étape.
- **host :** un module que le projet n'a pas signé est refusé, sans réseau
  pour le vérifier. La signature couvre son code et les permissions qu'il
  demande. Jusqu'ici, un module qui prenait le nom de celui de fusion était
  lancé comme lui. Un auteur essaie le sien par `fyp run --allow-unsigned`,
  qui le rappelle à chaque fois. La fenêtre ne lance pas encore de modules.
  `fyp-host` passe en 0.5.0 ; `fyp modules --trusted` disparaît, il ne
  prouvait rien.
- **deps :** `zbus` 5.19.3 et `zvariant` 5.15.3, pour quatre avis de
  sécurité. Aucune version publiée de 4YouPDF ne les contient.

### Ajouts

- **app :** un bandeau dit, à l'ouverture, qu'un PDF est signé
  électroniquement et que l'enregistrer rendra sa signature invalide ; un
  rappel suit un enregistrement, une extraction ou un découpage, et la
  fusion annonce un fichier signé. Rien n'est bloqué. **4YouPDF ne vérifie
  pas la signature** : il dit qu'il y en a une, pas qu'elle est bonne. Un
  fichier signé puis modifié est encore annoncé signé, de même que certains
  formulaires d'Adobe que personne n'a signés.
- **cli :** `fyp info` dit « signé », et chaque commande qui réécrit un PDF
  signé avertit sur la sortie d'erreur. `fyp modules` affiche l'état de la
  signature de chaque module.

### Documentation

- `docs/adr/0009-modele-d-edition.md` : comment 4YouPDF modifiera un
  document sans toucher à l'original, et gardera un jour une signature.
- `README.md` et `SECURITY.md` disent que le code est écrit et relu par des
  IA, sans audit indépendant.

### Tests

- `tools/ui_smoke/signed.py` lit les avertissements d'un PDF signé dans la
  vraie fenêtre ; `tools/release_smoke.ps1` retrouve la fenêtre sur un
  bureau Windows invisible.

## [0.6.1] — 27 décembre 2026

Un palier : protéger l'utilisateur (`docs/paliers.md`). Aucune fonction
nouvelle dans la fenêtre.

**À faire si vous avez déjà extrait, supprimé ou découpé des pages, ou
fusionné une partie d'un fichier, avec une version antérieure** : le
fichier obtenu peut contenir des données des pages laissées de côté.
Avant de le partager, refaites l'opération avec la 0.6.1, **depuis le
document d'origine**. Rouvrir puis réenregistrer l'ancien résultat ne le
nettoie pas. Si une page laissée de côté est confidentielle, la 0.6.1 ne
suffit pas toujours, que le document soit scanné ou non : voir « Ce qui
peut encore rester ».

### Sécurité

- **core :** un fichier fait de quelques pages d'un document (extraction,
  suppression de pages, découpage, fusion d'une partie d'un fichier) ne
  garde plus ce qui ne tenait qu'aux pages laissées. Jusqu'ici pouvaient y
  rester la valeur d'un champ de formulaire, le texte destiné aux lecteurs
  d'écran, le titre d'un signet ou le nom d'une destination d'une page
  retirée, ainsi que les pièces jointes et les scripts du document entier.
  La fenêtre et la ligne de commande sont corrigées toutes les deux. La
  fenêtre ne dit pas encore ce qu'elle n'a pas repris : gardez le document
  d'origine si ses pièces jointes comptent.
- **Ce qui peut encore rester dans un tel fichier** : une image, une
  police ou un dessin, texte compris, quand le document range ceux de
  toutes ses pages dans une même liste (certains scanners et certaines
  imprimantes PDF le font) ; ses informations (titre, auteur) ; les noms de
  calques et les préfixes de numérotation ; ce qui est sur une page gardée,
  même invisible à l'écran. Rien ne vous dit si votre document est rangé
  ainsi : ne comptez pas encore sur l'extraction pour cacher une page
  confidentielle. La correction des listes communes est prévue en 0.6.2 ;
  détail dans `SECURITY.md`.
- **app :** un lien `mailto:` qui demande de joindre un fichier du disque
  est refusé, de même que tout paramètre inconnu d'un message ordinaire, et une
  adresse web sans site n'est plus suivie.
- **app :** la fenêtre refuse tout téléchargement. Sous Windows, la page
  n'a plus les fonctions du navigateur par lesquelles un script aurait pu
  lire ou écrire un fichier sans passer par l'application ; restent deux
  boîtes où c'est l'utilisateur qui choisit (`docs/charte.md`).
- **app :** sous Windows, le réseau du navigateur intégré (WebView2) est
  coupé pour la page, WebRTC compris : aucun des chemins essayés ne sort.
  Un script glissé dans la page, ce qu'un PDF ne peut pas faire, pourrait
  encore viser un partage réseau par les commandes de l'application.
- **app :** sous Windows, un plantage de WebView2 n'envoie plus de rapport
  à Microsoft. Jusqu'ici chaque plantage provoqué en envoyait un, et la
  copie de mémoire faite à cette occasion pouvait contenir le nom ou un
  bout du texte du document ouvert. Vérifié avec WebView2 159, par un
  réglage que Microsoft ne documente pas.
- **app :** sous Windows, WebView2 ne se connecte plus de lui-même à
  Microsoft. Jusqu'ici, il ouvrait des connexions chiffrées dont on ne
  connaît pas le contenu ; rien ne montrait qu'un document parte. Vérifié avec WebView2 159, sur six lancements dont un
  d'une minute et demie, par des réglages que Microsoft ne documente pas
  (`docs/charte.md`, promesse 2).
- **host :** un module trop gros ou trop complexe est refusé avant d'être
  compilé, là où un petit module piégé pouvait occuper la machine plusieurs
  minutes et des gigaoctets. Le pire module accepté que nous ayons trouvé
  se compile en une vingtaine de secondes, sous Linux. `fyp-host` passe en
  0.4.0 : il refuse des modules qu'il acceptait. Les modules ne sont pas
  encore signés.
- **deps :** `regalloc2` 0.15.4 et `field-offset` 0.3.8 ; `wasmparser`,
  déjà tiré par Wasmtime, devient une dépendance directe de `fyp-host`.
- **build :** les outils qui fabriquent l'interface (esbuild, tsgo) sont
  vérifiés contre une empreinte SHA-256 inscrite dans le dépôt. Un avis de
  `zbus` (RUSTSEC-2026-0724), qu'aucune de nos versions ne compile, est
  ignoré avec sa raison dans `deny.toml`.

### Ajouts

- **cli :** `fyp pages extract`, `fyp pages delete`, `fyp split` et `fyp
  merge --pages` disent sur la sortie d'erreur, une ligne « non repris »
  par famille, ce qu'ils n'ont pas repris du document ; pour un découpage,
  ce qu'aucune partie ne porte.
- **cli :** `fyp run` explique quelle limite dépasse un module refusé.

### Documentation

- `docs/charte.md` et `SECURITY.md` : ce que chaque protection garantit, et
  ce qu'elle ne garantit pas.
- `docs/maquettes/v0.7.0/` et les briefs du prochain visuel ;
  `docs/etude-linux-macos.md`, l'étude de la fenêtre sous Linux et macOS.

### Tests

- `tools/ui_smoke/crash_reports.py` fait planter la vraie fenêtre et
  vérifie qu'aucun rapport ne part ; `own_traffic.py` la relance six fois et
  vérifie qu'aucune connexion ne sort de la machine ; `navigation.py` essaie les liens
  piégés, les téléchargements et les chemins vers le réseau.
- Deux tests du service de rendu n'échouent plus sur une machine chargée.

## [0.6.0] — 24 décembre 2026

Une rampe : la navigation dans la fenêtre (`docs/paliers.md`). La lecture
des signets et des liens par le noyau et la ligne de commande est sortie
en 0.5.1 ; cette version la montre dans la fenêtre, et étend à de
nouveaux chemins la protection contre les fichiers piégés.

### Ajouts

- **app :** un panneau à gauche de la fenêtre montre les signets du
  document, en retrait selon leur niveau ; il est absent quand le document
  n'en a pas, et F6 ou le bouton « Signets » le replie. Un clic sur un
  signet affiche sa page, retrouvée dans l'ordre des pages même déplacée ;
  supprimée, la barre d'état le dit.
- **app :** les liens de la page affichée se cliquent ; un lien interne
  mène à sa page. Une page agrandie se fait glisser aussi depuis un lien.
- **app :** un lien web (`http`, `https`, `mailto`) ne s'ouvre jamais au
  clic : un bandeau montre d'abord le site où il mène, mis à part et en
  ASCII visible seulement, pour qu'un nom déguisé se voie, puis l'adresse
  complète ; seul son bouton l'ouvre, dans le navigateur ou la messagerie
  du système. Une cible qui n'est pas suivie (lancer un programme,
  `javascript:`…) reste visible, grisée, avec sa raison.

### Sécurité

- **app :** la fenêtre ne navigue jamais hors de son interface et n'ouvre
  aucune autre fenêtre. Une adresse web est revérifiée côté Rust, quoi que
  la page demande, puis confiée au système en un seul appel, jamais à un
  interpréteur de commandes (`tauri-plugin-opener`, Windows seulement,
  sans permission pour la page).
- **core :** les chemins que 0.5.1 laissait sans plafond l'ont à leur
  tour : un PDF de quelques kilo-octets ne peut plus épuiser la mémoire
  par ses signets, ses liens, une fusion ou un découpage. Une même
  opération dépense tout ce qu'elle garde sur un seul budget, une limite
  atteinte en chemin vers un signet ou un lien est une erreur plutôt
  qu'une liste raccourcie, et un objet compressé ne pèse pas plus de
  256 Mio une fois lu.
- **cli, app :** `fyp split` et le découpage de la fenêtre vérifient
  chaque partie, en gardent 1 Gio au plus et reconstruisent les autres à
  l'écriture ; des parties qui pèseraient ensemble bien plus que le
  document ne le justifie sont refusées sans rien écrire. La fusion de la
  fenêtre libère les flux décodés de chaque fichier une fois ses pages
  comptées.
- **build :** trois avis de `zvariant`, `zbus_names` et `zvariant_derive`
  (RUSTSEC-2026-0370, 0371 et 0372), que `tauri-plugin-opener` ne tire que
  sous Linux, où l'application n'en dépend pas, sont ignorés avec leur
  raison dans `deny.toml`.

### Documentation

- `docs/charte.md`, promesse « aucun fichier ne quitte la machine » : la
  fenêtre qui ne navigue plus et le lien web ouvert sur un bouton
  seulement sont en place ; restent deux manques, dont un lien `mailto:`
  qui peut demander de joindre un fichier.
- `SECURITY.md` : la fusion et le découpage sont plafonnés comme le reste,
  dans la fenêtre comme dans la ligne de commande.
- `docs/feuille-de-route.md`, `docs/architecture.md`, `app/README.md` et
  `README.md` : l'état à 0.6.0.

### Tests

- `tools/ui_smoke/navigation.py` pilote la vraie fenêtre : signets, liens,
  bandeau d'un lien web, adresses refusées, navigation de la fenêtre
  refusée ; la fixture `rotate-odd.pdf` place les liens d'une page tournée
  comme PDFium la dessine.

## [0.5.1] — 24 décembre 2026

Un palier : la dette de la rampe v0.5.0 soldée, le rendu isolé et les
écritures sûres (`docs/paliers.md`). Il contient aussi la lecture des
signets et des liens par le noyau et la ligne de commande, préparation de
la rampe v0.6.0, sans effet dans la fenêtre.

### Ajouts

- **core :** le module `navigation` lit les signets (`outline`) et les
  liens d'une page (`links`), avec leur cible : une page et sa vue, une
  adresse http, https ou mailto, ou le nom de ce qui n'est pas suivi. Les
  destinations nommées sont résolues ; la lecture est tolérante et bornée,
  et n'ouvre jamais rien (ADR 0006).
- **cli :** `fyp outline` et `fyp links` affichent les signets et les
  liens, caractères de contrôle remplacés, sans jamais ouvrir une adresse.

### Corrections

- **app :** PDFium dessine les pages dans un processus à part, le
  travailleur de rendu (ADR 0008) : un plantage, un débordement de pile ou
  un dessin sans fin du moteur ne fait plus tomber la fenêtre ni le
  travail non enregistré. La fenêtre ne fait pas confiance au travailleur :
  chaque longueur annoncée est bornée avant toute allocation, et la
  fenêtre encode elle-même le PNG. Sous Windows, le travailleur meurt avec
  la fenêtre ; sa mémoire est surveillée et il est arrêté au-delà de 1 Gio
  plus trois fois la taille du document. La barre d'état suit l'état du
  rendu après chaque page qui échoue.
- **app :** enregistrer, extraire et découper écrivent chaque fichier en
  entier ou pas du tout, par un fichier temporaire du même dossier qui
  prend ensuite le nom de la cible ; un échec laisse l'ancien fichier
  intact. Un fichier en lecture seule dont Windows a confirmé le
  remplacement est remplacé et reste en lecture seule. Une extraction ou
  un découpage ne remplace jamais le dernier fichier enregistré, ni le
  fichier ouvert, et refuse quand il ne peut pas vérifier qu'il ne s'agit
  pas de l'un d'eux.
- **app :** un build compilé depuis le dépôt cherche PDFium dans
  `app/pdfium/` avant le dossier de l'exécutable ; un build empaqueté ne
  cherche qu'à côté de lui.
- **cli :** chaque fichier écrit par `fyp` l'est en entier ou pas du
  tout, et un fichier existant n'est remplacé qu'avec `--force`, refusé
  sinon avant tout calcul. Avec `--force`, un fichier en lecture seule est
  remplacé aussi, sous Windows comme sous Unix, et le reste.
- **core :** une page citée deux fois à une extraction, une suppression
  ou une rotation est refusée en la comptant à partir de 1
  (`Error::DuplicatePage`, variante nouvelle : changement cassant pour un
  `match` exhaustif).
- **core :** la reconstruction d'un fichier hostile reste proportionnelle
  à sa taille : chaque objet d'un flux d'objets n'est essayé qu'une fois
  comme catalogue, un flux d'objets est relu sur la tranche que le
  balayage a acceptée, et la recherche d'un mot-clé `stream` reste dans
  son objet. Trois fichiers de 1 à 3 Mo prenaient de 37 s à plus de
  5 minutes.
- **core :** une adresse de lien n'est rendue qu'en ASCII visible, le
  reste encodé en pourcentage (ISO 32000-2, 12.6.4.8) : l'adresse montrée
  est celle qui serait suivie.
- **host :** le bac à sable des modules refuse les propositions
  WebAssembly dont aucun module n'a besoin (GC, appels terminaux, mémoires
  multiples…), et la revalidation refuse une réécriture dont le
  `startxref` manque sa table. `fyp-host` passe en 0.3.0 : il refuse des
  modules qu'il acceptait.

### Sécurité

- **core :** un petit PDF piégé ne peut plus faire arrêter le programme
  faute de mémoire. La table des objets est plafonnée (un million
  d'entrées, plus une par tranche de 4 octets du fichier, pour toute la
  chaîne `/Prev` et `/XRefStm`), les flux d'objets décodés sont gardés dans
  un cache de 512 Mio, et ce qu'une opération garde ou écrit des objets lus
  est compté. Au-delà d'un plafond, l'erreur le nomme.
- **deps :** Wasmtime passe de 48.0.5 à 48.0.10, 48.0.11 puis 48.0.12,
  pour quarante et un avis RustSec, dont quelques-uns atteignaient le bac à
  sable des modules (aucun des trois derniers) ; `cookie` 0.18.3, `url` 2.5.9, `serde_json` 1.0.157 et
  `pin-project-lite` 0.2.19 suivent chacun un avis ou un retrait.
- **build :** `cargo deny` refuse les clients HTTP, TLS et WebSocket dans
  le produit, et clippy les sockets de la bibliothèque standard
  (ADR 0006). L'avis « non maintenu » de chrono, qui n'arrive que par
  pdfium-render, est ignoré avec sa raison.
- **ci :** les avis de sécurité sont vérifiés chaque nuit sur main
  (`advisories.yml`), et plus seulement au push suivant.

### Documentation

- ADR 0008 : le rendu dans un processus à part, son protocole, ses bornes
  et ses mesures.
- `docs/charte.md` : ce qui garantit chaque promesse du projet.
- `docs/paliers.md` : le tag d'un palier nomme exactement la version du
  workspace, comme celui d'une rampe ; `tools/check_version.py` l'exige.
- `docs/feuille-de-route.md`, `docs/architecture.md`, `app/README.md` et
  `README.md` : l'état à 0.5.1.

### Tests

- Des scripts pilotent la vraie fenêtre par son port de débogage et
  restent dans `tools/ui_smoke/` : le travailleur de rendu, l'écriture des
  fichiers, l'extraction et le découpage ; `tools/release_smoke.ps1` lit le
  titre et la version d'un build release.
- La table `tests/fixtures/page-ranges-once.tsv` est lue par la fenêtre
  comme par la ligne de commande ; une cible de fuzz `navigation`.

## [0.5.0] — 3 octobre 2026

Une rampe : les outils de pages complets depuis la fenêtre, à savoir choisir
les pages de chaque fichier fusionné, extraire la sélection et découper le
document (`docs/paliers.md`).

### Ajouts

- **core :** `ops::merge_selected` fusionne une sélection de pages de chaque
  document : toutes, ou une liste d'indices dans l'ordre voulu, où une page
  peut revenir plusieurs fois. Une page laissée de côté est traitée comme
  une page supprimée : un signet qui la visait garde son titre et perd sa
  destination, un lien qui n'a plus de cible disparaît. `ops::merge` garde
  sa signature et confie son travail à `ops::merge_selected`.
- **cli :** `fyp merge` accepte un `--pages` par fichier, dans le même
  ordre, avec la syntaxe de plages des autres commandes (`1,3,5-8`, `8-5`
  à l'envers) et le mot `all` pour un fichier entier. Sans `--pages`, chaque
  fichier donne toutes ses pages, comme avant.
- **app :** `Fusionner…` (Ctrl+M) et `Fusionner ici…` ouvrent un bandeau
  qui demande quelles pages prendre de chaque fichier choisi, toutes si
  l'on ne tape rien, avec la syntaxe de la ligne de commande. Le bandeau
  montre ce que la fusion ajouterait (« 7 pages ajoutées à la fin : 3 de
  « B.pdf », 4 de « C.pdf » ; le document en aura 10. ») et refuse en place,
  sans rien fusionner, un numéro qui n'en est pas un, une page que le
  fichier n'a pas ou une page tapée deux fois. Les pages choisies s'ajoutent
  à la grille, comme avant, et Ctrl+Z les retire.
- **app :** `Extraire la sélection…`, dans le menu contextuel d'une vignette
  ou par Ctrl+E, écrit les pages sélectionnées dans un nouveau fichier, dans
  l'ordre de la grille et avec leurs rotations, sans toucher au document
  affiché ni à son historique. L'extraction refuse d'écrire sur le fichier
  du document ouvert, reconnu même sous d'autres majuscules ou par un détour
  de chemin, et le dit dans un bandeau.
- **app :** `Découper…` (Ctrl+D) partage le document en plusieurs fichiers,
  dans un dossier choisi, toutes les N pages ou avant chaque page
  sélectionnée, d'après l'ordre de la grille. Un bandeau montre ce qui
  serait écrit (« 3 fichiers : 5 + 5 + 2 pages. ») ; aucun fichier existant
  n'est remplacé, et si un seul nom est pris, rien n'est écrit.

### Sécurité

- **deps :** Wasmtime passe de 48.0.2 à 48.0.5, qui corrige cinq avis
  (RUSTSEC-2026-0315, -0316, -0325, -0326 et -0327) ; aucun n'atteignait le
  bac à sable des modules, qui borne leur temps par epoch et non par fuel,
  et compile Wasmtime sans ramasse-miettes, sans exceptions ni modèle de
  composants.

### Documentation

- `docs/architecture.md` : ce qu'une sélection de fusion prend et laisse
  (« Sélection à la fusion »), et l'application telle qu'elle est à 0.5.0.
- `app/README.md` : la fusion par pages, l'extraction et le découpage.
- `docs/feuille-de-route.md` : la rampe v0.5.0 faite, le palier v0.5.1
  détaillé en trois sessions, et un palier pour la lecture par blocs et le
  budget mémoire.

### Tests

- `tests/fixtures/page-ranges.tsv` : 43 listes de pages telles qu'on les
  tape, avec ce que leur lecture doit donner, refus compris mot pour mot.
  La ligne de commande et la fenêtre parcourent toutes deux la table, et la
  lisent de la même façon.
- Chaque opération de la rampe a un test qui écrit son résultat puis le
  relit sans réparation, ni table reconstruite ni `startxref` à
  rechercher : la sélection à la fusion du noyau, `fyp merge --pages`,
  l'extraction, le découpage et la fusion par pages de la fenêtre.

## [0.4.1] — 20 septembre 2026

Un palier : rien de nouveau pour l'utilisateur, la dette soldée
(`docs/paliers.md`).

### Corrections

- **app :** la Content-Security-Policy de la fenêtre part de
  `default-src 'none'`, chaque directive ne nommant que ce dont l'interface
  se sert ; `base-uri` et `form-action`, qui ne retombent pas sur
  `default-src`, valent `'none'`, et `freezePrototype` est activé.
  L'ancienne politique admettait `'unsafe-inline'` pour les styles sans en
  avoir besoin et n'avait pas de `connect-src` : l'IPC de Tauri était refusé
  à chaque lancement et retombait silencieusement sur `postMessage`.
- **app :** la fenêtre ne reçoit que les commandes et les événements que
  l'interface appelle, chacun avec sa raison dans
  `app/permissions/commands.toml`. `core:default` et `dialog:default`
  accordaient des ensembles entiers de permissions dont elle ne se sert pas.
- **app :** en release, le port de débogage que
  `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` ouvrait est fermé, et le menu
  contextuel natif de WebView2 — qui proposait « Actualiser », lequel
  perdait le travail non enregistré, et « Imprimer », qui imprimait
  l'interface — est bloqué par un script d'initialisation. Un build de
  développement garde les deux, pour inspecter et pour piloter les essais.

### Documentation

- `docs/feuille-de-route.md` : la route jusqu'à la 1.0 en petits jalons,
  les critères de sortie, les dettes connues et les décisions ouvertes.
  `docs/architecture.md` et `CLAUDE.md` y renvoient désormais.
- ADR 0007 : le durcissement de la fenêtre WebView, ses décisions, les
  solutions écartées et les limites connues.
- L'état du projet est vrai partout : la version courante, les releases qui
  attachent des fichiers depuis v0.3.4, et les instructions de build — la
  CLI de Tauri n'est requise que pour empaqueter, `python tools/build_ui.py`
  puis `cargo run -p fyp-app` suffisent.
- Les numéros de jalons cités par les ADR 0004 et 0006 sont datés et
  renvoient aux blocs de la feuille de route.

### Tests

- Une fixture de douze pages, `tests/fixtures/mixed12.pdf`, et son
  générateur : A4 portrait et paysage, `/Rotate 90`, Letter et une page de
  300 × 800 points, de quoi voir si les vignettes restent alignées quelle
  que soit la forme de la page. Un test du noyau tient son nombre de pages,
  ses dimensions et ses rotations.

### Build

- `.gitattributes` garde tout fichier de texte en LF, dans le dépôt comme
  dans la copie de travail : Git n'avertit plus « LF will be replaced by
  CRLF » sur les fichiers de `app/`.

## [0.4.0] — 18 septembre 2026

### Ajouts

- **app :** fusion d'autres PDF depuis la fenêtre. `Fusionner…` (Ctrl+M)
  ajoute toutes les pages des fichiers choisis à la suite du document, et
  `Fusionner ici…`, dans le menu contextuel d'une vignette, les insère
  devant la page sélectionnée. Une seule étape d'historique : Ctrl+Z les
  retire, Ctrl+Y les rend. Un fichier qui ne s'ouvre pas, protégé par un
  mot de passe ou illisible, est nommé dans un bandeau et laissé de côté ;
  les autres sont fusionnés sans lui.
- **app :** un build de développement porte « — DEV » à la fin du titre de
  sa fenêtre ; un build empaqueté s'appelle « 4YouPDF », comme avant.

### Corrections

- **ui :** dans la grille des vignettes, le numéro d'une page en paysage,
  tournée ou non, se retrouvait plus haut que ceux de ses voisines. Chaque
  vignette réserve désormais la hauteur d'une page en portrait, la page
  centrée et son numéro en bas, dans la grille comme dans le panneau (F4)
  de la vue d'une page.

### Documentation

- `README.md` et `CONTRIBUTING.md` sont en anglais ; le reste de la
  documentation reste en français.
