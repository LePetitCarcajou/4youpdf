# Backlog technique

Travaux sans effet visible dans l'application : les garde-fous qui font
tenir les décisions des ADR, et la dette de l'outillage et du dépôt.
Consignés à partir du 12 septembre 2026, chacun avec sa date quand elle
diffère, et la date de sa réduction quand une session en a soldé une part.

- [ ] **Tenir les workflows figés et vérifiés** (consigné le 13 septembre
  2026, réduit le 16). Fait le 16 septembre 2026 : actionlint 1.7.12, avec
  shellcheck 0.11.0 pour les scripts `run`, ne signale plus rien sur
  `ci.yml`, `release.yml` et `fuzz.yml`, `.github/actionlint.yaml` écartant
  son seul avis, le `if: false` voulu du job `render-fidelity` ; chaque
  action y est épinglée par SHA de commit, le tag qu'il porte en
  commentaire ; `fuzz.yml` installe cargo-fuzz `=0.13.2 --locked`. Reste :
  - aucun job ne lance actionlint : la vérification ne tient que tant
    qu'on la refait à la main avant de toucher un workflow ;
  - la mise à jour des épinglages. Dependabot (`github-actions`) suit un
    SHA accompagné de son tag en commentaire, mais ses commits ne portent
    pas le `Signed-off-by` que le job `dco` exige de chaque commit d'une
    pull request : l'exempter dans le job, ou signer ses commits à la main,
    est à trancher avant de l'activer ; `dtolnay/rust-toolchain`, sans tag
    de version, se remonte à la main dans tous les cas. Les commits
    épinglés d'`actions/checkout` (v4.4.0), `actions/upload-artifact`
    (v4.6.2), `actions/download-artifact` (v4.3.0) et
    `softprops/action-gh-release` (v2.6.2) déclarent encore Node 20, dont
    GitHub organise la fin ; `actions/checkout` v6.1.0 et
    `actions/upload-artifact` v6.0.0 sont passés à Node 24,
    `actions/download-artifact` v6.0.0 pas encore.
- [ ] **Le job `build` de `release.yml` compile `fyp` pour trois plateformes
  sans rien en attacher à la Release** (consigné le 16 septembre 2026, en
  réparant `release.yml`). Ses trois artefacts `fyp-<cible>` ne vivent que
  dans l'exécution, 90 jours, et aucun document ne promet la ligne de
  commande en téléchargement : la Release n'attache que l'installeur et
  l'archive portable de Windows. Décider : attacher `fyp` aux releases, avec
  ses empreintes et son attestation, ou retirer le job, que le job `test` de
  `ci.yml` double déjà comme compilation de `fyp-cli` sur les trois
  systèmes.
- [ ] **Deux vérifications à la main laissées par le palier v0.4.1**
  (consigné le 3 octobre 2026, en condensant le palier v0.4.1 dans
  `docs/feuille-de-route.md`, qui les portait seule depuis le 20 septembre
  2026). Hors du dépôt : installer l'installeur publié de v0.4.0 et
  vérifier son titre et sa version ; annoter la Release v0.3.4 (« les
  fichiers portent 0.3.3 par erreur »). À retirer une fois faites.
- [ ] **Aucun test automatique ne couvre `tools/check_version.py`** (consigné
  le 17 septembre 2026, en ouvrant `version-check` aux tags de palier). La
  règle des rampes et des paliers, les deux lignées de versions et celle des
  MSRV ne sont vérifiées que par le script lancé sur le dépôt réel, où la
  version du workspace est une seule valeur à la fois : les quinze cas de la
  règle des tags ont été passés par un banc jetable, hors dépôt, qui fabrique
  des workspaces à d'autres versions. La CI n'exécute aucun test Python.
  Pistes : un dossier de cas et un job, ou un `--self-test` dans le script.
  Même manque que pour le reste de `tools/`, dont `build_ui.py` que `ci.yml`
  ne lance pas non plus (« Vérifier l'interface dans la CI », plus bas).
- [ ] **Ce que le fuzz n'atteint pas encore** (consigné le 13 septembre 2026
  comme « Étendre le fuzzing au reste du noyau et du contrat », réduit le
  16). Depuis le 16 septembre 2026, `fuzz.yml` lance chaque nuit six cibles
  (`fuzz/README.md`). `document` ouvre des octets arbitraires par
  `Document::open`, amorcée par `tests/fixtures` et `tests/corpus` : tables
  et flux de références croisées, chaîne `/Prev`, object streams,
  reconstruction, `/Encrypt` et fyp-crypto avec le mot de passe vide puis
  celui des fixtures ; elle lit chaque objet, décode chaque flux, parcourt
  l'arbre des pages, appelle `ops::rotate` et `ops::merge`, écrit dans les
  deux styles et relit chaque sortie. `filters` appelle les filtres et les
  prédicteurs seuls, `plugin_api` lit et valide un manifeste et décode les
  deux messages de l'échange, `host_wasi` entre dans la CI ; `parse_object`
  et `quick_info` restent. Ne sont toujours pas atteints, ou pas
  directement :
  - `ops::split`, que la cible n'appelle pas (`extract_pages` et
    `delete_pages` y sont depuis le 27 décembre 2026, session v0.6.1-E, sur
    une page sur deux ; `split` passe par le même chemin qu'elles) ;
  - `fyp-crypto` appelé seul, avec des clés, des sels et des vecteurs
    d'initialisation arbitraires : ses primitives ne tournent que sur les
    dictionnaires `/Encrypt` que le fuzz dérive des amorces ;
  - les règles de `fyp-conformance`, qui n'existent pas ;
  - l'hôte hors des fonctions WASI : découverte des dossiers de modules,
    chargement d'un `module.wasm` hostile, dont la validation est celle de
    Wasmtime.

  Deux limites de l'exécution en CI : ce qu'une nuit trouve n'est pas gardé
  pour la suivante, chaque nuit repartant des seules amorces (un cache par
  `actions/cache`, action à épingler, y remédierait) ; et aucune mesure de
  couverture ne dit quelles lignes les amorces et le fuzz atteignent, le
  prédicteur TIFF sur 16 bits compris, que `filters` peut désormais
  appeler directement (`docs/verification-differentielle.md`).
- [ ] **Le rendu d'une page agrandie passe par un PNG en base64, lourd et
  lent** (consigné le 16 septembre 2026, en posant le zoom de la vue d'une
  page). Mesuré par script sur une page A4 de texte et de lignes, build de
  développement, `render_page` de bout en bout (PDFium, PNG, base64, IPC) :
  0,1 s à 600 pixels de large, 0,4 s à 1400, 2,1 s à 4096, le plafond du
  moteur, où l'URL de données fait 6,9 millions de caractères pour un PNG de
  5,2 Mio, et où le bitmap RGBA de PDFium, 4096 × 5800 pixels, occupe
  95 Mio. Le geste de zoom reste immédiat, l'image affichée étant étirée en
  attendant (`app/README.md`, « Zoom »), mais le rendu net arrive après plus
  de deux secondes au plafond, et `viewer.ts` garde jusqu'à cinq images de
  ce genre, une par page à deux positions de la page affichée, à la plus
  grande largeur demandée, sans mesure de la mémoire réellement occupée.
  Pistes, à mesurer : répondre en octets bruts (`tauri::ipc::Response`)
  plutôt qu'en base64 ; un encodage plus rapide que PNG, ou un bitmap sans
  encodage ; ne garder d'une page quittée que son image de page entière ;
  un rendu par tuiles, qui lèverait aussi le plafond de 4096 pixels
  (`docs/backlog-ui.md`, « Le plafond du zoom vient vite sur un écran
  dense »). La vue ne peut pas abandonner un rendu dont elle ne veut plus :
  `pdfium-render` n'expose pas le rendu progressif de PDFium, et le seul
  moyen d'interrompre un dessin est d'arrêter le processus de rendu, ce que
  la fenêtre ne fait qu'après 30 s, au-delà du plafond de mémoire ou à la
  fermeture (ADR 0008). La vue s'en tient donc à une demande à la fois,
  200 ms après le dernier cran.
  - [ ] **Réduire le coût du transfert des pixels du processus de rendu à
    la fenêtre** (consigné le 4 octobre 2026, session v0.5.1-B, décision
    de Martin). Mesuré en build release (ADR 0008, « Mesures ») : depuis
    que PDFium tourne dans un processus à part, une page de 1400 pixels
    que PDFium dessine en quelques millisecondes coûte de 4 à 7 ms de plus
    qu'en v0.5.0, une vignette un dixième de milliseconde ; une page lente
    rien de mesurable. Hypothèse non vérifiée : la traversée du tuyau par
    les pixels bruts, 11 Mio pour une page A4 à 1400 pixels. C'est sous le
    critère du palier (10 ms au plus) et bien moins que le PNG puis le
    base64 de l'entrée ci-dessus. Pistes, à profiler d'abord : des
    écritures plus grosses dans le tuyau ; une copie de moins côté
    travailleur (`into_rgba8` puis la trame) ; la lecture directe dans le
    tampon final côté fenêtre ; une mémoire partagée seulement si elle
    vient sans `unsafe` dans notre code ni dépendance que Martin n'a pas
    acceptée.
- [ ] **`CHANGELOG.md` : les versions d'avant 0.4.0, et qui l'écrit**
  (consigné le 13 septembre 2026 comme « Générer `CHANGELOG.md` ou le
  retirer », réduit le 17). Depuis le 17 septembre 2026, le fichier est
  rédigé à la main, en français, une section par version à partir de la
  0.4.0, d'après `git log` depuis le tag précédent ; `release.yml` continue
  de produire les notes de chaque Release par git-cliff (`--latest
  --strip header`), depuis les sujets des commits, sans écrire le fichier.
  Reste : les 17 versions taguées avant, v0.0.1 à v0.3.4, n'ont pas de
  section, et rien ne vérifie qu'une section précède chaque tag.
- [ ] **Corriger le renvoi à la section « Protocole des moteurs » de
  `docs/banc-rendu.md`** (consigné le 14 septembre 2026, en ajoutant le moteur
  hayro). `tools/render_bench/engines.toml`, `tools/render_bench/src/protocol.rs`
  et `tools/render_bench/engines/pdfium/src/main.rs` y renvoient, mais la
  section s'appelle « Les moteurs ».
- [ ] **L'application n'affiche pas les champs de formulaire d'un document
  sans `/AcroForm`** (consigné le 14 septembre 2026, par le banc de fidélité,
  PDFium contre hayro). Les annotations `/Widget` de ces documents ont une
  apparence (`/AP /N`), que PDFium ne dessine pas tel que
  `app/src/render/pdfium.rs` l'appelle : pas d'environnement de formulaire
  sans `/AcroForm`, donc pas de dessin des widgets. Vu sur
  `pdfjs/issue12963.pdf`, page 1 (le nom rempli « СУВОРОВ » manque) et
  `qpdf/annotations-no-acroform-with-p.pdf`, page 1 (textes des deux
  champs) ; hayro les dessine. La norme demande de dessiner l'apparence
  d'une annotation visible (ISO 32000-2, 12.5.5), qu'il y ait un formulaire
  ou non.
- [ ] **Vérifier l'interface dans la CI** (consigné le 14 septembre 2026, en
  ajoutant le panneau de vignettes). `ci.yml` ne lance ni
  `tools/fetch_ui_tools.py` ni `tools/build_ui.py` : la vérification des
  types de `app/ui/` (tsgo) et ses tests QuickJS-ng (`app/ui/tests/`) ne
  tournent sur aucun push ni aucune pull request, et `cargo test --workspace`
  y compile l'application avec la page d'attente qu'écrit `app/build.rs`
  quand `app/dist/` manque. Seul `release.yml` les exécute, sur un tag, par
  `tools/package_app.py`.
- [ ] **Restreindre les droits du processus de rendu, reste de « Isoler le
  rendu dans un processus séparé »** (consigné le 14 septembre 2026,
  décision prise hors session ; réduit le 3 octobre 2026, sessions
  v0.5.1-A puis v0.5.1-B). Fait le 3 octobre 2026 (ADR 0008) : PDFium
  tourne dans un processus à part, `fyp-app --fyp-render-worker`, qui ne
  sait que recevoir des octets et rendre des pixels ; un plantage, une pile
  dépassée ou un dessin de plus de 30 s arrêtent ce processus, pas
  l'application, qui dit que la page n'a pas été rendue et le relance ; la
  fenêtre vérifie chaque réponse et encode elle-même le PNG. C'est la forme
  que demandait la deuxième condition de bascule de `docs/mesure-hayro.md`,
  « un rendu qui ne fait ni tomber ni figer l'application », quel que soit
  le moteur qui tourne dans ce processus. Fait en session B : sous Windows,
  un Job Object « tuer à la fermeture » arrête le travailleur avec la
  fenêtre, même tuée pendant un dessin ; un gardien de la fenêtre lit la
  mémoire du travailleur toutes les 50 ms et l'arrête au-delà de 1 Gio
  plus trois fois la taille du document, sous Windows et sous Linux.
  Reste :
  - **ses droits sont ceux de l'utilisateur** : un défaut de PDFium
    exploité ne donne la main que sur ce processus, mais ce processus peut
    encore lire et écrire les fichiers de l'utilisateur et atteindre celui
    de la fenêtre. Chrome, lui, isole PDFium sous son bac à sable. À faire
    (jeton restreint, niveau d'intégrité bas ou espace de noms selon le
    système) avant d'annoncer un rendu sandboxé, ou sur un rapport de
    vulnérabilité de PDFium exploitable ;
  - **les bouts du canal sont héritables le temps du lancement** : un
    processus enfant lancé au même instant par un autre code (WebView2)
    pourrait en hériter, et une demande échouerait alors au bout du délai
    au lieu d'aussitôt (ADR 0008, « Limites connues ») ;
  - **le travailleur dessine l'image avant de la comparer aux plafonds** :
    une page dont l'image dépasserait 4096 × 8192 pixels est d'abord
    allouée, puis refusée. Le gardien borne ce que cela coûte ; refuser
    d'après les dimensions de la page, avant de dessiner, l'éviterait.
- [ ] **Proposer en amont à `win32job` un plafond
  `JOB_OBJECT_LIMIT_PROCESS_MEMORY`, et l'ajouter comme seconde barrière
  quand il existera** (consigné le 3 octobre 2026, session v0.5.1-B,
  décision de Martin). `win32job` 2.0.3 n'expose pas le plafond de mémoire
  engagée d'un Job (`JOB_OBJECT_LIMIT_PROCESS_MEMORY`), seulement un
  plafond de mémoire physique, qui ne tue pas, et l'appel direct
  demanderait `unsafe`. Le plafond de mémoire du travailleur est donc tenu
  par un gardien de la fenêtre, qui lit toutes les 50 ms : entre deux
  lectures, rien ne retient le travailleur (ADR 0008, « Le gardien de la
  mémoire »). Un plafond posé sur le Job
  refuserait l'allocation elle-même. À faire : une demande de fusion en
  amont (`ExtendedLimitInfo::limit_process_memory`), puis, une fois
  publiée, la limite dans `tie` (`app/src/render.rs`), le gardien restant
  pour le seuil qui suit la taille du document.
- [ ] **Borner la mémoire du processus de rendu sous macOS, avant de livrer
  macOS** (consigné le 3 octobre 2026, session v0.5.1-B, décision de
  Martin). `app/src/render/memory.rs` ne sait lire la mémoire d'un
  processus que sous Windows et sous Linux ; ailleurs le gardien ne lit
  rien et le travailleur n'a pas de plafond. `RLIMIT_AS` n'est pas
  appliqué par macOS ; pistes : `proc_pid_rusage` ou `ps -o rss=`, sans
  `unsafe` dans notre code.
- [ ] **Sous Linux, attacher le processus de rendu à la fenêtre, avant de
  livrer l'application sous Linux (bloc E)** (consigné le 3 octobre 2026,
  session v0.5.1-B, décision de Martin). Sous Linux, un travailleur dont la
  fenêtre meurt (plantage, tuée) ne s'arrête qu'en lisant la fin de son
  entrée standard, donc après le dessin en cours, sans borne de temps : la
  fenêtre n'est plus là pour appliquer le délai de 30 s ni le plafond de
  mémoire. Sous Windows, le Job Object l'arrête aussitôt (ADR 0008). À
  faire : `PR_SET_PDEATHSIG`, ou un équivalent, sans `unsafe` dans notre
  code.
- [ ] **Vérifier le gardien de la mémoire sous Linux avec PDFium, avant de
  livrer Linux** (consigné le 3 octobre 2026, session v0.5.1-B). Sous
  Linux, la CI exécute la lecture de `/proc/<pid>/status` sur un vrai
  travailleur sans PDFium et les tests du gardien contre de faux
  travailleurs ; le test qui fait dépasser le plafond à PDFium
  (`a_worker_over_its_ceiling_is_stopped_and_the_next_page_is_drawn`) n'y
  tourne pas, PDFium n'y étant pas téléchargé, et la session n'a été menée
  que sous Windows. Le pic de mémoire d'une page A4 à 4096 pixels n'a pas
  été mesuré sous Linux, où ce qui est compté (`RssAnon` + `VmSwap`) n'est
  pas la mémoire engagée de Windows.
- [ ] **Un `FYP_PDFIUM_DIR` vide fait chercher PDFium dans le dossier
  courant** (consigné le 3 octobre 2026, session v0.5.1-B, à la lecture du
  code ; non reproduit). `library_candidates` (`app/src/render.rs`) prend
  la variable telle quelle : vide, elle donne un chemin relatif, donc
  `pdfium.dll` dans le dossier courant. Depuis la session B, seul un build
  compilé depuis le dépôt lit cette variable ; un paquet l'ignore. À
  faire : ignorer une valeur vide ou relative.
- [ ] **Durcir le chargeur de DLL du processus de rendu sous Windows**
  (consigné le 3 octobre 2026, session v0.5.1-B, hors périmètre du brief).
  `pdfium.dll` est chargée par son chemin complet, mais les bibliothèques
  dont elle dépend sont cherchées par Windows dans l'ordre par défaut, qui
  commence par le dossier de l'exécutable. `SetDefaultDllDirectories`
  (`LOAD_LIBRARY_SEARCH_SYSTEM32`) restreindrait cette recherche ; l'appel
  demande `unsafe`, ou une crate qui le fait pour nous. À décider avec la
  restriction des droits du travailleur.
- [ ] **Neutraliser la surcharge de WebView2 par le registre et les autres
  variables `WEBVIEW2_*`, reste de « garder les outils de développement
  coupés en release »** (consigné le 14 septembre 2026, réduit le
  19 septembre 2026). Fait le
  19 septembre 2026 : un test de `app/src/main.rs` garde la fonctionnalité
  Cargo `devtools` de `tauri` hors de `app/Cargo.toml` et `open_devtools`
  hors de `main.rs`, `render.rs`, `session.rs` et, depuis l'ADR 0008,
  `lib.rs` et les fichiers de `render/` ; en release seulement,
  `main()` retire `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` de son
  environnement avant que WebView2 ne démarre : le port de débogage que
  cette variable ouvrait sur `target/release/fyp-app.exe` est fermé, mesuré
  avant et après. Reste, non neutralisé : le registre
  (`Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments`,
  sous `HKLM` puis `HKCU`, valeur nommée d'après l'AppId : AUMID, puis nom
  de l'exécutable, puis `*`), dont WebView2 ajoute les arguments à ceux de
  l'application ; `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`, qui charge un runtime
  depuis un dossier arbitraire ; `WEBVIEW2_USER_DATA_FOLDER`, qui déplace le
  profil et écraserait le dossier `data` d'une copie portable. À traiter pour
  une distribution signée, ou sur un rapport de vulnérabilité qui les vise.
- [ ] **Décider si `tauri` garde sa fonctionnalité Cargo par défaut
  `dynamic-acl`** (consigné le 19 septembre 2026, en durcissant la WebView).
  Elle permet d'ajouter des capabilities à l'exécution, sans usage ici.
- [ ] **Faire tenir la règle des couleurs par l'outillage** (consigné le
  15 septembre 2026, en posant la palette ambre). `docs/couleurs.md`
  n'admet de valeur de couleur que dans le premier bloc `:root` de
  `app/ui/styles.css`, et de couleur brute que dans le bloc des rôles, mais
  rien ne le vérifie : la session l'a contrôlé par un script jetable. Un
  contrôle dans `tools/build_ui.py` refuserait, hors de ces blocs, un code
  hexadécimal, une fonction de couleur (`rgb()`, `hsl()`…), un nom de
  couleur ou le `var()` d'une couleur brute, ainsi qu'un `var()` qui ne
  nomme rien. Il n'agirait sur les pushes qu'une fois `build_ui.py` lancé
  par `ci.yml` (« Vérifier l'interface dans la CI », plus haut).
- [ ] **Accorder la date du relevé de corpus entre le README et
  `docs/architecture.md`** (consigné le 17 septembre 2026, en traduisant le
  README et `CONTRIBUTING.md` en anglais). Les deux annoncent les mêmes
  chiffres, 4 529 fichiers, 4 472 round-trips, 44 refus et 13 échecs, mais
  le README les date du 13 septembre 2026 et `docs/architecture.md` du 12 :
  l'une des deux dates est fausse, et rien ne les tient ensemble. À trancher
  en relançant le parcours du corpus, qui redonnera la date et vérifiera du
  même coup que les chiffres tiennent toujours.
- [ ] **Les commentaires du code nomment encore les « jalons » de la
  première feuille de route** (consigné le 20 septembre 2026, en rendant la
  documentation vraie). `crates/fyp-core/src/ops.rs` (« Page operations
  (milestone 0.2) ») et `app/src/main.rs` (« desktop application
  (milestone 0.3, first step) ») portent des numéros que
  `docs/feuille-de-route.md` ne connaît pas ; `parser.rs` et `writer.rs`
  parlent d'un « next milestone » et d'un « a later milestone » sans numéro.
  `crates/fyp-cli/src/main.rs` en porte deux de plus (« Milestone 0.1
  commands », « Milestone 0.2 »), relevés le 20 septembre 2026 en ajoutant
  la sélection de pages à la fusion ; la session a laissé cette ligne
  intacte, sa règle de périmètre interdisant la correction de passage.
  La session de documentation ne touchait pas au code de production.
  `docs/architecture.md`, « Feuille de route », garde la clé de lecture de
  ces numéros : à reprendre quand l'un de ces fichiers sera modifié pour
  autre chose.
- [ ] **La lecture par blocs et le budget mémoire de l'ADR 0004**
  (consigné le 20 septembre 2026 comme « … n'ont ni jalon ni bloc », en
  datant les numéros de jalons des ADR ; réduit le 3 octobre 2026). L'ADR
  0004 les voulait avant le jalon 0.3 ; l'application est sortie sans,
  chaque document ouvert gardant son fichier entier en mémoire, deux fois
  avec PDFium (`docs/architecture.md`, « Application desktop »), et l'ADR
  0005 y adosse la reprise du rendu. Depuis la clôture de la rampe v0.5.0,
  ils ont un palier à eux, « Palier mémoire » au § 6 de
  `docs/feuille-de-route.md`, après le bloc A et avant tout travail sur
  plusieurs documents ouverts. Reste à le découper en sessions quand il
  entrera dans l'horizon détaillé.
- [ ] **Deux commits de la rampe v0.4.0 ont un sujet en français**
  (consigné le 20 septembre 2026, en rendant la documentation vraie).
  `acaca26` (« feat(app): suffixer le titre de la fenêtre… ») et `ec7a290`
  (« fix(ui): aligner le numéro des vignettes… »), alors que `CLAUDE.md` et
  `CONTRIBUTING.md` demandent l'anglais pour le code et les commits ;
  git-cliff les reprend tels quels dans les notes de la Release v0.4.0, où
  ils voisinent avec des sujets anglais. Rien ne le vérifie dans la CI.
- [x] **Un champ de formulaire dont la page part reste dans `/Fields`**
  (consigné le 20 septembre 2026, fermé le 27 décembre 2026, session
  v0.6.1-E). Ce n'était pas du poids mort : le champ gardait sa valeur.
  Une copie partielle retire désormais le champ qui n'a plus de case sur
  une page gardée (`ops/partial.rs`, `docs/architecture.md`, « Copie
  partielle »).
- [ ] **Une page qu'une fusion prend deux fois partage ses annotations**
  (consigné le 20 septembre 2026, en ajoutant la sélection de pages à la
  fusion). `ops::merge_selected` écrit un objet page par occurrence mais
  partage tout ce que la page référence : c'est ce qu'il faut pour le flux
  de contenu et les ressources, c'est discutable pour `/Annots`, une
  annotation appartenant à une seule page (ISO 32000-2, 12.5.2), et le
  `/P` des annotations partagées désigne la dernière copie. qpdf fait la
  même copie superficielle pour `--pages a.pdf 1,1`. À reprendre si un
  lecteur s'en plaint, ou avant les annotations de balisage (bloc B) :
  il faudrait copier en profondeur les annotations d'une occurrence
  répétée.
- [ ] **Deux liens physiques vers le fichier ouvert** (consigné le
  23 septembre 2026, en empêchant l'extraction de le remplacer).
  L'extraction refuse le fichier du document ouvert en comparant les chemins
  rendus canoniques (`fs::canonicalize`), ce qui reconnaît d'autres
  majuscules, un détour par `dossier\..` ou un lien symbolique ; deux liens
  physiques (`mklink /H`) vers un même fichier restent deux chemins : le
  document ouvert par l'un, une extraction vers l'autre remplacerait son
  contenu. Il faudrait l'identité du fichier (volume et index de fichier),
  que la bibliothèque standard ne donne qu'en instable
  (`MetadataExt::volume_serial_number`, `file_index`, fonctionnalité
  `windows_by_handle`), ou une crate comme `same-file`, dépendance nouvelle.
  Cas rare : à reprendre quand ces fonctions seront stables.
- [ ] **Deux modules de l'interface sont commentés en français** (consigné
  le 23 septembre 2026, en choisissant les pages de chaque fichier
  fusionné). Les en-têtes de `app/ui/src/extract.ts` et
  `app/ui/src/split.ts` (rampe v0.5.0, session B) sont en français, alors
  que `CLAUDE.md` veut les commentaires en anglais ; le reste de ces deux
  fichiers l'est.
- [ ] **Compiler un module dans un processus à part** (consigné le
  27 décembre 2026, session v0.6.1-A). Les plafonds de forme de
  `crates/fyp-host/src/shape.rs` bornent les modules hostiles mesurés à
  20 s et 400 Mio, mais ne prouvent rien d'une forme que personne n'a
  essayée. La seule borne complète est un processus qu'on peut tuer, avec un
  plafond de mémoire du système (ADR 0003, « Limites connues »). À
  trancher dans un ADR, comme le rendu (ADR 0008) : quel exécutable, quel
  protocole ; pas de cache de l'artefact, `Module::deserialize` étant
  `unsafe`. Question à Martin pour la 1.0.
- [ ] **`wasmparser` est épinglé à deux endroits à la version exacte que
  tire Wasmtime** (consigné le 27 décembre 2026, session v0.6.1-A) :
  `crates/fyp-host/Cargo.toml` et `tools/bench_host/Cargo.toml`
  (`=0.254.2`, Wasmtime 48.0.12). Un correctif de Wasmtime qui en demande
  une autre ne se résout pas, ou fait échouer la compilation de l'hôte, tant
  que les deux ne suivent pas. C'est voulu : l'hôte et Wasmtime doivent lire
  un module de la même façon.
- [ ] **Le parcours de forme d'un module n'est pas fuzzé** (consigné le
  27 décembre 2026, session v0.6.1-A, par le relecteur). `shape::check` lit
  des octets que personne n'a encore validés ; ses tests coupent un module
  partout et changent chacun de ses octets, sans plus. Une cible de `fuzz/`
  sur `shape::check`, avec le module de fusion pour graine.
- [ ] **Remesurer les plafonds de forme à chaque changement de Wasmtime**
  ou de `regalloc2` (consigné le 27 décembre 2026, session v0.6.1-A ; réduit
  à la clôture du palier v0.6.1). Référence, `bench_host compile worst` :
  19 s sous Linux dans le cloud, 13,6 s et 202 Mio sur le PC de Martin.
  Le `Cargo.lock` du banc n'est pas suivi par Git : lancer d'abord
  `cargo update` dans `tools/bench_host`, sans quoi il mesure les versions
  d'avant.
- [ ] **Les plafonds de forme refusent des modules réels** (consigné le
  27 décembre 2026, session v0.6.1-A, par le relecteur). PDFium (une
  fonction de 308 Kio), MuPDF (9,9 Mio) et un décodeur AVIF sont refusés ;
  resvg ne passe qu'à 5 % près. À reprendre quand la compilation aura son
  processus à part, qui permettrait de relever les plafonds.
- [ ] **Un test de compilation dépend de l'horloge** (consigné le
  27 décembre 2026, session v0.6.1-A, par le relecteur).
  `additions_between_branches_are_compiled_at_once` demande moins de 4 s en
  release et 15 s en debug, là où il en prend une fraction ; une machine de
  CI très chargée pourrait le faire échouer à tort.
- [ ] **Un `fyp` ou une fenêtre tués pendant une écriture laissent leur
  fichier temporaire** (consigné le 6 décembre 2026, session v0.5.1-C1,
  par le testeur, D6 ; étendu à la fenêtre le 15 décembre 2026, session
  v0.5.1-C2, testeur, D4). Le fichier visé garde ses octets, mais
  `.<nom>.<processus>-<n>.fyp-tmp` (caché sous Unix seulement) reste à
  côté et rien ne le supprime jamais : 1,5 Go dans l'essai de la fenêtre.
  Un dossier où l'on peut créer mais pas supprimer (ACL) le garde même
  après un échec propre. Inévitable au moment où le processus meurt ; on
  pourrait nettoyer les restes des processus morts au passage suivant
  dans le même dossier. `app/README.md` le dit.
- [ ] **`fyp … --force` ne garde ni le propriétaire ni les liens
  physiques du fichier remplacé** (consigné le 6 décembre 2026, session
  v0.5.1-C1, par le testeur, tour 1 ; réduit le 10 décembre 2026). Le
  nouveau fichier reprend les droits de l'ancien (sauf setuid, setgid et
  sticky), pas son propriétaire, et un autre lien physique vers l'ancien
  garde l'ancien contenu. Que `--force` remplace aussi un fichier en
  lecture seule est décidé (Martin, 10 décembre 2026 : forcer, c'est
  remplacer) et dit dans l'aide de l'option ; vrai sous Unix, et sous
  Windows depuis la clôture du palier v0.5.1.
- [ ] **Le test des propositions WebAssembly désactivées ne prouve pas
  le retrait de `GC_TYPES`** (consigné le 6 décembre 2026, relecture de la
  session v0.5.1-C1). Retirer `.difference(WasmFeatures::GC_TYPES)` de
  `ALLOWED_PROPOSALS` (`crates/fyp-host/src/sandbox.rs`) ne fait échouer
  aucun test : `externref` reste refusé par le Wasmtime compilé sans `gc`.
  Dix des vingt-deux cas de
  `modules_using_a_disabled_proposal_are_refused_at_load` sont refusés même
  sans la ligne `config.wasm_features(…)` : ils protègent contre une
  régression future de Wasmtime, ils ne prouvent pas la configuration
  actuelle. Piste : un test qui compare les fonctions validées par le
  moteur à `ALLOWED_PROPOSALS`.
- [ ] **`fyp-host` demande toujours `wasmtime = "48.0.2"`** (consigné le
  3 octobre 2026, en montant Wasmtime à 48.0.5 pour cinq avis RustSec).
  Seul `Cargo.lock` écarte les versions touchées : `cargo update -p
  wasmtime --precise 48.0.2` reviendrait en arrière sans erreur de Cargo
  (`cargo deny` le verrait). Monter l'exigence de
  `crates/fyp-host/Cargo.toml` à `48.0.5` ferait porter la décision par le
  manifeste.
- [ ] **L'en-tête du CHANGELOG dit ses groupes ceux de git-cliff**
  (consigné le 3 octobre 2026, à la clôture de la rampe v0.5.0). « les
  groupes ci-dessous sont les siens » (`CHANGELOG.md`, en-tête), mais
  « Tests » (depuis 0.4.1) et « Sécurité » (0.5.0) ne sont pas des groupes
  de `cliff.toml` : les notes de la Release v0.5.0 rangeront
  `fix(deps): update wasmtime…` sous « Corrections ». Ajouter un groupe
  `Sécurité` à `cliff.toml` (par exemple sur `^fix\(deps\)`) ou
  reformuler l'en-tête.
- [ ] **La recherche d'une ligne de commentaire coûte jusqu'à 1 024 octets
  par candidat de la reconstruction, hors budget** (consigné le 3 octobre
  2026, session v0.5.1-recover). `recover::on_comment_line` relit
  `COMMENT_LOOKBACK` octets avant chaque en-tête `n g obj`, sans débit du
  budget du scan. Le coût reste linéaire, mais sa constante dépend de la
  période des en-têtes : 63,2 fois la taille sur `1 0 obj << endobj `
  répété (18 octets), 65,2 fois sur le fichier valide `1 0 obj 1 endobj `
  répété, 116,8 fois sur `%1 0 obj ` répété, mesurés à 3 Mo avec le
  compteur `EXAMINED`. La borne `LINEAR` de 64 du test
  `hostile_megabytes_fail_fast` ne tient donc que pour des motifs dont la
  période dépasse 17 octets environ : le motif du test n'y passe qu'avec
  1,3 % de marge, et le même objet vide écrit plus serré la dépasse
  (`1 0 obj <<endobj ` 66,4, `1 0 obj<<endobj ` 70,1, `1 0 obj endobj `
  74,2, mesures du testeur). Arrêter la marche arrière au premier saut de
  ligne ou au premier `%`, mémoriser le début de la ligne courante d'un
  candidat au suivant, ou débiter ce parcours du budget ; puis ajouter ces
  écritures au test.
- [ ] **La recherche du catalogue relit jusqu'à trois fois les données
  décodées d'un object stream** (consigné le 3 octobre 2026, session
  v0.5.1-recover, testeur D2 ; réduit le 24 décembre 2026, session
  securite-bombes, puis le 1er janvier 2027, session
  budget-de-decodage : le
  décodage des object streams d'un fichier reconstruit a maintenant un
  budget). Recherche de `/Catalog`, analyses sur les coupes, relecture
  entière : 0,77 s au lieu de 0,49 s sur un flux décodé à 200 Mio. Borné par
  le même budget.
- [ ] **La reconstruction ne reconnaît pas un catalogue rangé dans un
  object stream quand un autre objet y est déclaré dans ses octets et
  qu'un objet listé avant lui dans l'en-tête ne se parse pas non plus sur
  sa coupe** (consigné le 3 octobre 2026, session v0.5.1-recover, testeur
  D7). Ce dernier prend la seule relecture entière du flux
  (`recover::is_catalog_at`, `whole_data_left`), et un fichier sans
  trailer utilisable perd son `/Root` ; avant cette session, le catalogue
  était reconnu. Reproduction : en-tête `2 0 1 2 3 7` sur
  `] << /Type /Catalog /Pages 2 0 R >>`. Ce sont des offsets qui se
  chevauchent, contraires à ISO 32000-2, 7.5.7, et aucun fichier du corpus
  n'est concerné. Correction et test décrits par le testeur
  (`docs/sessions/v0.5.1-recover-tests.md`, tour 2, D7 et U16) : relire
  chaque objet qui échoue sur sa coupe, sur des plages disjointes bornées
  par `Parser::pos()` ; elle suppose que `pos()` après une erreur ne
  recule jamais sous ce que le lexeur a lu, ce qui reste à établir par
  une lecture du lexeur. Test :
  `catalog_cut_after_another_object_that_does_not_parse`.
- [ ] **`fyp info … | head` panique quand le tube se ferme avant la fin de
  la sortie** (consigné le 3 octobre 2026, session v0.5.1-recover,
  testeur). `println!` sur un tube fermé : « failed printing to stdout »
  (os error 232). Écrire par `writeln!` sur `stdout().lock()` et traiter
  `BrokenPipe` comme une fin normale.
- [ ] **`docs/architecture.md` dit le budget du scan « huit fois la taille
  du fichier » sans son plancher de 1 Mio** (consigné le 3 octobre 2026,
  session v0.5.1-recover, relecture). `BUDGET_FLOOR` dans `recover.rs` ;
  `docs/diagrams.md`, ligne 110, parle aussi d'un budget « linéaire en la
  taille du fichier ».
- [ ] **Le banc cite encore `app/src/render.rs` comme le code qu'il
  mesure** (consigné le 3 octobre 2026, session v0.5.1-A).
  `tools/render_bench/engines.toml`, ligne 13 (la description du moteur
  PDFium, reprise par le rapport du banc), le commentaire de
  `tools/render_bench/src/pageset.rs`, ligne 17, celui de tête de
  `tools/render_bench/engines/hayro/src/render.rs`, ligne 3, et celui des
  membres de l'espace de travail, `Cargo.toml`, ligne 13 (« the PDFium
  engine compiles app/src/render.rs »). Depuis l'ADR 0008, le moteur
  compile `app/src/render/pdfium.rs` et `app/src/render/png.rs` ; la
  session ne touchait au banc que pour qu'il compile et que ses tests
  passent.
- [ ] **Des démarrages ratés lents relancent le travailleur sans fin**
  (consigné le 3 octobre 2026, session v0.5.1-A, testeur D3). Une poignée
  de main muette coûte 10 s : six relances par minute au plus, sous la
  limite de huit par 60 s (`Limits::default()`, `app/src/render.rs`), et
  les chutes par page ne s'appliquent pas à la poignée de main. Chaque
  vignette d'un grand document lance alors un processus et attend 10 s, le
  rendu restant « disponible ». Piste : compter aussi les échecs de
  démarrage consécutifs, quel que soit leur rythme (trois de suite coupent
  le rendu). Test :
  `handshakes_that_keep_failing_turn_rendering_off_whatever_their_pace`.
- [ ] **Rien ne vérifie `Stdio::null()` ni `CREATE_NO_WINDOW` au lancement
  du travailleur** (consigné le 3 octobre 2026, session v0.5.1-A, testeur
  R2). `Executable::launch`, `app/src/render.rs`. La mutation « sortie
  d'erreur héritée » survit à tous les tests ; seule une sonde release du
  testeur a montré qu'aucune fenêtre n'apparaît. Piste : un script de
  `tools/ui_smoke/` qui énumère les fenêtres du travailleur, en dev et en
  release.
- [ ] **Tester le délai d'une demande contre un vrai dessin sans fin de
  PDFium** (consigné le 3 octobre 2026, session v0.5.1-A, testeur). Le
  délai n'est testé qu'avec de faux travailleurs
  (`a_silent_worker_is_killed_when_the_delay_is_over`). Fixture proposée :
  `tests/fixtures/render-endless-forms.pdf` (formulaires imbriqués, 10⁶
  remplissages, 3,4 Kio ; aujourd'hui `target/agents/v0.5.1-A/endless6.pdf`,
  que `endless.py`, à côté, fabrique). Test :
  `an_endless_drawing_is_stopped_at_the_delay_and_refused_after_two` dans
  `app/tests/render_worker.rs`. Depuis la session v0.5.1-B, ce fichier
  fabrique une page du même genre (`endless_page`, un formulaire de mille
  courbes dessiné mille fois) pour « la fenêtre tuée pendant un dessin ne
  laisse aucun travailleur » : elle peut servir à ce test sans fixture.
- [ ] **Une inondation de réponses non demandées coûte à la fenêtre trois
  images, pas une** (consigné le 3 octobre 2026, session v0.5.1-A, testeur
  R1). Environ 400 Mio au pic : une image dans la file d'une place, une en
  lecture, plus la croissance du tampon de `read_payload`
  (`app/src/render/protocol.rs`). C'est borné, et l'ADR 0008 le dit dans
  ses limites connues. Piste : ne lire la réponse suivante qu'une fois la
  précédente consommée.
- [ ] **Les chutes d'une page repartent de zéro à chaque rotation ou
  fusion** (consigné le 3 octobre 2026, session v0.5.1-A, relecture).
  `Strikes::concern` (`app/src/render.rs`) remet le compte à zéro dès que
  l'identifiant change, et une rotation ou une fusion en donne un nouveau.
  Une page qui arrête le moteur le fera donc tomber deux fois de plus après
  chaque réécriture, là où le brief disait « jusqu'à ce qu'un autre
  document soit ouvert ». C'est documenté (ADR 0008, `app/README.md`) et
  borné par la limite de relances. À décider : garder le compte à travers
  les réécritures d'un même document ouvert.
- [ ] **Le scénario du sélecteur natif de `tools/ui_smoke/merge_pages.py`
  échoue parfois** (consigné le 4 octobre 2026, session v0.5.1-B). Une
  exécution sur trois de la session a donné 40/41 : « the native picker:
  pick_merge_files answers each file with its page count » sans réponse
  (`…`) au bout de 20 s ; les deux suivantes, 41/41, sur le même build. Le
  sélecteur est piloté par des messages de fenêtre (`picker`, `choose`) ;
  la session n'a pas touché à ce chemin. Piste : attendre que la boîte de
  dialogue ait pris le nom tapé avant de valider, et dire dans le détail
  du cas laquelle des étapes a manqué.
- [ ] **Une page de groupes de transparence imbriqués dépasse le plafond de
  mémoire au zoom maximal** (consigné le 4 octobre 2026, session v0.5.1-B,
  testeur, O1). Une page de 4,9 Kio faite de 10 groupes de transparence
  imbriqués, chacun avec un masque doux en luminosité, est tuée par le
  gardien à 4096 pixels de large ; 8 niveaux passent à 980 Mio, juste sous
  1 Gio ; à 1400 pixels, 16 niveaux prennent 192 Mio. D'après la mesure,
  environ 80 Mio par niveau à 4096 pixels ; vraisemblablement un bitmap de
  la page par groupe, ce que rien n'a profilé. Un fichier de mise en page
  honnête, avec des effets imbriqués, peut être refusé au
  zoom maximal alors qu'il passe à la taille de la vue. La limite est
  écrite dans l'ADR 0008 (« Limites connues ») ; le seuil est une décision
  de Martin. À décider : un plafond qui suit aussi la largeur demandée, ou
  une page refusée au zoom maximal puis redemandée plus étroite.
  Fabrication : `target/agents/v0.5.1-B/make_groups.py` (testeur, hors du
  dépôt ; à reprendre en fixture si la question est rouverte).
- [ ] **Ce que lit le gardien sous Windows n'est tenu par aucun test**
  (consigné le 4 octobre 2026, session v0.5.1-B, testeur, O3 ; mutation
  B12 survivante). Lire l'ensemble de travail au lieu de la mémoire
  engagée (`app/src/render/memory.rs`) passe tous les tests : le vrai
  travailleur ne peut pas engager de mémoire sans y écrire sur commande, et
  un test demanderait un faux processus natif.
- [x] **Des tests du service de rendu échouent sous charge** (consigné le
  4 octobre 2026, session v0.5.1-B, testeur, O4). Sous 16 processus qui
  tournent à vide, deux tests de la session v0.5.1-A, aux délais courts,
  échouent de temps en temps, sur `390eeec` comme sur l'arbre de la
  session : `a_silent_worker_is_killed_when_the_delay_is_over` et
  `a_first_start_that_fails_is_tried_again_at_the_next_request` (sa
  poignée de main de 300 ms expire avant la raison attendue). Mesures :
  les tests de `render::` alternés 15 fois entre `390eeec` et l'arbre de
  la session, 3 échecs de chaque côté ; 25 passes de la relecture sur
  l'arbre de la session, 4 échecs, dont ces deux tests. Une CI sur deux
  cœurs peut les rencontrer. Piste : des délais qui ne dépendent pas
  de l'ordonnanceur (un faux travailleur qui attend un signal du test).
  Fait le 27 décembre 2026, dans sa propre pull request. Pour
  `a_silent_worker…`, la cause n'était pas un délai : le faux travailleur
  « muet » lisait encore son entrée et sortait de lui-même quand le service
  la fermait, parfois avant d'être tué. Il reste maintenant bloqué jusqu'à
  ce qu'on le tue. Les délais des tests qui en attendent la fin passent à
  2 s. Sous 20 processus à vide : 12 échecs sur 66 passages avant, aucun sur
  138 après ; sans l'appel à `kill`, le test échoue toujours.
- [ ] **Sous Linux, le gardien peut lire le `/proc/<pid>/status` d'un autre
  processus** (consigné le 4 octobre 2026, session v0.5.1-B, relecture, à
  la lecture du code ; non reproduit). Quand le gardien tue un travailleur,
  `Process::kill` l'attend, ce qui libère son PID ; le processus mort reste
  pourtant dans `Watch::process` jusqu'à la demande suivante, et le
  gardien relit `/proc/<pid>/status` toutes les 50 ms. Si le PID est
  réattribué à un gros processus, il repose `passed` et rappelle un `kill`
  sans effet. À faire : ne plus lire la mémoire d'un processus déjà
  attendu (`guard`, `app/src/render.rs`).
- [ ] **Sous Linux, la mémoire que lit le gardien ignore la mémoire
  partagée anonyme** (consigné le 4 octobre 2026, session v0.5.1-B,
  relecture, à la lecture du code). `RssAnon` + `VmSwap`
  (`app/src/render/memory.rs`) ne compte pas `RssShmem` : un travailleur
  compromis qui écrirait dans un `memfd` ou un tmpfs échapperait au
  plafond, que `VmRSS` aurait compté. À décider avant de livrer Linux :
  ajouter `RssShmem`.
- [ ] **Exiger des tests verts avant de fusionner dans `main`** (consigné
  le 3 décembre 2026 comme « Protéger `main` sur GitHub », réduit le
  27 décembre 2026, clôture du palier v0.6.1). Lu ce jour-là par l'API de
  GitHub : une règle protège `main`, qui n'avance que par une pull request
  et refuse l'envoi forcé et la suppression. Reste : aucun job de la CI n'y
  est obligatoire, si bien qu'une pull request rouge peut être fusionnée,
  et la fusion en *squash* n'est pas imposée. Réglages du dépôt, à faire par
  Martin : exiger tous les jobs, sauf le test macOS, parfois annulé faute de
  machine ; n'admettre que le *squash*.
- [ ] **Les notes d'une Release ne reprennent pas `CHANGELOG.md`** (consigné
  le 27 décembre 2026, clôture du palier v0.6.1, relecteur). `release.yml`
  les écrit par git-cliff d'après les sujets des commits : un conseil de
  sécurité n'y figure que si on l'ajoute à la main après la publication.
  Prendre la section de la version dans `CHANGELOG.md`, et refuser le tag si
  elle manque.
- [ ] **Les hooks du dépôt ne tournent pas dans une session cloud**
  (consigné le 10 décembre 2026, fil « Réparer le testeur dans le cloud »).
  Le dossier d'une session cloud est le parent du dépôt et le dépôt n'y est
  pas confirmé de confiance : ni `.claude/settings.json` (garde Git, liste
  `deny`) ni les hooks d'en-tête d'un agent n'y sont appliqués, et Claude
  Code n'y charge pas un agent qui porte des hooks (c'est pourquoi le
  testeur n'apparaissait pas). Constaté : `git symbolic-ref`, refusé par le
  garde, s'exécute. Le testeur n'en dépend plus ; le garde Git, si. D'ici
  là, la protection de `main` (entrée précédente) est la seule barrière
  réelle dans le cloud. Piste : un hook réglé côté environnement cloud, ou
  la confirmation de confiance du dépôt si l'application la propose.
- [ ] **Les sous-agents d'une session cloud peuvent committer** (consigné le
  3 décembre 2026, session pilotage-mobile). Le garde Git permet `git add`,
  `commit` et `push` dans le cloud à toute la session, sous-agents compris ;
  seules leurs consignes interdisent au testeur et au relecteur d'écrire
  dans l'historique. Si l'entrée d'un hook dit un jour quel agent appelle,
  refuser ces commandes aux sous-agents.
- [ ] **Le garde Git ne lit pas `git config` déjà écrit** (consigné le
  3 décembre 2026, session pilotage-mobile, testeur). Il refuse les alias et
  `-c remote.*`, mais un `remote.origin.push` ou un `push.default` que le
  dépôt aurait déjà dans sa configuration n'est pas lu ; il ne compte pas
  dessus, puisqu'un envoi doit nommer sa branche, mais `git branch -f/-D/-m`
  sur une branche hors `claude/…` reste permis.
  Même famille : `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_<n>` et
  `GIT_CONFIG_PARAMETERS` définissent un alias que le hook ne voit pas ; la
  branche courante est lue dans le dossier de la session, pas après un `cd`
  de la ligne (message trompeur, sans effet sur `main` distant). Le refus de
  `GIT_DIR=` avec `commit` se contourne par `export`, `read` ou
  `GIT_DI""R`, avec le même effet ; et `git config core.hooksPath list`
  écrit une clé alors qu'il est lu comme une lecture (testeur, tour 2).
- [ ] **Le garde Git refuse quelques lectures** (consigné le 3 décembre
  2026, session pilotage-mobile, testeur). Par prudence, il refuse
  `git worktree list`, `git stash list`, `git tag --list`, `gh run watch`,
  `gh label list`, `gh api graphql` même en lecture (une mutation peut
  fusionner), `echo git commit …` sans guillemets en local, et le corps d'un
  `cat <<\EOF` (délimiteur échappé) qui contient une apostrophe et le mot
  `git`. À affiner si une session en a besoin.
- [ ] **Voix du bilan parlé : les nasales sont escamotées** (consigné le
  3 décembre 2026, session pilotage-mobile). La voix Piper `fr-siwis-medium`
  de la release `v0.0.2` n'a pas le phonème de nasalisation (U+0303) dans sa
  table : « on », « an » sonnent faux (avertissement « Missing phoneme ») ;
  « un » s'entend « eu » et « cinq » « sèk », d'où les questions du bilan
  nommées par leur rang (« Première question »).
  Les voix plus récentes sont sur Hugging Face, injoignable depuis le
  cloud ; à revoir si un miroir GitHub épinglable existe.
- [ ] **Le bilan parlé épelle une adresse web nue** (consigné le
  3 décembre 2026, session pilotage-mobile, testeur). `for_the_ear`
  (`tools/bilan_vocal.py`) retire la cible d'un lien Markdown, pas une URL
  écrite telle quelle ; `/bilan-vocal` demande de ne pas en écrire. Restes de
  la même relecture : un réseau coupé pendant `tools/fetch_voice.py` ou une
  sortie qui est un dossier finissent en trace Python sans phrase en
  français.
- [ ] **Le garde Git lit `<<` comme un here-document dans l'arithmétique
  sans `$` et les expansions** (consigné le 3 décembre 2026, session
  pilotage-mobile, relecteur). `((x=1<<EOF))`, `for ((i=0; i<<EOF; i++))`
  et `${x:-<<EOF }`, suivis d'une ligne qui lance git puis d'une ligne
  `EOF`, passent. Traiter `((` comme `$((`, et ne pas chercher `<<` dans
  `${…}`.
- [ ] **Le garde Git ne relit pas tous les lanceurs de script** (consigné le
  3 décembre 2026, session pilotage-mobile, relecteur). `script -c '…'`,
  `su -c`, `ssh hôte '…'` ou `python -c` passent : seuls `bash`, `sh`,
  `eval` et `submodule foreach` sont relus. De même, un alias `gh` déjà
  défini (`gh m`) n'est pas lu, et `gh issue create`, `gh gist create`,
  `gh cache delete` passent en local.
- [ ] **Voix du bilan parlé : un modèle tronqué n'est pas re-vérifié, et
  l'archive est lue sans borne** (consigné le 3 décembre 2026, session
  pilotage-mobile, testeur et relecteur). `voice_present`
  (`tools/fetch_voice.py`) ne regarde que le tampon SHA-256 et la présence
  des fichiers, et `urlopen(...).read()` charge toute la réponse avant de
  vérifier l'empreinte.
- [ ] **Les opérations de pages recopient les destinations déjà mortes de
  la source** (consigné le 6 décembre 2026, session v0.6.0-A, fixture
  `dest-missing-page.pdf` ; réduit le 27 décembre 2026, session v0.6.1-E).
  Une copie partielle retire désormais les signets, les destinations
  nommées, les liens par nom et l'`/OpenAction` qui ne mènent à aucune
  page gardée ; un lien dont la destination explicite était déjà morte
  (`/Dest [99 0 R /Fit]`, objet absent ou qui n'est pas une page) y passe
  encore. Reste aussi la copie complète (rotation, fusion entière, extraction de toutes les
  pages) : une destination qui, dans la source, vise un objet absent, un
  objet qui n'est pas une page ou un numéro hors du document (ISO 32000-2,
  12.3.2.2) y passe telle quelle. `crates/fyp-core/tests/ops.rs` écarte
  donc les sources qui en ont.
- [ ] **Le lexer lit un nombre à lettres en retirant les lettres**
  (consigné le 6 décembre 2026, session v0.6.0-A). `1e9`, que la syntaxe
  PDF ne connaît pas (ISO 32000-2, 7.3.3), donne le réel `19` : la lecture
  tolérante de `lexer.rs` ne garde que chiffres, points et signes. Rare,
  mais silencieux : un `/Rect` ou une destination peut changer de valeur.
  Comparer avec ce que font les lecteurs majeurs avant de choisir.
- [x] **`navigation::links` relit l'arbre des pages et l'arbre de noms à
  chaque appel** (consigné le 6 décembre 2026, session v0.6.0-A, complété
  à la relecture). Il faut l'index de chaque page pour résoudre les
  destinations, et l'arbre `/Names /Dests` dès qu'un lien de la page est
  nommé ; lire les liens de toutes les pages coûte donc pages × (pages +
  noms), cas courant d'un document LaTeX/hyperref. Non mesuré : le temps
  de « Les plus lents » du rapport corpus mêle navigation et round-trip ;
  chronométrer `links` à part avant d'ajouter une lecture par lot.
  Mesuré le 15 décembre 2026 (clôture du palier v0.5.1) : `fyp links` sur
  `isartor-6-1-12-t01-fail-a.pdf` (verapdf, 10 000 pages, 4 Mo) prend
  3 min 18 s en release, contre 0,25 s pour `fyp info`, et le test du
  corpus le compte en délai dépassé (60 s), le premier depuis la session
  v0.5.1-recover. Rien de faux, rien ne plante ; la fenêtre de la session
  v0.6.0-B, qui demandera les liens d'une page à la fois, paierait la
  liste des pages à chaque page affichée. Test le jour venu : un document
  synthétique de 10 000 pages dont les liens se lisent sous une borne de
  travail, comme les tests de la reconstruction.
  Mesuré le 24 décembre 2026 (session v0.6.0-B) sur ce même fichier, en
  release : la commande `page_links` de la fenêtre, qui rouvre le document
  à chaque page affichée, prend 62 ms (ouverture 10 ms, liste des pages
  25 ms, liens 27 ms), sous la borne de 100 ms par page du brief ; la vue
  ne la demande qu'une fois par page. 360 ms dans le build de dev.
  Fait le 1er janvier 2027, session lecture-des-pages (v0.6.3) :
  `navigation::LinkReader` lit l'arbre des pages et les noms une fois pour
  toutes les pages de `fyp links` ; la fenêtre les relit à chaque page. Les
  liens de ce fichier se lisent en moins d'une seconde.
- [ ] **Lire la compression Brotli** (consigné le 27 décembre 2026, en
  comparant la norme au projet ; palier v0.7.1). La PDF Association a publié
  en août 2026 une extension de PDF 2.0 qui ajoute le filtre `BrotliDecode`
  (<https://pdfa.org/no-excuses-brotli-compression-advances-pdf/>).
  Essayé le même jour sous Linux, sur une page dont le contenu est
  compressé ainsi :
  - PDFium `chromium/8044`, la version livrée, dessine une page blanche
    sans erreur. `chromium/8230`, du même fournisseur, la dessine, mais
    seulement si on l'active à l'initialisation (`m_BrotliEnabled`) ;
  - `pdfium-render` 0.9.4, employé ici, n'a pas ce réglage ; 0.9.8 l'a, par
    sa fonctionnalité Cargo `pdfium_enable_brotli` ;
  - `filters.rs` refuse le filtre comme inconnu ; `fyp rewrite` recopie le
    flux sans le lire.
  Noyau : `brotli-decompressor` (BSD-3-Clause ou MIT), qui interdit
  `unsafe` dans sa configuration par défaut et que `Cargo.lock` contient
  déjà par d'autres crates. Dépendance nouvelle de `fyp-core`, autorisée
  par Martin le 27 décembre 2026, à reprendre dans le brief ; mêmes plafonds de mémoire que `FlateDecode`,
  fixture, fuzz, MSRV et `wasm32-wasip1` à vérifier. Repasser aussi le banc
  de fidélité avec le nouveau PDFium.
- [ ] **`navigation::links` rend les liens cachés** (consigné le 6 décembre
  2026, session v0.6.0-A, relecteur). Les drapeaux `Hidden` (bit 2) et
  `NoView` (bit 6) de `/F` (ISO 32000-2, 12.5.3) ne sont pas lus, ni
  `/QuadPoints` (12.5.6.5) : un lien qu'aucun lecteur n'affiche serait
  cliquable, et la zone cliquable est le rectangle englobant.
- [ ] **Signets d'un fichier chiffré sans test** (consigné le 6 décembre
  2026, session v0.6.0-A, relecteur). Titres, `/URI` et clés de l'arbre de
  noms passent par le déchiffrement de `Document::get`, mais aucune fixture
  chiffrée n'a de signet ni de lien : ajouter une variante chiffrée de
  `outline.pdf` et son test.
- [ ] **Borne `MAX_NAME_TREE_ENTRIES` sans test** (consigné le 6 décembre
  2026, session v0.6.0-A, relecteur). Seule la borne de profondeur de
  l'arbre de noms est vérifiée (`a_deep_name_tree_is_cut_at_its_depth_cap`) ;
  un arbre à plus d'un million de noms n'est lu par aucun test.
- [ ] **Une action `/A` malformée masque un `/Dest` valide** (consigné le
  6 décembre 2026, session v0.6.0-A, relecteur). `Targets::of`
  (`navigation.rs`) rend `MALFORMED` dès que `/A` existe, même quand ce
  n'est pas un dictionnaire, alors qu'un `/Dest` valide est là ; de même,
  un `/S` indirect est refusé. Revenir à `/Dest` quand `/A` n'est pas un
  dictionnaire d'action lisible.
- [ ] **Les bornes de navigation restent à mesurer sur le corpus**
  (consigné le 6 décembre 2026, session v0.6.0-A, relecteur). Le corpus n'a
  pas pu être téléchargé dans la session (proxy du cloud) : les quatre
  bornes de `navigation.rs` sont des estimations. Lancer
  `tools/fetch_corpus.py` puis `cargo test -p fyp-core --test corpus`,
  relever dans la section « Navigation » de `target/corpus-report.md` les
  maxima et les cibles non suivies par raison (la fréquence de `/SD`, que
  `navigation` ignore sans le dire, n'y est pas comptée : l'ajouter au
  rapport avant de décider s'il faut la suivre), et
  vérifier qu'aucun fichier ne passe en délai dépassé (`TimedOut`) depuis
  que la navigation est lue.
  Mesuré le 15 décembre 2026 (clôture du palier v0.5.1, 4 529 fichiers,
  bornes inchangées) : 4 484 fichiers lus, 3 108 avec des signets, 140
  avec des liens ; au plus 58 signets dans un fichier
  (`pdfjs/freeculture.pdf`, borne 100 000), 4 niveaux d'imbrication
  (`qpdf/xref-compressed-in-compressed.pdf`, borne 64), 32 768 liens dans
  un fichier (`pdfjs/bug1978317.pdf`, sans borne). Cibles non suivies :
  `no target` 14 595, `missing page` 94, `unknown named destination` 89,
  `/GoToE` 39, `/JavaScript` 22, `/Named` 21, `/SetOCGState` 10, les
  autres actions au plus 5 chacune. Un fichier passe en délai dépassé : voir
  « `navigation::links` relit l'arbre des pages et l'arbre de noms à
  chaque appel ».
- [ ] **Dépendances déclarées sans usage** (consigné le 10 décembre 2026,
  fil « Nettoyer le dépôt »). Cargo 1.100 signale que `fyp-conformance`
  déclare `fyp-core` sans l'utiliser, et que la dépendance de workspace
  `fyp-conformance` n'est demandée par aucun crate. Les deux tiennent tant
  que `fyp-conformance` n'a que des types : les retirer, ou les garder et
  le dire dans le manifeste, quand la première règle PDF/A arrivera
  (bloc D). Le diagramme 1 de `docs/diagrams.md` montre déjà la flèche
  `fyp-conformance` → `fyp-core`.
- [ ] **Avis ignorés que `cargo deny` ne rencontre plus** (consigné le
  10 décembre 2026, fil « Nettoyer le dépôt »). En local, cargo-deny
  0.22.3 signale les sept entrées de `advisories.ignore` comme
  `advisory-not-detected` : ses avis « non maintenu » ne visent plus que
  les dépendances directes du workspace. La CI épingle une version
  antérieure de l'action ; au prochain passage de l'action, vérifier
  lesquelles restent utiles et retirer les autres.
- [ ] **Le commentaire de `tauri-plugin-opener` dans `app/Cargo.toml` nomme
  `ShellExecuteW`** (consigné le 24 décembre 2026, clôture de la rampe
  v0.6.0, relecteur). `open` 5.4.5 appelle `ShellExecuteExW`, comme le
  disent `app/README.md`, `docs/architecture.md` et `app/src/links.rs`.
  Corriger le commentaire à la prochaine session `app/`.
- [x] **La page peut ouvrir les sélecteurs de fichiers du navigateur**
  (consigné le 27 décembre 2026, session v0.6.1-C, testeur). Fait le même
  jour, session v0.6.1-F : `BROWSER_ARGUMENTS` (`app/src/main.rs`) coupe
  `FileSystemAccessLocal`, et `navigation.py` vérifie que ces fonctions
  n'existent plus dans la page. `--disable-features=FileSystemAccessAPI`,
  envisagé ici, ne change rien (mesuré).
- [x] **La page peut émettre sur le réseau par WebRTC** (consigné le
  27 décembre 2026, session v0.6.1-F, relecteur, puis mesuré). Fait dans la
  même session : la navigation, un cadre, un formulaire, `preconnect` et
  `prerender` ouvraient aussi une connexion avant d'être refusés ;
  `BROWSER_ARGUMENTS` les ferme tous, `navigation.py` le vérifie. Le testeur
  a essayé 48 autres chemins (WebTransport, DNS, TURN…) : aucun n'aboutit.
  Non essayés : `PresentationRequest`, reconnaissance vocale,
  géolocalisation, candidats `.local`.
- [ ] **Les commandes acceptent un chemin que l'utilisateur n'a pas choisi**
  (consigné le 27 décembre 2026, session v0.6.1-F, testeur).
  `save_document` et `open_document` appelées par un script de la page
  écrivent et lisent `\\127.0.0.1\E$\…` : le document ouvert pourrait partir
  vers un partage réseau. Un PDF ne peut pas le déclencher. Remède possible :
  n'admettre que les chemins rendus par un sélecteur, un dépôt ou la ligne de
  commande (test `a_command_refuses_a_path_the_user_did_not_choose`) ;
  refuser tout `\\…` priverait qui range ses PDF sur un partage. À cadrer par
  un brief.
- [ ] **Les contrôles de navigation de `navigation.py` visent example.org**
  (consigné le 27 décembre 2026, session v0.6.1-F, relecteur).
  `location.href`, le lien, le formulaire et `window.open` : un build
  défectueux sortirait vraiment de la machine. Leur donner une écoute de
  127.0.0.1, comme `check_network`.
- [ ] **Le réseau de la fenêtre n'est coupé que sous Windows** (consigné le
  27 décembre 2026, session v0.6.1-F). `additional_browser_args` est ignoré
  par WKWebView et WebKitGTK : mesurer les mêmes chemins et trouver le remède
  de chaque système avant de livrer la fenêtre sous Linux ou macOS.
- [ ] **Boîtes du navigateur que la page peut encore ouvrir** (consigné le
  27 décembre 2026, session v0.6.1-F, testeur). `window.print()` ouvre
  l'aperçu d'impression, qui propose « Enregistrer au format PDF », et un
  clic de script sur `<input type="file">` la boîte de lecture. L'utilisateur
  choisit toujours, et un PDF ne peut pas les déclencher. Avec le remède,
  vérifier dans `navigation.py` qu'aucune cible `edge://print` n'apparaît.
- [ ] **Deux copies aux arguments WebView2 différents sur le même profil :
  la seconde n'affiche rien** (consigné le 27 décembre 2026, session
  v0.6.1-F). WebView2 refuse un profil déjà ouvert avec d'autres arguments :
  le programme tourne sans fenêtre ni message. Mesuré entre un build d'avant
  et d'après `BROWSER_ARGUMENTS` ; deux copies du même build s'ouvrent.
  Le modèle d'installeur de Tauri demande de fermer l'ancienne
  (`CheckIfAppIsRunning`, lu, non essayé) et une copie portable a son profil.
  Restent, à côté d'une version installée ouverte, un build de
  développement et une copie portable sans dossier `data/` accessible en
  écriture (support en lecture seule, lancement depuis le zip). Au minimum,
  un message comme celui de WebView2 manquant ; il couvrirait aussi une
  fenêtre absente vue deux fois par le testeur après une copie tuée, non
  reproduite en six essais.
- [ ] **La coupure des rapports de plantage tient à un argument non
  documenté** (consigné le 27 décembre 2026, session v0.6.1-G).
  `--edge-webview-disable-crash-reporting=1` (`BROWSER_ARGUMENTS`,
  `app/src/main.rs`) est ce que WebView2 159 donne à son navigateur pour
  `IsCustomCrashReportingEnabled` ; Microsoft peut le renommer, et seul
  `tools/ui_smoke/crash_reports.py`, lancé à la main, le verrait. Demander à
  wry d'exposer le réglage (`webview2-com` a déjà
  `set_is_custom_crash_reporting_enabled`), puis à Tauri de le transmettre ;
  d'ici là, relancer le script à chaque clôture de palier.
- [ ] **Les copies de mémoire d'un plantage restent dans le profil**
  (consigné le 27 décembre 2026, session v0.6.1-G). WebView2 les écrit dans
  `EBWebView\Crashpad\reports`, de 5 à 35 Mo chacune, et l'une d'elles peut
  contenir le nom du fichier ouvert ou un bout de son texte. Elles ne
  partent plus, mais rien ne dit à l'utilisateur qu'elles existent. Celles
  du processus graphique et du navigateur contiennent aussi les variables
  d'environnement, et celles d'une copie portable voyagent avec son dossier
  `data`. WebView2 semble retirer les plus anciennes, règle non établie
  (testeur, relecteur). À étudier : les effacer au démarrage.
- [ ] **WebView2 se connecte à Microsoft dès le deuxième lancement**
  (consigné le 27 décembre 2026, session v0.6.1-G, testeur ; réduit le même
  jour, session v0.6.1-H). La connexion au compte Microsoft
  (`oneauth.dll`), qui l'ouvrait, n'est plus chargée : `BROWSER_ARGUMENTS`
  coupe quatre fonctions, et `tools/ui_smoke/own_traffic.py` ne voit plus de
  connexion avec WebView2 159. Reste : Microsoft ne documente pas ces
  fonctions, et des utilisateurs rapportent que celles qu'il faut couper
  changent selon la version
  (<https://github.com/MicrosoftEdge/WebView2Feedback/issues/5760>, sans
  réponse au 27 décembre 2026). Si `msOneAuthWAM` ou `msForceOneAuthWAM`
  cessait d'agir, les deux autres feraient partir la connexion dès le
  premier lancement (mesuré par le testeur) : les retirer alors, ou quand
  la version 158 n'aura plus cours. Relancer le script à chaque clôture de
  palier ; suivre ce signalement pour un réglage officiel.
- [x] **`crash_reports.py` croit WebView2 sur parole** (consigné le
  27 décembre 2026, session v0.6.1-G, testeur et relecteur). Fait le même
  jour, session v0.6.1-H : il relève aussi les connexions des processus de
  l'application, `crashpad-handler` compris.
- [ ] **`own_traffic.py` n'observe qu'environ une minute et demie** (consigné
  le 27 décembre 2026, session v0.6.1-H, relecteur). Avec la v0.6.0, une
  demande d'Edge est partie environ 60 secondes après le lancement ; une
  demande plus tardive passerait inaperçue. Faire une fois une observation
  longue (30 minutes ou plus) sur un profil déjà utilisé, et en noter la
  durée dans `docs/charte.md`.
- [ ] **La grille de sortie de palier ne cite pas les scripts à relancer**
  (consigné le 27 décembre 2026, session v0.6.1-H, relecteur).
  `own_traffic.py` et `crash_reports.py` vérifient des arguments non
  documentés de WebView2 et doivent être relancés à chaque clôture, mais
  `docs/paliers.md` ne cite aucun script : seuls ce backlog et
  `app/README.md` le disent.
- [ ] **Rien n'avertit quand wry change ses arguments par défaut** (consigné
  le 27 décembre 2026, session v0.6.1-F, relecteur). `BROWSER_ARGUMENTS`
  (`app/src/main.rs`) recopie le `--disable-features` de wry 0.55.1 et son
  test compare la constante à elle-même. Un test qui lit la version de wry
  dans `Cargo.lock` et échoue quand elle change obligerait à comparer.
- [ ] **Limites du contrôle d'un `mailto:`** (consigné le 27 décembre 2026,
  session v0.6.1-C, testeur). `mail_parameters` (`app/src/links.rs`) cherche
  `attach` à chaque niveau de décodage, mais sa liste de paramètres admis ne
  lit que la requête telle qu'écrite : `?subject=x%26insert=C:/x` passe. Une
  messagerie qui décoderait avant de découper, ou qui lirait `+`, `%00`,
  `%0A`, `#` ou `,` comme une séparation (`x%26+attach=`, `a@b.fr,attach=`,
  `a@b.fr#attach=`), verrait un paramètre refusé ailleurs ; aucune n'est
  connue. `a@b.fr&insert=…`, sans `?`, échappe aussi à la liste. À l'inverse, un corps qui
  cite une adresse web portant `?attachment=…`, `html-body=` et `from=` sont
  refusés à tort. Étendre d'un côté refuse plus de courriels ordinaires de
  l'autre : à revoir si un cas réel se présente.
- [ ] **Aucun test Rust ne garde `on_download`** (consigné le 27 décembre
  2026, session v0.6.1-C, relecteur). Seul `tools/ui_smoke/navigation.py`,
  lancé à la main, verrait disparaître le `.on_download(|_, _| false)`
  d'`open_main_window` (`app/src/main.rs`). Un test qui lit la source, comme
  celui qui garde l'absence d'`open_devtools(`, le tiendrait à chaque
  `cargo test`. Complété le même jour (session v0.6.1-F, testeur et
  relecteur) : même trou pour `.additional_browser_args(BROWSER_ARGUMENTS)`,
  que seuls clippy (constante inutilisée) et `navigation.py` verraient
  disparaître.
- [x] **Les scripts de `tools/ui_smoke/` prennent le clavier** (consigné le
  27 décembre 2026, session v0.6.1-C, Martin ; fermé le 2 janvier 2027,
  session v0.7.0-A). Tous lancent l'application par
  `tools/ui_smoke/hidden_desktop.py`, sur un bureau Windows jamais affiché.
- [ ] **L'ouverture d'une adresse sans interpréteur tient à une fonction
  de `open`** (consigné le 24 décembre 2026, session v0.6.0-B, testeur).
  `tauri-plugin-opener` 2.5.3 active `shellexecute-on-windows` d'`open` :
  un seul `ShellExecuteExW`. Sans elle, `open` passe par PowerShell
  `Start-Process`, puis par `explorer.exe <adresse>`, qui relit sa ligne de
  commande ; le test du piège remplace l'appel système par un double et ne
  le voit pas. À vérifier à chaque montée de version, par exemple par un
  contrôle CI : `cargo tree -p fyp-app -e features -i open --target
  x86_64-pc-windows-msvc` doit montrer `shellexecute-on-windows`.
- [ ] **`session.rs` lit `/Rotate` autrement que PDFium** (consigné le
  24 décembre 2026, session v0.6.0-B, testeur). `page_info` ne lit que les
  entiers et ramène `-45` à 270 ; PDFium tronque un réel et compte des
  quarts de tour entiers (`-45` : aucun, `90.0` : un). La taille annoncée
  d'une telle page peut donc différer de l'image rendue ; `links.rs` lit
  déjà comme PDFium (`quarter_turns`, fixture `rotate-odd.pdf`) : partager
  cette lecture.
- [ ] **`merge_pages.launch` peut laisser la fenêtre ouverte** (consigné le
  24 décembre 2026, session v0.6.0-B, testeur). Un `Runtime.evaluate`
  tombe parfois sur `Execution context was destroyed` pendant le
  chargement ; l'exception survient hors du `try/finally` des scripts de
  `tools/ui_smoke/`, l'application garde le port 9333 et le lancement
  suivant échoue. Depuis la session v0.7.0-A (2 janvier 2027), le processus
  est arrêté en cas d'échec, la fenêtre étant désormais invisible. Reste à
  réessayer l'évaluation.
- [ ] **Le contrôle « aucune fenêtre visible » des scripts de
  `tools/ui_smoke/` est partiel** (consigné le 2 janvier 2027, session
  v0.7.0-A, relecteur). `hidden_desktop.visible_windows` ne regarde que le
  processus principal, une fois, au lancement par `merge_pages.launch` : ni
  les processus de WebView2, ni les lancements de `crash_reports.py` et
  d'`own_traffic.py`.
- [ ] **La cible de fuzz `navigation` ne vérifie pas que `Target::Uri` est
  de l'ASCII visible** (consigné le 10 décembre 2026, session v0.6.0-A2,
  relecteur). `fuzz/fuzz_targets/navigation.rs` jette les résultats de
  `outline` et `links` ; ajouter un `assert!` sur chaque `Target::Uri`
  rendu ferait chercher l'invariant de la session v0.6.0-A2 par le fuzz.
- [ ] **Un alias UNC du même disque contourne la protection du fichier
  ouvert et du dernier fichier enregistré** (consigné le 15 décembre 2026,
  session v0.5.1-C2, par le testeur, D2). Une extraction vers
  `\\localhost\C$\…\doc.pdf` quand le document est `C:\…\doc.pdf` est
  écrite : `fs::canonicalize` rend `\\?\UNC\localhost\C$\…` d'un côté et
  `\\?\C:\…` de l'autre, deux chemins canoniques différents. Windows
  demande avant de remplacer, rien n'est donc silencieux. Même famille que
  « Deux liens physiques vers le fichier ouvert », même remède :
  l'identité du fichier (volume et index). Test le jour venu :
  `extracting_never_replaces_the_file_open_through_a_unc_alias`.
- [ ] **Un nom de sortie avec flux de données alternatif laisse un fichier
  vide en disant le contraire** (consigné le 15 décembre 2026, session
  v0.5.1-C2, par le testeur, D3). `fyp pages extract mixed12.pdf 1 -o
  ads.pdf:s` répond « aucun fichier n'a été créé » mais laisse `.ads.pdf`
  (0 octet) : le temporaire `.ads.pdf:s.<pid>-0.fyp-tmp` est compris comme
  un flux d'un fichier `.ads.pdf`, et la suppression n'enlève que le flux.
  Même défaut dans `app/src/output.rs`, mais inaccessible depuis la
  fenêtre (le sélecteur refuse `:`). Piste : refuser sous Windows un nom
  de cible qui contient `:`, dans les deux `output.rs`
  (`a_target_name_with_a_stream_is_refused_and_leaves_nothing`).
- [ ] **Un fichier caché remplacé devient visible, et le temporaire n'est
  pas caché sous Windows** (consigné le 15 décembre 2026, session
  v0.5.1-C2, par le testeur, D5). `settle_replacing`
  (`app/src/output.rs`) ne reporte que la lecture seule ; l'attribut caché
  est perdu, dans la fenêtre comme dans la CLI. Le point initial du
  temporaire ne le cache que sous Unix : la décision 1 de v0.5.1-C
  (« caché par son nom ») ne vaut pas sous Windows. Piste : reporter
  `FILE_ATTRIBUTE_HIDDEN` et le poser sur le temporaire, sans `unsafe`
  ni dépendance si possible (`a_hidden_file_replaced_stays_hidden`).
- [ ] **Sous Windows, un fichier remplacé perd son ACL explicite, et son
  temporaire suit celle du dossier** (consigné le 15 décembre 2026,
  relecture de la session v0.5.1-C2, non vérifié). `open_temporary` et
  `carried_permissions` (`app/src/output.rs`, `crates/fyp-cli/src/output.rs`)
  ne reportent les droits que sous Unix. Sous Windows, le temporaire
  hérite de l'ACL du dossier, et `std::fs::rename` garde la sienne : un
  document restreint à son propriétaire dans un dossier partagé
  deviendrait lisible par les autres comptes, pendant l'écriture puis
  après. Pendant Windows du D3 de C1. Piste : recopier le descripteur de
  sécurité (sans `unsafe` ni dépendance, reste à trouver) ou passer par
  `ReplaceFileW`. Test : `replacing_a_file_keeps_its_explicit_acl`,
  Windows seulement, ACL posée par `icacls`.
- [ ] **Remplacer un fichier en lecture seule change la cible avant le
  renommage** (consigné le 15 décembre 2026, relecture de la session
  v0.5.1-C2). `settle_replacing` (`app/src/output.rs`, et
  `crates/fyp-cli/src/output.rs` depuis la clôture du palier) ôte l'attribut
  lecture seule de l'ancien fichier juste avant le renommage et le remet
  si celui-ci échoue : une fenêtre tuée entre les deux laisse l'ancien
  fichier intact mais accessible en écriture, ce qui contredit à la marge
  « le renommage final est le seul moment où la cible change »
  (`docs/sessions/v0.5.1-C.md`, « Pour le relecteur »). Piste : poser
  `FILE_RENAME_FLAG_IGNORE_READONLY_ATTRIBUTE` quand un renommage le
  permettra sans `unsafe`.
- [ ] **Passer les sélecteurs de fichiers natifs dans le build de
  développement** (consigné le 15 décembre 2026, clôture du palier
  v0.5.1). Les scripts de `tools/ui_smoke/` remplacent `pick_save_file`,
  `pick_folder` et, sauf un scénario de `merge_pages.py`, `pick_merge_files`
  par un enrobage de `window.__TAURI__.core.invoke` : la boîte de dialogue
  de Windows elle-même, sa question avant de remplacer un fichier compris,
  ne se vérifie qu'à la main. Un moyen de les passer (variable
  d'environnement lue par un build de développement seulement, par
  exemple) toucherait au code de production : c'est une décision
  d'architecture, à cadrer par un ADR quand la checklist d'une session ne
  contient plus que des sélecteurs natifs.
- [ ] **Un clic gauche puis un clic droit synthétiques sur une vignette
  ont déplacé une page** (consigné le 15 décembre 2026, clôture du palier
  v0.5.1, une exécution sur quatre). Dans `tools/ui_smoke/extract_split.py`,
  `page.click` puis `page.click(…, button="right")` sur la même vignette,
  puis un clic sur `Extraire la sélection…` du menu contextuel : la page a
  été déposée ailleurs dans la grille, comme si le `pointerup` du clic
  gauche n'avait pas terminé le glisser (`endDrag`, `app/ui/src/main.ts`),
  et le document s'est retrouvé modifié. Le script fait désormais le clic
  droit seul. Non reproduit à la main ; à vérifier : un `pointerup` perdu
  sous CDP seulement, ou un glisser qui peut rester ouvert pour de vrai.
- [ ] **`tools/ui_smoke/extract_split.py` n'extrait ni ne découpe après
  un déplacement ou une suppression** (consigné le 15 décembre 2026,
  clôture du palier v0.5.1, testeur, D3). Le script extrait une sélection
  dans l'ordre d'origine, sans page tournée, et ne découpe qu'après une
  rotation : une extraction qui suivrait l'ordre du fichier plutôt que
  celui de la grille, ou perdrait `/Rotate`, passerait. Le code est juste
  (sondes du testeur : `[("P5",0),("P3",90),("P6",0)]` après un
  déplacement et une rotation ; `[["P5","P1"],["P3","P4"],["P6"]]` après
  un déplacement et une suppression). Ajouter les scénarios « extraction
  after a move and a rotation » et « cut after a move and a deletion ».
- [ ] **Le critère de fin du palier v0.5.1 se rejoue à la main en
  release** (consigné le 15 décembre 2026, clôture du palier v0.5.1,
  testeur, D4). `tools/release_smoke.ps1` ne vérifie que le titre et la
  version. Tuer le travailleur pendant qu'il dessine (le processus
  `fyp-app.exe` lancé avec `--fyp-render-worker`, trouvé par
  `Get-CimInstance Win32_Process`), constater la fenêtre vivante et un
  nouveau travailleur, puis tuer la fenêtre et constater la mort du
  travailleur se scriptent sans port de débogage, avec un PDF lourd
  fabriqué par le script : les ajouter retirerait ces gestes de la
  checklist des paliers suivants.
- [ ] **Le contrôle nocturne des avis peut s'éteindre sans bruit**
  (consigné le 15 décembre 2026, clôture du palier v0.5.1, testeur).
  GitHub désactive un workflow planifié après 60 jours sans activité sur
  le dépôt, et n'envoie l'échec d'une exécution planifiée qu'à la personne
  qui a modifié le cron en dernier : « signalé le jour même »
  (`.github/workflows/advisories.yml`) suppose que Martin regarde l'onglet
  Actions ou reçoit ces courriels. Piste : vérifier à chaque palier que la
  dernière exécution date de moins d'un jour (grille de sortie), ou ouvrir
  une issue en cas d'échec.
- [ ] **Un changement cassant de `fyp-core` voyage dans un patch**
  (consigné le 15 décembre 2026, clôture du palier v0.5.1, relecteur).
  `Error::DuplicatePage` (commit `c6d6adc`, `fix(core)!`) entre en 0.5.1,
  alors que Cargo tient 0.5.0 → 0.5.1 pour compatible : un module qui
  embarque `fyp-core = "0.5"` et fait un `match` exhaustif cesserait de
  compiler sur une simple mise à jour. Sans effet tant que `fyp-core` n'est
  pas publié ; à trancher dans `docs/paliers.md`, « Nommage », avant qu'un
  auteur de module ne dépende de `fyp-core` (`#[non_exhaustive]` sur
  `Error`, ou un palier qui interdit les changements cassants).
- [ ] **`tools/release_smoke.ps1` lit `target/release/fyp-app.exe`, pas le
  `4YouPDF.exe` livré** (consigné le 15 décembre 2026, clôture du palier
  v0.5.1, relecteur). La grille de sortie (`docs/paliers.md`, « Versions
  cohérentes ») nomme les propriétés de `4YouPDF.exe` ; le script vérifie
  l'exécutable d'avant l'empaquetage. Piste : un `-Exe` pointé sur
  l'archive portable dépaquetée par `tools/package_app.py`, ou une étape
  qui la dépaquette.
- [ ] **Des object streams qui ne tiennent pas ensemble dans le cache sont
  décodés de nouveau** (consigné le 24 décembre 2026, session
  securite-bombes, testeur D5). Un fichier de 614 Ko fabriqué pour cela
  occupe une quinzaine de secondes avant l'erreur, contre 0,9 s et plus de
  mémoire avant la session. Borné par `RELOAD_FACTOR` ; l'allocation n'est
  jamais rendue à un `Document` gardé ouvert. Aucun fichier du corpus n'est
  touché. Le 1er janvier 2027, session budget-de-decodage : le travail d'un
  prédicteur compte désormais 16 fois dans cette borne, et ce que les filtres
  lisent a la sienne.
- [x] **Une chaîne `/Prev` dont les sections décodent beaucoup et ne rendent
  aucune ligne n'a pas de borne de temps** (consigné le 24 décembre 2026,
  session securite-bombes ; fermé le 1er janvier 2027, session
  budget-de-decodage).
  `xref::Budget` débite aussi les octets décodés, étage par étage.
- [x] **Le nouveau décodage d'un object stream en échec n'est débité que du
  poids de son erreur** (consigné le 24 décembre 2026, session
  securite-bombes ; fermé le 1er janvier 2027, session
  budget-de-decodage).
  Les octets lus et rendus sont débités, échec compris.
- [ ] **Les plafonds de mémoire refusent quelques fichiers bizarres mais
  lisibles** (consigné le 24 décembre 2026, session securite-bombes,
  testeur D9 et D10). `fyp rewrite` refuse un object stream de plus de 8 Mio
  dont le dernier objet est vide ou non fermé, ou dont un objet est précédé
  de 8 Mio de blancs ; `ops::pages` refuse 50 000 pages sans contenu qui
  héritent d'un `/Resources` direct de 60 polices (884 Ko). Vu seulement sur
  des fichiers fabriqués. Remède pour le second : partager les attributs
  hérités entre les pages, dont le champ `Page::dict` est public.
- [ ] **Les commandes de la fenêtre acceptent n'importe quel chemin venu de la
  page** (consigné le 23 décembre 2026, audit de sécurité). `open_document`,
  `merge_documents`, `save_document` (qui écrit avec `replace = true`) et
  `split_document` prennent un chemin en texte. La CSP rend une injection de
  script très improbable ; si elle arrivait, la page ouvrirait tout PDF
  lisible et remplacerait tout fichier inscriptible. Remède : les commandes
  `pick_*` rendent un jeton, Rust garde la table jeton → chemin, fichiers
  déposés et fichier de la ligne de commande compris. Prévu au palier
  v0.7.1, session A (27 décembre 2026).
- [ ] **Le mot de passe passe par `--password` et reste en clair en mémoire**
  (consigné le 23 décembre 2026, audit de sécurité). `fyp … --password` le
  laisse dans l'historique du shell et la liste des processus : le lire sur
  l'entrée standard ou par une invite. `Session::password` est une `String`
  copiée à chaque rendu, jamais effacée (`zeroize` serait une dépendance
  nouvelle).
- [ ] **L'installeur et l'exécutable Windows ne sont pas signés (Authenticode)**
  (consigné le 23 décembre 2026, audit de sécurité). Sommes SHA-256 et
  attestation de provenance existent, mais SmartScreen avertit et rien ne
  distingue l'installeur d'une copie modifiée sans `gh attestation verify`.
- [x] **La chaîne de filtres d'un flux n'a pas de longueur maximale** (consigné le
  23 décembre 2026, audit de sécurité ; fermé le 1er janvier 2027, session
  chaine-de-filtres). Dix filtres au plus, et ce qu'ils se passent de l'un à
  l'autre est borné par la taille du flux dans le fichier.
- [x] **Un petit PDF fait de dizaines de flux piégés fige encore l'ouverture**
  (consigné le 1er janvier 2027, session chaine-de-filtres ; fermé le
  1er janvier 2027, session
  budget-de-decodage). Les flux de structure partagent un budget qui
  compte ce que leurs filtres lisent et rendent.
- [ ] **Un object stream refusé pour une limite disparaît sans un mot quand la
  table est reconstruite** (consigné le 1er janvier 2027, session
  chaine-de-filtres, testeur D1). `recover::Scan::load_object_stream` jette
  l'erreur (`.ok()?`), comme pour un flux abîmé : `fyp info` annonce un objet
  de moins. Ancien, mais les nouveaux plafonds y mènent plus de fichiers
  fabriqués. Aucun fichier du corpus n'est touché. Depuis la session
  budget-de-decodage, le même jour, c'est aussi le sort de tous les object
  streams qui suivent l'épuisement du budget du scan : lus dans l'ordre du
  fichier, ce sont les plus récents qui manquent, et une version plus ancienne
  d'un objet peut alors servir sans avertissement. Remède : garder la
  première erreur de limite du scan et l'afficher à côté de « réparé ».
- [ ] **Un flux sain mais très répétitif, encodé deux fois, est refusé**
  (consigné le 1er janvier 2027, session chaine-de-filtres, testeur D4).
  `[/FlateDecode /ASCII85Decode]` sur 400 000 octets nuls (741 octets dans le
  fichier) se lisait en 10 ms et donne `LimitExceeded` : le premier filtre
  passe plus de 64 Kio plus 16 fois le flux. Aucun fichier du corpus n'est
  touché (8,6 fois au plus). À revoir si un vrai fichier est refusé : relever
  `MAX_HANDED` ou `HANDED_FACTOR`, ou compter selon le coût du filtre suivant.
- [ ] **`is_signed` répond « non » quand la signature est dans un flux laissé
  de côté par la reconstruction** (consigné le 1er janvier 2027, session
  chaine-de-filtres, testeur et relecteur ; réduit le 1er janvier 2027, session
  budget-de-decodage). Quand la table est bonne, un objet refusé pour une
  limite fait maintenant croire `/SigFlags`, sauf si c'est le catalogue ou
  l'objet `/AcroForm`, qui le porte : la réponse reste « non ». Quand elle est
  reconstruite, l'objet n'est pas dans la table : rien ne dit qu'il manque.
- [ ] **`ci.yml` et `fuzz.yml` n'ont pas de bloc `permissions`** (consigné le 23
  décembre 2026, audit de sécurité). Leur jeton suit le réglage par défaut
  du dépôt. Fixer `contents: read`.
- [ ] **`fyp run` cherche les modules dans `./plugins` du dossier courant par
  défaut** (consigné le 23 décembre 2026, audit de sécurité) : un dossier
  que l'utilisateur n'a pas forcément choisi.
- [ ] **Aucune cible de fuzz ne mesure la mémoire** (consigné le 23 décembre 2026,
  audit de sécurité) : c'est pourquoi les deux bombes de la session
  securite-bombes leur ont échappé.
- [ ] **`fyp links` est très lent quand beaucoup de pages héritent d'un gros
  `/Resources` direct** (consigné le 24 décembre 2026, session
  securite-bombes). Un fichier fabriqué de 85 Ko, 5 000 pages et 100
  polices, dépasse 150 s, avant comme après la session, sans excès de
  mémoire (94 Mio). Cause non cherchée.
- [ ] **Un petit fichier piégé peut remplir le disque par un découpage page à
  page** (consigné le 24 décembre 2026, session securite-bombes-fenetre,
  relecteur et testeur B3 ; trouvé par le testeur de securite-bombes-2,
  T2-4). Le plafond commun de `fyp split` et de `Session::split` (8 fois la
  source par partie, plus 2 Gio) arrête un fichier de quelques kilo-octets
  qui se déploie, pas un fichier de quelques mégaoctets découpé en milliers
  de parties : environ 11 Go pour 5,4 Mo en 1 500 parties, sans
  avertissement. Remède à décider : vérifier la place libre du disque avant
  d'écrire, ou plafonner plus bas.
- [ ] **Fusionner des dizaines de fois un même vrai fichier dense peut encore
  épuiser la mémoire** (consigné le 24 décembre 2026, session
  securite-bombes-2, testeur D8). `bug1978317.pdf` (1,5 Mo, 32 768 liens)
  consomme 115 fois sa taille : 26 exemplaires avortent sous 5,5 Gio, comme
  avant la session. La règle « multiple borné de la taille » est tenue, mais
  128 fois 40 Mo font 5 Gio. Remède : partager les objets identiques, ou
  réduire la mémoire d'un `Dict` (un `BTreeMap` par dictionnaire).
- [ ] **Compiler une copie du dépôt dans le même dossier cible laisse un binaire
  de test périmé** (consigné le 24 décembre 2026, session securite-bombes-2,
  testeur D5). `cargo test -p fyp-core -p fyp-cli` rejouait 101 tests au lieu
  de 131, annoncés « Fresh », à partir d'une copie de la session précédente.
  Remède : donner à chaque copie son propre `CARGO_TARGET_DIR`, et l'écrire
  dans la consigne du testeur.
- [ ] **Sous Linux, un test du rendu échoue dès que PDFium est là**
  (consigné le 27 décembre 2026, étude Linux et macOS ; reproduit quatre fois
  sur `239dfbf`, Ubuntu 24.04). `an_encrypted_document_is_drawn_again_after_a_restart`
  (`app/tests/render_worker.rs`) attend que `kill -0` ne voie plus le
  travailleur tué ; il reste un « zombie » jusqu'à la demande suivante, qui
  le relève. La CI ne le voit pas, faute de PDFium. À faire avant de lui en
  donner : que `alive` tienne un zombie pour mort.
- [ ] **Hors de Windows, un lien web ne s'ouvre pas** (consigné le
  27 décembre 2026, étude Linux et macOS). `open_in_browser`
  (`app/src/main.rs`) y refuse toujours. À décider avant de livrer Linux ou
  macOS : `tauri-plugin-opener` amène sous Linux un client D-Bus, `zbus`,
  qu'aucun build ne compile aujourd'hui. Ses failles connues sont corrigées
  (RUSTSEC-2026-0724, -0740, -0741, -0752, `zbus` 5.19.3, 1er janvier 2027),
  mais trois de ses paquets restent ignorés dans `deny.toml` comme non
  maintenus.
- [ ] **Les scripts de `tools/ui_smoke/` ne pilotent que Windows** (consigné
  le 27 décembre 2026, étude Linux et macOS). Ils passent par le port de
  débogage de WebView2. À trouver avant de livrer Linux ou macOS : un autre
  moyen de piloter la fenêtre.
- [ ] **Avant de livrer macOS : touche Cmd, et processus de rendu orphelin**
  (consigné le 27 décembre 2026, étude Linux et macOS, à la lecture du
  code). Le zoom au clavier (`zoom.ts`) et la sélection multiple
  (`main.ts`) ne lisent que `ctrlKey`. Et comme sous Linux, rien n'arrête
  un travailleur en plein dessin quand la fenêtre meurt : seul le Job de
  Windows le fait.
- [ ] **Révoquer une clé ou un module signé** (consigné le 27 décembre 2026,
  session v0.6.1-B ; condition : avant la 1.0). Le logiciel n'accepte
  qu'une clé, celle qu'il contient : la remplacer refuse d'un coup tous les
  modules déjà signés, et un module signé puis reconnu défectueux reste
  accepté, comme une ancienne version remise à la place d'une nouvelle. À
  décider : deux clés acceptées le temps d'un passage, une liste d'empreintes
  refusées livrée avec le logiciel, une version minimale par identifiant.
- [ ] **Signature post-quantique des modules** (consigné le 27 décembre 2026,
  session v0.6.1-B). Depuis sa version 2 (décembre 2026), minisign crée par
  défaut une clé SLH-DSA, faite pour résister à un ordinateur quantique ;
  `minisign-verify` sait déjà la vérifier. Le projet garde Ed25519
  (décision du 10 décembre 2026). À revoir avec la révocation, qui permettra
  de changer de clé. Il faudra au moins relever `MAX_SIGNATURE_BYTES`, ces
  signatures pesant environ 10 Kio, une nouvelle clé, et changer le test qui
  exige une clé Ed25519 et la consigne de `tools/sign_modules.py`.
- [ ] **La vérification d'une signature n'est pas fuzzée** (consigné le
  27 décembre 2026, session v0.6.1-B). `signature::verify` lit un fichier
  que n'importe qui peut écrire. Ses tests changent et coupent une vraie
  signature à chaque octet, aucune cible de `fuzz/` ne l'atteint.
- [ ] **`Manifest::validate(trusted)` n'a plus d'appelant de confiance**
  (consigné le 27 décembre 2026, session v0.6.1-B, relecteur). `fyp-host`
  passe toujours `false` ; seul un test de `fyp-plugin-api` passe `true`, et
  la documentation du paramètre parle encore des modules « shipped in this
  repository ». Le retirer casse le contrat : à faire au prochain changement
  cassant de `fyp-plugin-api`, avant sa 1.0.
- [ ] **Un module non signé peut empêcher de charger le module signé de même
  identifiant** (consigné le 27 décembre 2026, session v0.6.1-B, relecteur).
  `discover` refuse tous les modules d'un dossier qui partagent un `id`, sans
  regarder les signatures : déposer un imposteur suffit à désactiver le vrai,
  sans jamais être exécuté. À décider avant l'installation depuis un fichier
  (bloc C) : garder le module signé et ne refuser que les autres.
- [ ] **Finitions de `tools/sign_modules.py`** (consigné le 27 décembre 2026,
  session v0.6.1-B, testeur, tour 2). La copie finale de `module.minisig`
  n'est pas atomique : un disque plein laisse une signature coupée, que
  l'hôte refuse, et perd l'ancienne (écrire à côté, puis `os.replace`). Et
  quelques erreurs restent des traces Python : `module.minisig` qui est un
  dossier, `--minisign` non exécutable.
- [x] **Une copie partielle garde ce qu'une page gardée partage avec une
  page laissée** (consigné le 27 décembre 2026, session v0.6.1-E, testeur
  D13 ; fermé le 28 décembre 2026, session copie-partielle-ressources).
  Chaque page gardée ne garde que les ressources que son contenu emploie.
- [ ] **Une copie partielle ne reprend pas les fils d'articles** (consigné
  le 27 décembre 2026, session v0.6.1-E). `/Threads` (ISO 32000-2, 12.4.3)
  n'est pas dans la liste des entrées qu'une copie partielle reprend du
  catalogue, et une page gardée perd son `/B` : un fil dont toutes les
  perles sont sur des pages gardées est perdu avec les autres. Le nettoyer
  perle par perle (`/B` des pages, chaîne `/N` `/V`) demande le même
  élagage que les signets. De même, les modèles de pages (`/Names
  /Pages`, `/Templates`), les présentations alternatives et les données
  privées d'autres logiciels (`/PieceInfo`) ne sont pas repris :
  `Leftovers::entries` les nomme. De même le découpage d'impression
  (`/DPartRoot`, et le `/DPart` de chaque page ; ISO 32000-2, 14.12) : un
  fichier PDF/VT extrait perd son découpage, métadonnées `/DPM` des pages
  gardées comprises (27 décembre 2026, relecture de la reprise).
- [ ] **Une copie partielle garde les calques et les libellés de pages du
  document entier** (consigné le 27 décembre 2026, session v0.6.1-E).
  `/OCProperties` reste entier : le nom d'un calque qui ne servait qu'à
  une page laissée reste lisible dans le fichier. `/PageLabels` reste tel
  quel : ses plages ne suivent pas les pages gardées (défaut d'affichage
  déjà présent avant la session), et un préfixe de libellé d'une page
  laissée reste lisible. Les réduire aux pages gardées est une opération
  à part.
- [ ] **Copie partielle : ce que des fichiers hors norme font encore
  passer ou perdre** (consigné le 27 décembre 2026, session v0.6.1-E,
  second tour du testeur et relecture). Aucun de ces cas n'est écrit par un
  logiciel connu ; chacun a sa reproduction dans
  `docs/sessions/v0.6.1-E-tests.md` ou `v0.6.1-E-relecture.md`.
  - Fuites : un champ que ni `/Fields` ni le `/Parent` d'une case gardée
    n'atteignent, mais qu'une action d'une case gardée (`/ResetForm`,
    `/SubmitForm`, `/Hide`) ou `/CO` nomme, est recopié avec sa valeur ; un
    élément de structure hors de l'arbre, nommé par le seul `/Ref` d'un
    élément gardé, garde son texte ; un objet `/Type /Page` retiré de
    l'arbre des pages mais encore visé par un lien d'une page gardée est
    recopié avec son contenu (déjà vrai avant la session, copies complètes
    comprises) ; un élément en trop dans le tableau d'`/OpenAction` est
    recopié ; un arbre (formulaire, structure, signets) ou l'un de ses
    nœuds qu'une page gardée atteint par `/Resources` (un `/Properties`
    qui nomme un élément), `/Contents`, `/Group` ou `/Thumb` n'est pas
    nettoyé sous ce nœud ; un nœud `/DPart` qu'une page gardée nomme
    autrement que par `/DPart` ramène la chaîne et ses `/DPM` ; un signet qui porte un `/AA` garde son script, et un signet dont
    le `/S` de l'action est indirect garde une action `/JavaScript` vidée
    de son script ; un lien dont le `/Dest` est une chaîne indirecte garde le nom
    d'une destination retirée ; une annotation d'une page laissée sans
    `/Rect`, et sans `/Subtype` ou d'un `/Type` autre que `/Annot`, n'est
    pas reconnue, et la réponse d'une page gardée la ramène.
  - Pertes : un arbre (champs, structure, signets) qui nomme l'action ou
    l'apparence d'une annotation gardée les efface ; un champ lui-même
    listé dans le `/Annots` d'une page laissée, et parent d'une case d'une
    page gardée, perd son nom et sa valeur ; un élément d'une page gardée
    que seul `/ParentTree` nomme, ou dont ni lui ni un élément au-dessus ne
    dit la page, part (sauf vide, sous un élément qui reste) ; un signet
    dont la destination donne la page par son numéro (`/Dest [0 /Fit]`)
    part, comme un lien par nom vers une telle destination ; un signet qui
    a à la fois un `/Dest` vers une page gardée et un script (interdit,
    ISO 32000-2, table 151) part en entier ; un arbre (champs, structure) qui nomme ce qu'une page gardée porte hors
    `/Contents`, `/Resources`, `/Group` et `/Thumb` (`/AA`, `/PieceInfo`,
    `/OutputIntents`, `/BoxColorInfo`, `/SeparationInfo`, `/VP`, `/Trans`)
    l'efface ;
    `unname` retire un `/Dest` qui n'est pas un nom connu de tout
    dictionnaire, données privées comprises ; un lien dont le nom
    n'existait déjà pas dans la source part avec son `/Contents`.
    Un objet à `/Rect` qui n'est pas une annotation (numéro réemployé),
    listé dans le `/Annots` des seules pages laissées et nommé autrement
    par une page gardée, vaut `null` quel que soit son `/Type`.
  - Compte rendu : un signet déjà mort dans la source est compté parmi
    ceux « qui ne mènent à aucune page gardée », ce qui est exact mais ne
    dit pas qu'il l'était avant.
- [ ] **`ops::left_by_parts` reconstruit une partie pour compter**
  (consigné le 27 décembre 2026, session v0.6.1-E, relecture). Ce
  qu'aucune partie d'un découpage ne porte est compté en construisant une
  copie de plus (les pages que les parties prennent ensemble), jetée
  aussitôt ; sur un document dont cette copie dépasse le budget, `fyp` dit
  seulement que le compte n'a pas pu être fait. `ops::split` ne rend pas ce
  compte lui-même : la fenêtre, qui découpe par `ops::extract_pages`,
  devra appeler `left_by_parts`. Compter sans écrire les octets, et le
  rendre depuis `split`, avant la session `app/` qui l'affichera.
- [ ] **`partial::fresh` numérote hors du compteur du `Builder`** (consigné
  le 27 décembre 2026, session v0.6.1-E, relecture). Un objet sorti d'un
  dictionnaire pour devenir un nœud prend « plus grand numéro de `out` +
  1 », sans avancer `Builder::next`. C'est sûr tant que `prune` est la
  dernière étape qui alloue, et tant qu'aucun numéro alloué ne manque à
  `out` : `merge_outlines` en laisse un quand aucune source n'a de chaîne
  de signets. À passer par `alloc`.
- [ ] **Un découpage dont le compte dépasse le budget n'a pas de test**
  (consigné le 27 décembre 2026, session v0.6.1-E, testeur R1). Le cas
  (150 pages portant chacune 4 Mo dans un object stream compressé) demande
  un compresseur que les tests de `fyp-cli` n'ont pas, sans dépendance
  nouvelle : vérifié à la main avec la sonde du testeur. Une fixture de
  400 Ko, ou `flate2` en dépendance de test, le fixerait.
- [ ] **`ops::split` et `ops::left_by_parts` matérialisent les plages avant
  de les vérifier** (consigné le 27 décembre 2026, session v0.6.1-E,
  seconde relecture). Une plage `0..usize::MAX` donnée par l'appelant est
  collectée (`Vec`, `BTreeSet`) avant `check_bounds` : mémoire épuisée au
  lieu d'`Error::NoSuchPage`. `fyp` et la fenêtre valident avant ; un
  module qui embarque le noyau, non. Vérifier `range.end <= count` d'abord.
- [ ] **`Leftovers` n'est pas `#[non_exhaustive]`** (consigné le 27 décembre
  2026, session v0.6.1-E, seconde relecture). Structure publique à champs
  publics : lui ajouter une famille (fils d'articles, calques) cassera qui
  la construit ou la déstructure. À marquer avant la session `app/` qui
  l'affichera. La session copie-partielle-ressources y a ajouté `resources`
  et `unread` (28 décembre 2026) : changement cassant pour qui construit la
  structure.
- [ ] **Aucun test de copie partielle sur un object stream** (consigné le
  27 décembre 2026, session v0.6.1-E, seconde relecture ; réduit le
  28 décembre 2026 : un contenu `/FlateDecode`, entier ou coupé, est
  couvert par `partial_resources.rs`). Les tests cherchent leurs marqueurs
  dans les octets bruts ; aucun ne part d'un fichier dont les objets sont
  dans un object stream (les sondes du testeur passent). `flate2`, déjà
  dépendance du noyau, sert de compresseur aux tests.
- [ ] **`ops` et `ops/partial.rs` citent la norme par numéro nu** (consigné
  le 27 décembre 2026, session v0.6.1-E, seconde relecture). « (12.3.3) »,
  « (table 357) » au lieu de « ISO 32000-2, 12.3.3 » que demande
  `CLAUDE.md` ; `ops.rs` le faisait avant la session, `partial.rs` a suivi
  après une première citation complète en tête de fichier. À reprendre
  d'un coup dans les deux fichiers.
- [ ] **Une cellule vide gardée perd ses attributs de tableau** (consigné
  le 27 décembre 2026, session v0.6.1-E, relecture de la reprise). Un
  élément de structure vide qui ne dit pas sa page est réduit à `/Type`,
  `/S`, `/P`, `/K`, `/ID` et `/Lang` (`ops/partial.rs`, `HOLLOW`). Sur un
  fichier conforme, `/A` (`/ColSpan`, `/RowSpan`, `/Scope`, `/Headers`),
  `/C` et `/NS` partent : une cellule fusionnée vide ne tient plus les
  colonnes de sa ligne pour un lecteur d'écran. Garder de `/A` les
  attributs `/O /Table` sans texte, ainsi que `/C` et `/NS`.
- [ ] **La copie de l'action d'un signet n'a pas de test de budget**
  (consigné le 27 décembre 2026, session v0.6.1-E, relecture du correctif
  de la reprise). `disarm` (`ops/partial.rs`) donne à chaque signet sa
  propre action et la débite du budget ; aucun test n'échoue si le débit
  est retiré. Ajouter un test où de nombreux signets partagent une action
  lourde à `/Next` et où l'extraction rend `LimitExceeded`.
- [ ] **Aucun test de l'application ne garde les copies partielles**
  (consigné le 27 décembre 2026, clôture du palier v0.6.1, testeur).
  `leftovers.pdf` n'est lu que par les tests de `fyp-core` et de `fyp-cli` ;
  la fenêtre passe par le même code, ce que le testeur a vérifié par une
  sonde jetable. À la prochaine session `app/` : dans `app/src/session.rs`,
  extraire, découper, enregistrer après suppression et fusionner une partie,
  puis chercher les marqueurs des pages laissées.
- [x] **`fyp` se tait quand des ressources partagées restent** (consigné le
  27 décembre 2026, clôture du palier v0.6.1, testeur ; fermé le 28 décembre
  2026, session copie-partielle-ressources). Une page gardée qui
  partage son `/Resources` avec une page laissée emporte ses images et ses
  dessins, et aucune ligne ne le dit. À traiter avec « Une copie partielle
  garde ce qu'une page gardée partage avec une page laissée ».
- [ ] **`fetch_corpus.py` ne sait pas reprendre les commits de
  `SOURCES.md`** (consigné le 27 décembre 2026, clôture du palier v0.6.1,
  relecteur). Sur une copie neuve, il télécharge la tête du jour des trois
  dépôts, si bien que le relevé du corpus ne se compare plus au précédent.
  Ajouter une option qui prend les commits inscrits dans
  `tests/corpus/SOURCES.md`.
- [x] **`tools/release_smoke.ps1` ne trouve pas la fenêtre sur un bureau
  invisible** (consigné le 27 décembre 2026, clôture du palier v0.6.1,
  essais sur le PC ; fermé le 1er janvier 2027, clôture du palier v0.6.2).
  Il lisait `MainWindowTitle`, revenu vide : Windows y ajoute au processus
  une fenêtre visible sans titre (`UAC_InputIndicatorOverlayWnd`). Il cherche
  maintenant la fenêtre par sa classe parmi toutes celles du processus.
- [ ] **Une copie partielle garde les numéros libres de l'original**
  (consigné le 27 décembre 2026, clôture du palier v0.6.1, essais sur le
  PC). Une page extraite d'un PDF balisé de 274 pages pèse 778 Ko pour
  72 objets : sa table garde 32 311 entrées libres. Aucun contenu n'y
  reste, seulement du poids. Renuméroter les objets à l'écriture, ou écrire
  la table sans ces entrées.
- [ ] **Un fichier déjà réécrit par 4YouPDF est encore annoncé signé**
  (consigné le 27 décembre 2026, session v0.6.1-G, seconde partie). Rien
  n'est retiré du fichier, donc l'ancienne signature y reste, sans valeur.
  Contrôler que `/ByteRange` couvre encore le fichier permettrait de dire
  « signé, puis modifié » ; à faire avec la validation des signatures
  (bloc D).
- [ ] **`fyp info` répond « signé non » quand le catalogue est illisible**
  (consigné le 27 décembre 2026, session v0.6.1-G, seconde partie,
  relecteur). `Document::is_signed` rend `false` si `catalog()` échoue :
  l'absence de réponse se lit comme une réponse. Remède : un résultat à trois
  états, ou « signé        illisible » dans la ligne de commande.
- [ ] **Un formulaire à droits d'usage Adobe est annoncé signé** (consigné le
  27 décembre 2026, session v0.6.1-G, seconde partie, testeur). `/Perms /UR3`
  est une signature au sens de la norme, et la réécriture l'invalide bien,
  mais personne n'a signé le document (corpus : `160F-2019.pdf`,
  `issue6127.pdf`, `prefilled_f1040.pdf`). Un texte à part dirait plus juste.
- [x] **`ops::pages` ne compte pas le texte qu'il parcourt** (consigné le
  27 décembre 2026, session v0.6.1-G, seconde partie, testeur). Un fichier de
  20 Ko à 1 000 pages compressées, chacune précédée de 8 Mo de blancs, occupe
  `fyp pages extract` environ 8 s ; la fenêtre lit le même arbre. Lui
  appliquer `Document::text_read`, comme la recherche d'une signature.
  **Prioritaire**, complété le 1er janvier 2027, session budget-de-decodage,
  testeur D4 : `fyp links` est touché aussi, et plus court suffit. 50 pages
  qui désignent un même objet compressé de 7 Mio, 8 Ko, l'occupent 7,9 s ;
  200 pages, 11 Ko, plus de 25 s. Le flux n'est décodé qu'une fois, c'est
  l'objet qui est relu à chaque page. Complété le même jour, clôture du
  palier v0.6.2, testeur et relecteur : l'ouverture dans la fenêtre est
  touchée aussi, et fige l'application (build release : 11,6 Ko et
  1 000 pages, 3,2 s ; 60 Ko et 5 000 pages, 15,6 s ; 238 Ko et
  20 000 pages, 62 s). `fyp links` relit toutes les pages pour chaque page :
  2,8 Ko et 200 pages, 125 s, et le temps croît comme le carré du nombre de
  pages. Tests à ajouter : `docs/sessions/v0.6.2-cloture-tests.md`, D1 et D2.
  Fait le même jour, session lecture-des-pages (v0.6.3) : chaque opération
  lit à travers une `Reading`, bornée comme la recherche d'une signature.
- [ ] **Le noyau ne décode pas `LZWDecode`** (consigné le 28 décembre 2026,
  session copie-partielle-ressources). Une page dont le contenu est en LZW
  (ISO 32000-2, 7.4.4) garde toutes ses ressources dans une copie
  partielle, et `fyp` le dit. Mesuré sur pdf.js, qpdf et veraPDF : aucun
  des 355 fichiers à plusieurs pages lisibles n'en a dans ses contenus. À faire
  si un fichier réel le demande, ou avec le texte (bloc A).
- [ ] **Copie partielle : ce que la réduction des ressources ne suit pas**
  (consigné le 28 décembre 2026, session copie-partielle-ressources,
  testeur). Un formulaire qu'une page gardée nomme directement sans le
  dessiner (`/StmOwn` et `/Stm` d'un contenu marqué, `/OBJR`,
  `/Alternates` d'une image, `/PieceInfo`) reste, sans sa liste commune,
  et rien ne le dit. Deux structures tordues que PDFium
  lit perdent une police ou un dessin, sans avertissement : `/AcroForm` qui
  mène à une référence de référence, et `/XObject` dont la valeur est un
  flux. Aucun fichier du corpus n'est dans ce cas. Enfin, un nom qu'un
  formulaire imbriqué ne trouve pas dans sa liste est gardé dans toutes les
  listes au-dessus : un homonyme d'une page laissée peut rester, sans
  avertissement (relecteur).
- [ ] **`fyp` dit qu'une page « garde toutes les ressources » quand seul un
  champ les garde** (consigné le 28 décembre 2026, session
  copie-partielle-ressources, relecteur). Un `/DA` abîmé ou une apparence
  illisible laisse entier le `/DR` du champ : la page est nommée alors que sa
  propre liste a été réduite. Si c'est le `/DA` d'`/AcroForm` qui est abîmé,
  toutes les pages sont nommées, même quand aucun champ n'est gardé.
  L'avertissement est trop large, jamais trop étroit.
- [ ] **Copie partielle : une police de type 3 écrite en place est relue
  pour chaque page** (consigné le 28 décembre 2026, session
  copie-partielle-ressources, testeur). 4 000 pages de 1 000 glyphes
  atteignent la limite, et toutes les pages gardent leurs ressources, avec
  l'avertissement. Donner un numéro à ces polices, comme `lift` le fait déjà
  pour celles qui ont `/Resources`.
- [x] **Un object stream abîmé peut faire arrêter trop tôt la recherche d'une
  signature** (consigné le 28 décembre 2026, session v0.6.1-G, seconde
  partie ; fermé le 1er janvier 2027, session
  budget-de-decodage).
  Un échec ne coûte plus que ce qui a vraiment été décodé.
- [ ] **Le déchiffrement n'est pas compté dans le texte parcouru** (consigné
  le 28 décembre 2026, session v0.6.1-G, seconde partie, testeur). Un fichier
  RC4 de 2 Mo fait de chaînes vides occupe la recherche d'une signature 11 s,
  et cette durée croît avec la taille du fichier.
- [ ] **Un seul flux à prédicteur occupe encore le lecteur plusieurs secondes**
  (consigné le 28 décembre 2026, session v0.6.1-G, seconde partie, testeur ;
  réduit le 1er janvier 2027, session
  budget-de-decodage). Le travail d'un prédicteur
  compte maintenant 16 fois dans le budget des flux de structure et dans la
  recherche d'une signature, donc leur nombre n'y change plus rien, mais un
  flux seul peut rendre `max_output` : 250 Mio à prédicteur TIFF d'un bit
  coûtent environ 4 s, deux fois si la table est reconstruite. Remède : rendre
  `tiff_unpredict` et `png_unpredict` plus rapides (16 à 19 ns par octet,
  une allocation par ligne). L'index d'un object stream (`/First`), lui, n'est
  toujours pas compté dans la recherche d'une signature.
- [ ] **Deux fautes dans la recherche d'une signature passent les tests**
  (consigné le 28 décembre 2026, session v0.6.1-G, seconde partie, testeur) :
  `other_fields` jamais consulté, et la relecture après la coupe à 8 Mio non
  comptée. Pour la première, un test à 100 000 champs compressés, signature
  vide et `/SigFlags 1`.
- [ ] **Ouvrir un document bloque la fenêtre le temps de le lire** (consigné
  le 1er janvier 2027, clôture du palier v0.6.2, relecteur et testeur).
  `open_document` (`app/src/main.rs`) est une commande synchrone, alors que la
  lecture des signets et des liens, la fusion et le découpage passent par
  `spawn_blocking`. Un fichier long à lire fige toute la fenêtre, sans moyen
  d'annuler. La passer hors du fil principal, avec un état « ouverture en
  cours ». Complété le même jour, session lecture-des-pages : la lecture est
  désormais bornée, et les fichiers mesurés à la clôture figent la fenêtre
  moins d'une demi-seconde ; reste un gros fichier, piégé ou non.
- [ ] **`tools/release_smoke.ps1` perd son message quand `check_version.py`
  échoue** (consigné le 1er janvier 2027, clôture du palier v0.6.2, testeur
  D4). Il sort bien en erreur, mais `.Trim()` échoue sur une sortie vide avant
  la ligne qui devait l'expliquer. Tester `$LASTEXITCODE` d'abord.
- [ ] **Chaque partie d'un découpage a sa propre borne de temps** (consigné
  le 1er janvier 2027, session lecture-des-pages). `ops::split` lit l'arbre
  des pages une fois par partie, chacune sous sa borne : 243 Ko et 3 003
  pages, dont trois longues à lire, prennent environ 30 ms par partie, soit
  une minute et demie pour `fyp split --every 1`. Un document sain de
  milliers de pages y perd aussi, le temps croissant comme le carré du nombre
  de pages. Lire l'arbre une fois pour toutes les parties.
- [ ] **La même lecture tolérante est écrite trois fois** (consigné le
  1er janvier 2027, session lecture-des-pages, relecteur). Un objet cassé
  vaut absent, une limite est une erreur : `readable` et `entry` dans
  `app/src/links.rs` et dans `navigation.rs`, `read` dans `ops/partial.rs`.
  En faire des méthodes de `Reading`. Au passage, renommer le `Reading` privé
  de `ops/partial/resources.rs`, homonyme du type public.
- [ ] **Un découpage garde le document verrouillé jusqu'à sa fin** (consigné
  le 1er janvier 2027, clôture du palier v0.6.3, relecteur ; confirmé dans
  la fenêtre par le testeur : figée 22 s, le temps d'un découpage en 400
  parties). `split_document` (`app/src/main.rs`) tient `state.session()`
  pendant toute l'opération. `open_document`, synchrone, attend ce verrou sur
  le fil de la fenêtre et la fige ; `render_page` l'attend aussi, donc aucune
  nouvelle vignette ne devrait se dessiner (lu, non essayé). `save_document` tient le même verrou, sans
  `spawn_blocking`. Travailler sur une copie de l'état, comme la rotation et
  la fusion. Lié à « Ouvrir un document bloque la fenêtre le temps de le
  lire ».
