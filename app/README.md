# app — application desktop

Tauri 2 (Rust) + interface en TypeScript et CSS, sans framework. Une fenêtre
qui ouvre un PDF, montre ses pages en vignettes ou une par une en grand,
permet de les réordonner, de les faire pivoter et de les supprimer, avec
annuler et refaire, enregistre le résultat par `fyp_core::ops`, et en tire
de nouveaux fichiers sans y toucher : la sélection extraite, le document
découpé en parties. Pas de palette, pas de conformité, pas de modules pour
l'instant. Pour Windows, un installeur et une archive portable (voir
« Empaqueter pour Windows »).

## Construire et lancer

Aucun Node.js n'est requis. Trois binaires autonomes compilent et testent
l'interface et un quatrième dessine les pages ; trois scripts les
récupèrent dans des dossiers ignorés par Git et construisent l'interface :

```
python tools/fetch_ui_tools.py   # esbuild (MIT), tsgo (Apache-2.0), QuickJS-ng (MIT) -> app/.tools/
python tools/fetch_pdfium.py     # PDFium (BSD-3), ADR 0005                            -> app/pdfium/
python tools/build_ui.py         # vérification des types, tests, bundle              -> app/dist/
cargo run -p fyp-app
```

Sous Linux et macOS, `python` s'appelle souvent `python3`.

Un `app/.tools/` récupéré avant l'arrivée de QuickJS-ng ne suffit plus :
relancer `fetch_ui_tools.py`, sans quoi `build_ui.py` s'arrête faute de
`qjs`.

Tauri embarque `app/dist/` dans le binaire à la compilation : après une
modification de l'interface, relancer `build_ui.py` puis `cargo run`.
Sans `build_ui.py`, la crate compile quand même (le script de build écrit
une page d'attente dans `dist/`), donc `cargo test --workspace` marche sur
un dépôt fraîchement cloné, pourvu que les prérequis système ci-dessous
soient installés. Sans PDFium, l'application fonctionne avec des vignettes
vides et dit pourquoi dans sa barre d'état.

La CLI de Tauri n'est requise que pour empaqueter (voir plus bas) :
`cargo run -p fyp-app` suffit à lancer l'application, et
`cargo build --release -p fyp-app` à la compiler en release.

Un build de développement (`cargo run`, ou `cargo tauri dev` si la CLI de
Tauri est installée) porte « — DEV » à la fin du titre de sa fenêtre,
« 4YouPDF — DEV » ; un build empaqueté s'appelle « 4YouPDF ». Le suffixe
est posé côté Rust à l'ouverture de la fenêtre (`window_title`,
`src/main.rs`), sur `debug_assertions` : il évite d'essayer un correctif
dans le mauvais exécutable sans s'en apercevoir.
Deux choses visibles distinguent les deux builds : ce titre, et le menu
contextuel natif de WebView2, gardé dans un build de développement, où
« Inspecter » ouvre les outils de développement, et fermé en release. Hors
de la vue, un build de développement honore de plus la variable de
débogage `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, que la release retire de
son environnement (voir « Fenêtre durcie » et l'ADR 0007).

### Prérequis système

- **Windows** : WebView2, présent sur Windows 11.
- **Linux** : WebKitGTK 4.1 et les bibliothèques de développement qui
  l'accompagnent. Sous Debian ou Ubuntu (la CI tourne sur Ubuntu 24.04) :

  ```
  sudo apt-get update
  sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev \
    libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev pkg-config
  ```

  Sans eux, la compilation de la crate s'arrête sur une erreur de
  `pkg-config` (`glib-2.0`, `gobject-2.0`, `webkit2gtk-4.1`…). Pour les
  autres distributions, voir les
  [prérequis de Tauri 2](https://v2.tauri.app/start/prerequisites/).

## Empaqueter pour Windows

```
python tools/fetch_ui_tools.py   # une fois
python tools/fetch_pdfium.py     # une fois par version de PDFium
python tools/package_app.py      # interface, installeur, archive portable
```

`package_app.py` compile et teste l'interface (`build_ui.py`), construit au
premier passage la CLI de Tauri, épinglée dans le script, depuis crates.io
avec son `Cargo.lock` (dans `app/.tools/tauri-cli/`, quelques minutes), puis
lance `cargo tauri build` en fusionnant `tauri.bundle.json` à
`tauri.conf.json`. Il écrit dans `target/release/bundle/` et affiche
l'empreinte SHA-256 de chaque fichier :

| Fichier | Contenu |
|---|---|
| `nsis/4YouPDF_<version>_x64-setup.exe` | l'installeur NSIS (6,6 Mio en 0.4.0) |
| `portable/4YouPDF_<version>_x64_portable.zip` | l'archive portable (6,6 Mio) : un dossier `4YouPDF/` |

Les deux livrent le même exécutable, `4YouPDF.exe`, et les mêmes fichiers à
côté de lui : `pdfium.dll`, `LICENSE.txt` (AGPL-3.0) et `third-party/pdfium/`,
la notice de la compilation de PDFium et les licences de PDFium et des
bibliothèques compilées dedans (FreeType, libjpeg-turbo, OpenJPEG, ICU…).
L'exécutable n'importe que des bibliothèques de Windows : la CLI de Tauri lie
statiquement le runtime Visual C++, et `pdfium.dll` n'en demande pas
d'autre. L'archive ajoute un dossier `data/` vide (voir plus bas).

`tauri.bundle.json` n'est pas dans `tauri.conf.json` : il active
l'empaquetage et nomme des fichiers que seul `fetch_pdfium.py` fait exister,
or tauri-build refuse de compiler, même pour un `cargo build`, dès qu'une
ressource manque. Sans lui, `cargo tauri build` ne produit que l'exécutable,
jamais un installeur privé de PDFium.

`--tag vX.Y.Z` arrête le script avant de compiler si le tag n'est pas un tag
de release du workspace (`docs/paliers.md`, « Nommage » : une rampe nomme sa
version exactement, un palier ne partage que sa majeure et sa mineure) ;
`--out dossier` y copie les deux fichiers. Tous deux portent la version du
workspace, la seule inscrite dans le build, et non celle du tag : sous un
tag de palier resté au-dessus d'elle, leurs noms ne donnent pas le numéro de
la release, ce qui est arrivé à v0.3.4.

C'est ainsi que le workflow de release (`.github/workflows/release.yml`) est
écrit pour les construire sur un tag `v*`, puis les attacher à la Release
GitHub avec les notes produites par git-cliff, leurs empreintes
(`SHA256SUMS.txt`) et une attestation de provenance de GitHub. Il le fait
depuis v0.3.4 : poussé une première fois sur ce tag le 17 septembre 2026, il
s'était arrêté à `version-check`, qui refusait alors tout tag de palier ;
relancé le même jour sur le tag re-poussé, il a attaché les deux fichiers et
`SHA256SUMS.txt`, nommés `4YouPDF_0.3.3_*`. Ceux de v0.4.0, le 18 septembre
2026, portent le numéro de leur release, la version du workspace ayant
avancé avec la rampe. Les releases publiées jusqu'à v0.3.3 n'ont aucun
fichier. Les paquets pour macOS et Linux viendront ensuite.

### Installeur et archive portable

| | Installeur | Archive portable |
|---|---|---|
| Droits d'administrateur | aucun : installation pour le compte courant | aucun |
| Emplacement | `%LOCALAPPDATA%\4YouPDF\`, modifiable pendant l'installation | le dossier où l'on extrait l'archive |
| Registre | `HKCU` seulement : l'entrée des « Applications installées » (`Software\Microsoft\Windows\CurrentVersion\Uninstall\4YouPDF`) et, pour une réinstallation, le dossier d'installation et la langue de l'installeur (`Software\4YouPDF contributors\4YouPDF`) | rien |
| Raccourcis | menu Démarrer ; bureau, case cochée par défaut à la fin de l'installation | aucun |
| Profil de WebView2 (cache du moteur d'affichage) | `%LOCALAPPDATA%\org.fouryoupdf.desktop\` | `data\`, dans le dossier |
| WebView2 absent | installé par le bootstrapper de Microsoft, avec une connexion à Internet | un message dit quoi installer, puis l'application s'arrête |
| Associations de fichiers | aucune : 4YouPDF ne se déclare pas lecteur PDF | aucune |
| Mise à jour | lancer l'installeur de la nouvelle version | remplacer le dossier |
| Retrait | « Applications installées », ou `uninstall.exe` | supprimer le dossier |

La désinstallation retire les fichiers, les raccourcis, l'entrée et la clé du
registre, et le profil de WebView2, même quand la case « Supprimer les
données de l'application » reste décochée (`windows/installer-hooks.nsh`) :
ce ne sont pas des données de l'utilisateur. La case retire en plus
`%APPDATA%\org.fouryoupdf.desktop` et le reste de
`%LOCALAPPDATA%\org.fouryoupdf.desktop`, où 4YouPDF n'écrit rien aujourd'hui.

Ces dossiers portent l'identifiant de l'application, `org.fouryoupdf.desktop`
(`identifier` de `tauri.conf.json`). Il ne doit plus changer : les données
des utilisateurs changeraient de dossier. Deux contraintes l'ont fixé avant
la première release publique. Il ne finit pas par `.app`, l'extension des
paquets d'application de macOS, ce que Tauri signale. Aucun de ses éléments
ne commence par un chiffre, d'où `fouryoupdf` : un élément de nom D-Bus ne le
peut pas, et l'identifiant d'application GLib, sous Linux, serait invalide.

L'archive fait une copie portable par son dossier `data/` : quand il existe à
côté de l'exécutable et qu'on peut y écrire, WebView2 y garde son profil au
lieu de `%LOCALAPPDATA%\org.fouryoupdf.desktop` (`portable_data_dir`, dans
`src/main.rs`), si bien que supprimer le dossier supprime tout ce que 4YouPDF
a écrit. Sur un support en lecture seule, `data/` est ignoré et le profil va
dans `%LOCALAPPDATA%`, comme pour la version installée. Il faut extraire
l'archive avant de lancer `4YouPDF.exe` : lancé depuis l'intérieur du zip,
l'exécutable part seul dans un dossier temporaire, sans `pdfium.dll` ni
`data/`.

### À vérifier sur une machine

L'installeur et l'archive ont été essayés sur Windows 11 avant la re-base
des versions et de l'identité, avec l'identifiant précédent. Ces essais ne
valent plus, et aucun n'a été refait depuis. Restent à vérifier, sur des
paquets construits avec `org.fouryoupdf.desktop` et marqués comme
téléchargés d'Internet :

- **l'installeur** : avertissement SmartScreen, puis « Exécuter quand
  même » ; installation sans droits d'administrateur dans
  `%LOCALAPPDATA%\4YouPDF\` ; raccourcis du menu Démarrer et du bureau ;
  lancement par le menu Démarrer, ouverture d'un PDF par le sélecteur de
  fichiers, pages dessinées ; profil de WebView2 dans
  `%LOCALAPPDATA%\org.fouryoupdf.desktop\EBWebView` ; désinstallation depuis
  « Applications installées », case « Supprimer les données de
  l'application » décochée, après laquelle ne restent ni le dossier
  d'installation, ni le profil, ni les clés `HKCU` du tableau ci-dessus ;
- **l'archive portable** : extraction par l'Explorateur dans un dossier au
  nom quelconque (espaces, parenthèses, accent) et avertissement SmartScreen
  au premier lancement ; `pdfium.dll` chargée depuis ce dossier ; profil de
  WebView2 dans `data\EBWebView`, rien dans `%LOCALAPPDATA%` ni
  `%APPDATA%` ; après suppression du dossier, aucun fichier ni aucune clé
  écrits par 4YouPDF ; sur un support en lecture seule, profil dans
  `%LOCALAPPDATA%` ;
- **l'absence de WebView2**, dont aucun essai n'est consigné : message et
  code de sortie 1 pour l'archive, arrêt de l'installeur privé de connexion.

Ne sont pas des restes de 4YouPDF les traces que Windows et NSIS laissent
pour tout programme : la copie du désinstalleur dans `%TEMP%`, les
documents récents et l'historique du sélecteur de fichiers (`Recent`,
`RecentDocs`, `ComDlg32`, liste « Ouvrir avec » de `.pdf`), le nom de
l'exécutable et ses lancements (`MuiCache`, `UserAssist`), les métadonnées
du menu Démarrer.

### WebView2 absent

`bundle > windows > webviewInstallMode` vaut `embedBootstrapper`. L'installeur
cherche le runtime WebView2 dans le registre ; s'il manque, il lance le
bootstrapper de Microsoft qu'il embarque (1,8 Mio, signé par Microsoft), qui
télécharge et installe le runtime « Evergreen », mis à jour ensuite par
Windows. Sans connexion, l'installation s'arrête et le dit.

Le compromis entre taille et fiabilité :

- **WebView2 manque rarement.** Il fait partie de Windows 11 ; sur Windows 10,
  Microsoft l'a largement distribué et de nombreuses applications
  l'installent. Il manque surtout sur des éditions allégées ou LTSC, ou
  quand il a été désinstallé.
- **`downloadBootstrapper`**, le défaut de Tauri, économise 1,8 Mio mais fait
  télécharger le bootstrapper par l'installeur lui-même : une connexion de
  plus, ouverte par notre installeur, et un point d'échec de plus.
- **`offlineInstaller`** fonctionne sans Internet mais embarque le runtime
  complet, plus de 100 Mio : un installeur près de vingt fois plus lourd pour
  tout le monde, au profit de ce cas rare. L'ADR 0002 a écarté Electron pour
  son navigateur embarqué ; qui en a besoin trouve l'installeur hors ligne
  chez Microsoft.
- **`fixedRuntime`** figerait une version du moteur dans l'application, sans
  les mises à jour de sécurité de Microsoft : écarté.

Avec `embedBootstrapper`, la seule connexion est celle de l'outil de
Microsoft, pour un composant du système : l'installeur de 4YouPDF n'en ouvre
aucune, ce qui s'accorde avec l'ADR 0006, qui laisse le moteur web du système
hors de son champ.

L'archive portable n'installe rien : sans WebView2, `4YouPDF.exe` affiche une
boîte de message qui dit quoi installer et où, sans ouvrir de lien, puis
s'arrête avec le code 1. C'est la seule boîte de dialogue hors des
sélecteurs de fichiers (ADR 0004), la fenêtre ne pouvant pas exister ; sans
elle, un programme sans console quitterait sans un mot. Une copie installée
dont WebView2 a été retiré depuis donne le même message ; si l'étape
WebView2 de l'installeur échoue, lui s'arrête sans rien installer.

### PDFium dans les paquets

Le processus de rendu de l'application (voir « Processus de rendu ») ne
cherche `pdfium.dll`, dans un paquet, qu'à côté de son exécutable, où
l'installeur et l'archive la mettent : ni dans le dépôt dont il vient (il
fonctionne sur une machine où `fetch_pdfium.py` n'a jamais tourné), ni
dans le dossier que désignerait `FYP_PDFIUM_DIR`. Un build compilé depuis
le dépôt (`cargo run`, `cargo build --release`, pas `cargo tauri build`)
cherche, dans l'ordre : dans le dossier désigné par `FYP_PDFIUM_DIR`, dans
`app/pdfium/`, puis à côté de son exécutable. `app/pdfium/` passe avant :
une copie périmée restée dans `target/release/` après un changement de la
version épinglée n'est pas celle qui est chargée. Sous Windows, pas de
recherche système : elle passe par le dossier courant et le `PATH`, où un
`pdfium.dll` déposé serait chargé à la place du nôtre. Au survol,
« Aperçus : PDFium » dans la barre d'état donne le fichier chargé ; sinon
la barre dit quels chemins ont été essayés. Exception : quand le moteur
n'a pas démarré du premier coup (voir « Processus de rendu »), le survol
garde la raison de cet échec, même une fois le moteur relancé.

### Version, signature, icônes

`tauri.conf.json` ne porte pas de version : l'application, l'installeur et
l'entrée des « Applications installées » prennent celle du workspace
(`Cargo.toml`), et `build.rs` la transmet à tauri-build pour les propriétés
de l'exécutable. Changer de version, c'est changer `Cargo.toml`.

Ni l'installeur ni l'exécutable ne sont signés : SmartScreen avertit au
lancement d'un fichier téléchargé (voir « Installer » dans le `README.md` à
la racine).

`icons/icon.svg` est la source de toutes les icônes : une feuille de papier
ambre, le coin replié, déchirée par trois coups de griffe qui laissent voir
le fond sombre — le carcajou, l'animal du pseudo du dépôt, qui ouvre ce que
les autres n'ouvrent pas, et l'ambre qui sort 4YouPDF d'une catégorie de
logiciels tout en rouge ([docs/couleurs.md](../docs/couleurs.md)). Le dessin
remplit le carré : le papier en `#bb5213` sur un fond aux angles arrondis en
`#26211e`, et hors de ces angles un blanc cassé opaque, `#f7f8f8`, plutôt
que de la transparence. Ces couleurs sont les siennes, celle du papier
proche de l'accent de l'interface sans lui être égale (`--ambre-550`
`#b6540b`, ΔE00 2,2) ; un fichier d'icône n'est pas la feuille de style. Le papier et les griffes se touchent, et quelques pixels
de leur bord commun ne couvrent pas tout à fait (`docs/backlog-ui.md`).

Pour les régénérer, depuis `app/` :
`.tools/tauri-cli/bin/cargo-tauri icon icons/icon.svg -o <dossier temporaire>`,
puis copier dans `icons/` les fichiers de `bundle > icon` et `icon.png` (la
commande produit aussi des icônes Android, iOS et Microsoft Store, inutiles
ici).

## Structure

| Fichier | Rôle |
|---|---|
| `src/main.rs` | commandes exposées à l'interface : ouvrir, fermer, état du rendu, fichier passé en ligne de commande, rendre une page, faire pivoter des pages, fusionner à la suite les pages choisies d'autres fichiers, enregistrer, découper en plusieurs fichiers, dialogues de fichiers et de dossier, modifications non enregistrées déclarées, fermeture de la fenêtre ; ouverture de la fenêtre (profil WebView2 d'une copie portable) ; fermeture refusée et portée à l'interface tant que le document est déclaré modifié ; message et arrêt si WebView2 manque ; script d'initialisation qui ferme le menu contextuel natif en release, variable de débogage de WebView2 retirée en release |
| `src/output.rs` | écriture d'un fichier choisi par l'utilisateur, entière ou pas du tout : temporaire du même dossier (`.<nom>.….fyp-tmp`), vidé sur le disque, puis renommé (copie de celle de la CLI, qui remplace aussi un fichier en lecture seule sous Windows) |
| `src/session.rs` | le document ouvert vu par `fyp-core` : pages, réparation, chiffrement ; rotation par `ops::rotate` et fusion par `ops::merge_selected`, qui réécrivent le document gardé en mémoire, chaque fichier à fusionner compté dès qu'il est choisi, puis ouvert et vérifié de nouveau, ignoré et signalé s'il ne s'ouvre pas, ses pages prises telles que choisies ; enregistrement et extraction par `ops::extract_pages`, l'extraction jamais sur le fichier du document ouvert ni sur le dernier fichier enregistré ; découpage par le même appel, une partie par fichier, nommées et écrites sans jamais en remplacer une qui existe |
| `src/lib.rs` | la cible bibliothèque de `fyp-app`, réduite au rendu (`render`), pour que les tests de `tests/` lancent le service contre le vrai exécutable |
| `src/render.rs` | images des pages (vignettes, vue d'une page), côté fenêtre : lance le processus de rendu, lui envoie le document puis les demandes une à une, vérifie ses réponses, l'arrête et le relance quand il meurt, se tait ou ment, refuse la page qui le fait tomber deux fois, coupe le rendu après trop de relances, l'arrête à la fermeture ; sous Windows, le met dans un Job Object qui l'arrête avec la fenêtre ; le gardien, qui l'arrête au-delà de son plafond de mémoire ; où chercher la bibliothèque (voir « Processus de rendu », ADR 0008) |
| `src/render/memory.rs` | ce que le processus de rendu occupe en mémoire, lu par le système : mémoire engagée sous Windows, `/proc/<pid>/status` sous Linux |
| `src/render/protocol.rs` | les trames entre la fenêtre et le processus de rendu, et leurs plafonds ; ne connaît pas PDFium |
| `src/render/worker.rs` | le processus de rendu : `fyp-app --fyp-render-worker`, qui charge PDFium et répond jusqu'à la fermeture de son entrée standard |
| `src/render/pdfium.rs` | seul fichier qui connaît `pdfium-render` : charger la bibliothèque, ouvrir un document, dessiner une page ; exécuté par le processus de rendu |
| `src/render/png.rs` | l'encodage PNG, fait par le processus de la fenêtre. Le banc de fidélité du rendu (`tools/render_bench`) compile `pdfium.rs` et `png.rs` tels quels et appelle leurs trois étapes une à une : ouvrir, dessiner, encoder |
| `tests/render_worker.rs` | le service et le protocole contre le vrai exécutable `fyp-app` en mode travailleur |
| `examples/render_timing.rs` | le temps d'une demande de page, du service au PNG ; `tools/render_timing.py` le compare à celui de v0.5.0 (ADR 0008, « Mesures ») |
| `ui/src/main.ts` | la fenêtre : grille, glisser-déposer, sélection, menu contextuel, bandeau de fusion, extraction de la sélection et bandeau de découpage, panneau de vignettes à côté de la vue d'une page, clavier, raccourcis du navigateur neutralisés, avis en place, question posée avant de perdre des modifications |
| `ui/src/history.ts` | ordre et rotation des pages, pages fusionnées, avec annuler et refaire ; une rotation ou une fusion est faite par le côté Rust, une à la fois ; ce qui compte comme modifié, et le point d'enregistrement |
| `ui/src/merge.ts` | ce que la fenêtre dit d'une fusion, sans DOM : avant, le champ de chaque fichier lu, l'endroit où iraient les pages, l'aperçu de ce qui serait ajouté, puis la demande elle-même, les pages demandées au côté Rust ou le refus et sa raison, et jusqu'à quand ce refus tient ; après, un bandeau par fichier ignoré, ou fusionné après réparation ou déchiffrement, et la barre d'état |
| `ui/src/pagerange.ts` | les listes de pages tapées (`1,3,5-8`, `8-5`), sans DOM : lues comme la ligne de commande les lit, règle pour règle et message pour message, d'après la table de cas `tests/fixtures/page-ranges.tsv` que les deux parcourent ; champ vide pour toutes les pages, page tapée deux fois refusée |
| `ui/src/notices.ts` | bandeaux au-dessus de la grille, sans DOM : seule une ouverture réussie les remplace ; la question avant de perdre des modifications et ses trois issues ; les bandeaux qui règlent un découpage ou une fusion, un seul à la fois |
| `ui/src/extract.ts` | « Extraire la sélection… », sans DOM : quand l'action est disponible, quelles pages la sélection désigne dans l'ordre affiché, le nom proposé |
| `ui/src/selection.ts` | la barre de sélection, sans DOM : combien de pages sont sélectionnées, et lesquelles |
| `ui/src/split.ts` | « Découper », sans DOM : lecture du nombre de pages par fichier, coupures devant les pages sélectionnées, partage de l'ordre affiché en parties, ce que le bandeau en dit avant et après |
| `ui/src/pagenumber.ts` | numéros de la vue d'une page, sans DOM : légende, lecture du numéro tapé pour aller à une page (une position dans l'ordre actuel), aide et refus |
| `ui/src/shortcuts.ts` | raccourcis du navigateur neutralisés, sans DOM : la liste, chacun reconnu par son code de touche virtuelle et ses modificateurs exacts |
| `ui/src/thumbnails.ts` | chargement progressif : une page visible est demandée avant les autres ; pendant la vue d'une page, aucune demande tant qu'elle dessine, puis une à la fois pour le panneau |
| `ui/src/viewer.ts` | vue d'une page à côté du panneau de vignettes ou par-dessus la grille : navigation, numéro de page à taper, zoom et déplacement dans la page, largeur de rendu adaptée à la fenêtre et au zoom, page affichée puis ses voisines |
| `ui/src/zoom.ts` | zoom de la vue d'une page, sans DOM : paliers jusqu'au plafond du moteur, point sous le pointeur qui reste en place, bornes du déplacement, bords qui tournent la page, crans de molette, touches |
| `ui/src/api.ts` | façade typée des commandes ; `tauri.d.ts` décrit le sous-ensemble de l'API globale de Tauri utilisé |
| `ui/styles.css` | la feuille de style ; en tête, les couleurs en deux niveaux, couleurs brutes puis rôles, décrites par [docs/couleurs.md](../docs/couleurs.md) |
| `ui/tests/` | tests de la logique sans DOM, exécutés par QuickJS-ng ; `check.ts` est leur harnais |
| `tauri.conf.json`, `capabilities/` | fenêtre unique, ouverte par `main.rs`, `withGlobalTauri` ; CSP stricte, à partir de `default-src 'none'`, et `freezePrototype` ; permissions réduites à ce que l'interface appelle, `core:event:allow-listen` et une par commande (voir « Fenêtre durcie ») ; identité de l'application, icônes, réglages de l'installeur et de WebView2 |
| `permissions/commands.toml` | manifeste de permissions de l'application, lu par tauri-build : une permission par commande de `src/main.rs`, avec la raison pour laquelle l'interface en a besoin ; dès qu'il existe, une commande sans permission accordée est refusée à la page |
| `tauri.bundle.json` | fusionné à `tauri.conf.json` par `tools/package_app.py` : active l'empaquetage et liste les fichiers livrés à côté de l'exécutable |
| `windows/installer-hooks.nsh` | ce que l'installeur et le désinstalleur font de plus que ceux de Tauri |
| `icons/` | `icon.svg`, source de toutes les icônes |
| `build.rs` | page d'attente quand l'interface n'est pas compilée, stylée par un élément `<style>` que la CSP admet, Tauri lui donnant un nonce, plutôt que par un attribut `style=` ; version du workspace dans les propriétés de l'exécutable Windows |

## Comportement

- Glisser un PDF sur la fenêtre l'ouvre ; `Ouvrir` et Ctrl+O aussi.
- Chaque bouton de la barre d'outils porte son dessin et son nom. Quand la
  place manque, les noms se replient par étapes (sous 1180 px avec des
  signets, 1060 px, puis 800 px) ; ceux de la barre de sélection aussi, quand
  la grille a moins de 1040 px, ce qui arrive à la taille d'ouverture avec
  les signets affichés. Un nom replié reste dans l'infobulle et pour les
  lecteurs d'écran.
- Au-dessus de la grille, la barre de sélection dit combien de pages sont
  sélectionnées et lesquelles, et porte `Pivoter à gauche`, `Pivoter à
  droite`, `Extraire…` et `Supprimer`. Elle reste là sans sélection, boutons
  inactifs : la grille ne bouge donc pas entre les deux clics d'un
  double-clic. La vue d'une page la cache.
- Une page sélectionnée a un cadre épais, une coche et son numéro en gras :
  aucun état ne se lit à la seule couleur (`docs/couleurs.md`).
- La barre d'état rappelle que les fichiers restent sur cet ordinateur.
- Les vignettes arrivent au fil du défilement, trois à la fois, les pages
  visibles d'abord ; une page qui sort de la vue avant son tour n'est pas
  dessinée.
- Chaque vignette réserve la même place, quelle que soit l'orientation de sa
  page : une page en paysage, tournée ou non, y est
  centrée, et son numéro reste en bas, aligné sur ceux de sa ligne. Une page
  plus haute qu'une feuille A4 agrandit sa ligne.
- Glisser une vignette (ou une sélection : Ctrl+clic, Maj+clic, Ctrl+A)
  la déplace ; le bouton `×`, la touche Suppr ou le clic droit la supprime.
  Ctrl+Z et Ctrl+Y annulent et refont. Un document garde au moins une page.
- R et Maj+R, ou les boutons de la barre de sélection, font pivoter les
  pages sélectionnées d'un quart de tour (voir « Rotation »).
- `Fusionner` (Ctrl+M) ajoute les pages d'un ou plusieurs fichiers à la
  suite de celles du document, et `Fusionner ici…`, dans le menu contextuel
  d'une vignette, devant la page visée, comme une modification que Ctrl+Z
  annule. Un bandeau demande d'abord quelles pages prendre de chaque
  fichier, toutes si l'on ne tape rien ; un fichier qui ne s'ouvre pas est
  ignoré et signalé, les autres sont fusionnés sans lui (voir « Fusion »).
- `Extraire…`, dans la barre de sélection, `Extraire la sélection…`, dans le
  menu contextuel d'une vignette, ou Ctrl+E écrit les pages sélectionnées
  dans un nouveau fichier, et `Découper` (Ctrl+D) partage le document en
  plusieurs fichiers dans un dossier choisi. Ni l'un ni l'autre ne touche au document affiché (voir
  « Extraction et découpage »).
- Double-cliquer sur une vignette, ou appuyer sur Entrée, montre la page en
  grand (voir « Vue d'une page ») ; Ctrl+molette l'agrandit sous le pointeur
  (voir « Zoom »).
- `Enregistrer sous…` (Ctrl+S) écrit le fichier choisi, relu avant d'être
  annoncé ; le nom proposé est celui du fichier d'origine suivi de
  `-modifié`. Le fichier d'origine n'est remplacé que si on le choisit comme
  destination. Le fichier est écrit d'abord sous un nom temporaire du même
  dossier (`.<nom>.<processus>-<n>.fyp-tmp`, que le point initial ne cache
  pas sous Windows), vidé sur le disque, puis
  prend son nom en une seule étape : une écriture qui échoue (disque plein,
  fichier tenu ouvert par un autre programme) laisse l'ancien fichier tel
  qu'il était, et le bandeau le dit (« … ; le fichier existant n'a pas été
  modifié ») ; le temporaire est alors supprimé. Il peut rester dans de
  rares cas : un arrêt brutal de l'application pendant l'écriture
  (processus tué, coupure de courant), un support retiré, un dossier qui
  permet de créer un fichier mais pas de le supprimer ; rien ne le
  supprime ensuite (`docs/backlog-technique.md`). Le fichier visé, lui,
  garde toujours ses anciens octets. Un fichier en lecture seule dont
  Windows a confirmé le remplacement est remplacé, et reste en lecture
  seule. Extraire et découper écrivent de la même façon.
- Un document qui porte des modifications non enregistrées est marqué
  « modifié » sous son nom dans la barre d'outils, et rien ne les perd
  sans demander : fermer la fenêtre ou ouvrir un autre fichier pose la
  question en place (voir « Modifications non enregistrées »).
- Un fichier réparé (table reconstruite, `startxref` corrigé) ou chiffré
  est annoncé au-dessus de la grille, avec la cause et la description du
  chiffrement que donne aussi `fyp info` ; un fichier protégé par un mot de
  passe le demande dans le même bandeau, et l'enregistrement d'un fichier
  chiffré est annoncé comme produisant un fichier en clair.
- Un document signé électroniquement est annoncé de même : l'enregistrer rend
  sa signature invalide, il faut garder l'original. Un rappel suit chaque
  enregistrement, extraction et découpage (`signatureReminder` de
  `notices.ts`). Rien n'est bloqué. La fenêtre ne dit jamais si la signature
  est bonne : 4YouPDF ne la vérifie pas. Un champ de signature vide n'est pas
  annoncé.
- Les bandeaux ne sont remplacés qu'une fois un autre fichier ouvert. Une
  ouverture qui échoue laisse le document affiché, ses bandeaux et la barre
  d'état tels quels, et ajoute un seul message d'erreur (celui d'un échec
  précédent est remplacé). Un fichier qui demande un mot de passe laisse de
  même le document affiché jusqu'à ce que le bon mot de passe l'ouvre ; la
  demande nomme le fichier.
- Aucune fenêtre secondaire ni boîte modale (ADR 0004), hormis les
  sélecteurs de fichiers du système.
- Les raccourcis du navigateur qui rechargeraient la page de l'interface,
  l'imprimeraient ou y chercheraient (F5, Ctrl+P, Ctrl+F…) sont neutralisés,
  et leurs touches restent libres pour l'application (voir « Raccourcis du
  navigateur neutralisés »).
- En release, le menu contextuel natif de WebView2 ne s'ouvre jamais, que le
  clic droit, la touche Menu ou Maj+F10 tombent sur la grille, la barre
  d'état, la vue d'une page ou un champ de texte ; les vignettes gardent
  leur propre menu. Un build de développement garde le menu natif (voir
  « Fenêtre durcie »).

### Vue d'une page

Double-clic sur une vignette, ou Entrée sur la vignette qui a le focus (à
défaut, sur la première page sélectionnée) : la page s'affiche à côté du
panneau de vignettes (voir « Panneau de vignettes ») ou, panneau masqué,
dans toute la zone de la grille. Ce n'est ni une fenêtre ni une boîte
modale (ADR 0004) mais un état de la fenêtre : la grille reste là, réduite
au panneau ou dessous, et la barre d'outils, les bandeaux et la barre d'état
restent visibles, si bien qu'un fichier réparé ou chiffré reste annoncé de la
même façon.

| Action | Clavier | Souris |
|---|---|---|
| Page suivante | → ou Pg suiv. | molette vers le bas ou vers la droite, bouton `›` |
| Page précédente | ← ou Pg préc. | molette vers le haut ou vers la gauche, bouton `‹` |
| Première, dernière page | Début, Fin | |
| Aller à une page | son numéro, puis Entrée (voir « Aller à une page ») | clic sur le numéro de la légende |
| Aller à la page d'une vignette du panneau | Entrée sur la vignette | clic sur la vignette |
| Afficher, masquer les vignettes | F4 | bouton `Vignettes` |
| Faire pivoter la page à droite, à gauche | R, Maj+R | boutons ↷, ↶ |
| Agrandir, réduire (voir « Zoom ») | Ctrl+plus, Ctrl+moins | Ctrl+molette sous le pointeur, boutons `+` et `−` |
| Page entière, ajustée à la fenêtre | Ctrl+0 | clic sur le grossissement (« 100 % ») |
| Se déplacer dans une page agrandie | flèches, Pg préc., Pg suiv. | glisser la page, molette |
| Retour à la grille | Échap | bouton `Grille` |

- Un cran de molette, ou un geste du pavé tactile avec son inertie, tourne
  une seule page. Quand la page agrandie dépasse la fenêtre, la molette, les
  flèches et Pg préc./suiv. la déplacent d'abord, et ne tournent la page
  qu'à son bord (voir « Zoom »).
- Un clic à côté de la page, sur le fond de la vue, ne fait rien,
  panneau affiché ou non, pas plus qu'un double-clic sur la page : seuls
  Échap et le bouton `Grille` ramènent à la grille, et ouvrir un autre
  document ferme aussi la vue. Ce clic la fermait quand la vue recouvrait
  toujours la grille ; à côté du panneau, le fond fait partie de la vue, et
  un clic égaré y faisait perdre sa place. Le double-clic sur la page est
  gardé pour sélectionner un mot, quand la page aura son texte (« Barre
  d'annotation », `docs/backlog-ui.md`).
- Les pages suivent l'ordre de la grille, modifications comprises ; la
  légende donne la page d'origine d'une page déplacée.
- De retour dans la grille, la dernière page vue a le focus ; si ce n'est
  pas la page ouverte au départ, elle devient la sélection, sinon la
  sélection reste celle d'avant.
- Annuler, Refaire, Fusionner et Découper sont inactifs, et la barre de
  sélection est cachée, tant que la vue est ouverte : on réordonne et on
  supprime dans la grille, pas dans le panneau. Seule la page affichée peut
  pivoter, par les boutons et les touches de la vue ; la rotation entre dans
  l'historique et s'annule dans la grille (Ctrl+Z), ou par la rotation
  inverse. Ouvrir (Ctrl+O) et Enregistrer sous… (Ctrl+S) restent
  disponibles.
- La page est rendue à la largeur qu'elle occupe à l'écran, densité de
  pixels et zoom compris, par paliers de 200 pixels (4096 au plus). La page
  affichée passe d'abord, sa vignette agrandie en attendant, puis ses deux
  voisines, à la largeur de la page entière, pour que la navigation soit
  immédiate. Le moteur de rendu, un processus à part (voir « Processus de
  rendu »), sert les demandes une par une : la vue n'en
  envoie qu'une à la fois, et les vignettes attendent qu'elle n'ait plus
  rien à dessiner, ni rien à redessiner d'ici 200 ms (voir « Panneau de
  vignettes »). Une page sautée en naviguant vite n'est pas dessinée ;
  agrandir la fenêtre ou zoomer étire d'abord l'image affichée, puis
  redessine la page à la nouvelle taille, 200 ms après le dernier
  changement (voir « Zoom »).

### Zoom

Ctrl+molette agrandit la page sous le pointeur ; Ctrl+plus et Ctrl+moins,
ou les boutons `+` et `−` de la barre de la vue, l'agrandissent et la
réduisent autour du centre ; Ctrl+0, ou un clic sur le grossissement affiché
entre ces deux boutons, ramène la page entière. Le grossissement se lit là,
en pourcentage de la page entière.

| Action | Clavier | Souris |
|---|---|---|
| Agrandir | Ctrl+plus : la touche « + = », ou + du pavé numérique | Ctrl+molette vers le haut, bouton `+` |
| Réduire | Ctrl+moins : − du pavé numérique, ou la touche qui tape « - » | Ctrl+molette vers le bas, bouton `−` |
| Page entière | Ctrl+0 : la touche « à 0 » sur AZERTY, ou 0 du pavé numérique | clic sur le grossissement |
| Se déplacer dans la page | flèches (40 pixels), Pg préc. et Pg suiv. (une hauteur de fenêtre) | glisser la page, molette (un cran, 100 pixels) |
| Page suivante, précédente, depuis une page agrandie | flèche ou Pg au bord de la page, sur une nouvelle pression | molette au bord, par un nouveau geste ; boutons `‹` et `›` |

- **Les paliers.** 100 % est la page entière, ajustée à la fenêtre comme
  auparavant, et le zoom ne descend pas en dessous : plus petite, la page ne
  montrerait rien de plus. Au-dessus : 125, 150, 200, 300, 400, 600, 800,
  1200 et 1600 %, puis le plafond. Ce n'est pas la taille réelle du papier,
  que l'écran ne connaît pas : un pourcentage de la taille réelle ferait de
  la page entière, celle de Ctrl+0, une valeur quelconque.
- **Le plafond.** Le moteur de rendu ne dessine pas plus de 4096 pixels de
  large (`src/render.rs`). Le plafond est le grossissement où l'image
  atteint cette largeur et s'affiche pixel pour pixel : 4096 divisé par la
  largeur de la page entière en pixels CSS et par la densité de pixels de
  l'écran. Il dépend donc de la page, de la fenêtre et de l'écran : 959 %
  pour une page A4 dans une fenêtre de 1100 × 760 à l'échelle 100 %, où la
  page entière fait 427 pixels ; autour de 290 % pour la même page sur un
  écran 4K à l'échelle 200 %, où elle en occupe 1400 d'appareil. Un palier
  à moins de 10 % du plafond est remplacé par lui, et le plafond est un
  palier : Ctrl+plus y mène, le bouton `+` s'y désactive, et Ctrl+plus comme
  Ctrl+molette n'y font plus rien. Un plafond à moins de 10 % de la page
  entière ne laisse aucun zoom. Une fenêtre agrandie peut abaisser le
  plafond sous le grossissement en cours, qui y est ramené.
- **En attendant le rendu.** Un zoom étire immédiatement l'image affichée,
  dessinée à la taille d'avant : le geste répond sans attendre, avec une
  image floue. Le rendu net est demandé 200 ms après le dernier cran et la
  remplace en place, sans cadre vide : un geste de molette continu coûte un
  rendu, pas un par cran ; un rendu en cours va à son terme, aucun ne
  pouvant être interrompu. Une image plus fine que nécessaire est gardée :
  réduire le zoom ne redessine rien. Mesuré par script sur une page A4 de
  texte, build de développement, `render_page` de bout en bout : 0,1 s à
  600 pixels de large, 0,4 s à 1400, 2,1 s à 4096, où le PNG fait 5,2 Mio
  (`docs/backlog-technique.md`).
- **D'une page à l'autre.** Le grossissement et la place dans la page sont
  gardés par les boutons `‹` et `›`, un clic sur une vignette du panneau et
  un numéro tapé : deux pages se comparent au même endroit. La page suivante
  s'affiche d'abord avec son image de page entière, étirée, puis nette. Une
  page entrée par un bord (molette, flèches ou Pg au bout de la page) s'ouvre
  par le bord opposé, comme en lecture : le haut de la suivante, le bas de
  la précédente, l'autre axe gardé. Une rotation garde le grossissement, sur
  la page telle qu'elle est ; ouvrir la vue depuis la grille montre toujours
  la page entière.
- **Se déplacer.** Quand la page dépasse la fenêtre, le curseur devient une
  main : la page se saisit, sur elle ou sur le fond, et suit le pointeur
  jusqu'à ses bords, sans dériver quand on tire au-delà. La molette la fait
  défiler au lieu de tourner la page ; un geste commencé au bord de la page,
  ou sur un axe où elle tient, tourne la page comme avant, une seule fois.
  Un geste qui atteint le bord ne tourne pas la page : l'inertie d'un pavé
  tactile s'arrête au bord, et c'est le geste suivant qui tourne. Les
  flèches déplacent la page de 40 pixels, Pg préc. et Pg suiv. d'une hauteur
  de fenêtre moins 40 ; au bord, une nouvelle pression tourne la page, une
  touche maintenue s'y arrête ; ↑ et ↓ ne font rien tant que la page tient
  en hauteur. Sur un axe où la page tient, ← → et Pg tournent la page comme
  avant.
- **Les touches.** Ce sont celles des navigateurs, d'Acrobat et de pdf.js
  (`docs/backlog-ui.md`), que l'interface neutralisait déjà comme raccourcis
  de WebView2 (« Raccourcis du navigateur neutralisés ») : reconnues par leur
  code de touche, avec ou sans Maj (Ctrl+Maj+plus), et aussi par le
  caractère tapé, « + », « = », « - » ou « 0 ». Sur un clavier AZERTY, la
  touche « 6 - » de la rangée du haut porte le code de 6, que les
  navigateurs prennent pour Ctrl+6 : ici elle réduit tout de même, et Ctrl+0
  est la touche « à 0 », sans Maj, comme dans les navigateurs. Le pincement
  d'un pavé tactile arrive au navigateur comme Ctrl+molette et devrait
  agrandir de même, sans avoir été essayé. Ctrl+molette sur le panneau de
  vignettes ne fait rien : le zoom de WebView2 reste coupé.
- **Limites connues.** Rien ne montre où l'on est dans une page agrandie,
  ni barre de défilement ni repère ; le plafond vient vite sur un écran
  dense ; les images gardées pour les pages voisines peuvent être lourdes
  (`docs/backlog-ui.md`, `docs/backlog-technique.md`).

### Processus de rendu

PDFium ne tourne pas dans le processus de la fenêtre (ADR 0008). À son
démarrage, l'application se relance elle-même avec l'argument réservé
`--fyp-render-worker` : ce second processus `fyp-app`, sans fenêtre ni
console, charge PDFium et ne fait que dessiner. La fenêtre lui envoie le
document, et son mot de passe s'il en a un, par son entrée standard, jamais
par la ligne de commande ; il répond par des pixels, que la fenêtre vérifie
puis encode en PNG. Sans PDFium, ce processus dit pourquoi et s'arrête : il
n'en reste aucun.

- **Le moteur plante, ou on tue son processus** (Gestionnaire des tâches) :
  la fenêtre reste ouverte, avec le document et ses modifications. La page
  qui était en cours de dessin n'est pas rendue et dit pourquoi, dans
  l'infobulle de sa vignette ou à sa place dans la vue (« Rendu
  impossible : le moteur de rendu s'est arrêté ; il sera relancé »). Le
  moteur est relancé à la page suivante demandée, et reçoit de nouveau le
  document.
- **Le moteur ne répond pas** en 30 secondes à une demande : il est arrêté,
  la page dit « le moteur de rendu n'a pas répondu en 30 s ; il a été arrêté
  et sera relancé ».
- **Une page qui arrête le moteur deux fois** n'est plus dessinée : « la
  page 3 a arrêté le moteur de rendu deux fois ; elle n'est plus
  dessinée ». Les autres pages le sont. Le compte repart de zéro pour un
  autre document, et après une rotation ou une fusion, qui réécrivent le
  document. L'interface ne redemande pas d'elle-même une page qui a
  échoué : la deuxième fois vient de la vue après la vignette, par exemple.
- **Plus de huit relances en une minute** : le rendu est coupé jusqu'au
  redémarrage de l'application. La barre d'état passe de « Aperçus :
  PDFium » à « Aperçus indisponibles — le moteur de rendu s'est arrêté trop
  souvent… » dès qu'une page échoue ; ouvrir, réordonner, faire pivoter,
  fusionner et enregistrer continuent de fonctionner.
- **Une page très haute** n'est pas dessinée au-delà de 16 384 pixels de
  haut ni de 4096 × 8192 pixels : « la page 1 est trop haute pour être
  dessinée à cette largeur ». Une page A4 à la largeur maximale, 4096
  pixels, en est loin.
- **Le moteur prend trop de mémoire** : la fenêtre lit toutes les 50 ms ce
  que ce processus occupe, et l'arrête au-delà de 1 Gio plus trois fois la
  taille du document ouvert (une page A4 à la largeur maximale en demande
  185 Mio). La page dit « le moteur de rendu a dépassé son plafond de
  mémoire (1024 Mio) ; il a été arrêté et sera relancé », puis tout se
  passe comme pour un moteur qui plante. Sous Windows et sous Linux ; pas
  sous macOS, où rien ne borne encore cette mémoire.
- **À la fermeture**, l'application arrête ce processus et l'attend. Si la
  fenêtre disparaît autrement (plantage, tuée depuis le Gestionnaire des
  tâches), Windows arrête ce processus avec elle, même au milieu d'un
  dessin : il est dans un Job Object que seule la fenêtre tient. Sous
  Linux, il s'arrête de lui-même dès qu'il lit la fin de son entrée
  standard, donc à la fin du dessin en cours s'il y en a un.
- **Le moteur ne démarre pas** au lancement de l'application (mort ou muet
  avant d'avoir répondu) : il est relancé à la première page demandée,
  comme après un plantage. Sans bibliothèque PDFium, il ne l'est pas : la
  barre d'état dit où elle a été cherchée.
- Les messages de rendu citent les pages à partir de 1.

Ce processus garde les droits de l'utilisateur : il protège la fenêtre
d'un plantage, d'un blocage ou d'une mémoire qui enfle, pas encore d'un
fichier qui en prendrait le contrôle (ADR 0008, « Limites connues »).

### Panneau de vignettes

Le panneau est la grille elle-même, réduite à une colonne à gauche de la
page affichée : les mêmes vignettes, avec les mêmes numéros (« Page 3
(était 5) »). F4, ou le bouton `Vignettes` de la barre de la vue, l'affiche ou le
masque. Le bouton est à droite de la barre, à côté de `Grille`, parce que la
gauche de la barre se décale avec la vue quand le panneau s'affiche ou se
masque : un second clic au même endroit tomberait à côté du bouton.

- Il est affiché à la première ouverture de la vue. Son état est un état de
  la fenêtre (ADR 0004) : il reste le même d'une page à l'autre, d'une
  ouverture de la vue à la suivante et pour un autre document, jusqu'à la
  fermeture de l'application, qui ne l'enregistre pas.
- La vignette de la page affichée y est encadrée et gardée visible : le
  panneau défile jusqu'à elle à chaque changement de page, et quand il
  s'affiche.
- Un clic sur une vignette, ou Entrée sur celle qui a le focus, affiche sa
  page. Rien ne s'y modifie : ni sélection, ni glisser-déposer, ni bouton
  `×`, ni menu du clic droit. La sélection de la grille est gardée, mais le
  panneau ne la montre pas.
- Ses vignettes passent après la page affichée : aucune n'est demandée tant
  que la vue dessine ou s'apprête à dessiner (les 200 ms qui suivent un zoom
  ou un redimensionnement), puis une seule à la fois. Passées celles que la grille
  avait déjà demandées à l'ouverture de la vue (trois au plus), une page
  demandée en naviguant n'attend donc au plus qu'une demande, une page
  voisine en cours ou une vignette. Panneau masqué, aucune n'est demandée
  avant le retour à la grille.

Pourquoi F4 : c'est la touche du panneau latéral de pdf.js, le lecteur PDF de
Firefox, qui l'a reprise d'Adobe Reader
([mozilla/pdf.js#10358](https://github.com/mozilla/pdf.js/pull/10358)). Elle
ne sert à rien d'autre dans l'application et n'est pas un raccourci de
WebView2 : elle ne figure ni dans la liste, non exhaustive, que donne
`AreBrowserAcceleratorKeysEnabled`, ni dans le tableau des raccourcis de sa
documentation (voir « Raccourcis du navigateur neutralisés »).

### Aller à une page

La légende de la vue commence par le numéro de la page affichée, dans un
champ : « Page [3] sur 12 ». Taper un chiffre n'importe où dans la vue, ou
cliquer sur ce numéro, permet d'en taper un autre ; Entrée y va, Échap
annule.

Le numéro tapé est la **position de la page dans l'ordre actuel**, pas son
numéro dans le fichier d'origine. C'est la numérotation du fichier que
produira `Enregistrer sous…`, celle que la légende et chaque vignette donnent
en premier et que borne le « sur 12 » ; le numéro d'origine, donné en second
(« (page 5 du fichier) », « (était 5) »), peut ne plus désigner aucune page
après une suppression. Pendant la saisie, la barre de la vue le dit à la
place de ses raccourcis : « Numéro dans l'ordre actuel (1 à 12) ».

- Un numéro hors de portée (0, ou plus que le nombre de pages) et ce qui
  n'est pas un numéro (lettres, signe, virgule, champ vide) ne changent
  rien : la page reste affichée, le champ est encadré de rouge, son contenu
  sélectionné, et la barre dit pourquoi (« Aucune page ne porte ce numéro
  dans l'ordre actuel (1 à 12) »). Seuls comptent les chiffres de 0 à 9 ;
  les espaces autour et les zéros en tête sont ignorés.
- Le champ reprend le numéro de la page affichée dès qu'il perd le focus :
  après Entrée, après Échap, ou sur un clic ailleurs.
- Sur un clavier AZERTY, les chiffres de la rangée du haut demandent Maj ou
  le verrouillage des majuscules ; ceux du pavé numérique, non.

Pourquoi les chiffres plutôt que Ctrl+G : aucun chiffre n'est un raccourci
de l'application, alors que Ctrl+G est « rechercher le suivant » dans les
navigateurs et dans pdf.js, un sens que lui garde la recherche de texte
prévue au backlog (voir « Raccourcis du navigateur neutralisés »).

### Rotation

| Action | Clavier | Souris |
|---|---|---|
| Faire pivoter à droite (sens horaire) | R | bouton ↷ |
| Faire pivoter à gauche | Maj+R | bouton ↶ |

Dans la grille, la rotation porte sur les pages sélectionnées ; dans la vue
d'une page, sur la page affichée. Elle s'applique tout de suite, sans
confirmation (ADR 0004), et entre dans l'historique comme un déplacement ou
une suppression.

- Chaque page part de sa propre rotation, héritée de l'arbre des pages ou
  non, et le résultat est ramené dans 0..360 (ISO 32000-2, 7.7.3.3) : c'est
  `ops::rotate`, appelé côté Rust. L'interface ne calcule aucun angle.
- Le côté Rust réécrit le document en mémoire (en clair s'il était chiffré)
  et le garde : les pages sont ensuite dessinées et enregistrées à partir de
  ce document. Dès sa réponse, la vignette prend la forme de la page
  tournée, puis son image arrive ; la vue d'une page redessine la page de
  même. Ce qui s'affiche est donc le document qui sera enregistré, pas une
  image tournée par l'interface.
- Annuler une rotation demande la rotation inverse. Annuler ou refaire une
  rotation garde la sélection et le focus : aucune page ne change de place.
- Les rotations passent une par une : une rotation demandée pendant qu'une
  autre est en cours attend son tour. Jusqu'à la fin, déplacer, supprimer,
  annuler et refaire sont refusés (la barre d'état le dit), Enregistrer
  sous… attend, et une page en cours de rotation est estompée si l'attente
  se voit. Une touche maintenue ne fait pivoter qu'une fois.
- Réécrire le document prend un temps proportionnel à son contenu : moins
  de 0,4 s en build debug pour les fichiers de 1 à 11 Mio essayés du corpus,
  mais 3,6 s (0,6 s en release) pour `pdfjs/bug1978317.pdf` et ses 65 000
  objets.

Pourquoi R et Maj+R : ces touches ne servent à rien d'autre, ni dans la
grille ni dans la vue, et valent dans les deux. Sans Ctrl ni Alt, elles
évitent les raccourcis de WebView2, comme Ctrl+R pour recharger la page ou
Alt+flèches pour naviguer dans l'historique, que l'interface neutralise
(voir « Raccourcis du navigateur neutralisés »), ainsi que Ctrl+Alt+flèches,
qui fait pivoter l'écran avec certains pilotes graphiques. Ctrl+[ et Ctrl+],
la convention des lecteurs PDF de Chrome et d'Edge, demandent AltGr sur un
clavier AZERTY ; Ctrl+flèches reste libre pour déplacer le focus sans
changer la sélection, comme dans une liste.

### Fusion

`Fusionner` (Ctrl+M) ouvre le sélecteur de fichiers, plusieurs à la fois,
puis un bandeau au-dessus de la grille, jamais une boîte modale (ADR 0004),
qui demande quelles pages prendre de chaque fichier choisi ; les pages
choisies viennent, dans l'ordre des fichiers, à la suite des pages du
document. `Fusionner ici…`, dernière entrée du menu contextuel d'une
vignette, les insère devant la première page sélectionnée (le clic droit
sélectionne la vignette visée), ce qui couvre aussi le début du document.
Depuis la grille seulement : la vue d'une page ne change pas l'ordre.

Le bandeau a une ligne par fichier : son nom, son nombre de pages, un champ
et ce que le champ prend.

| Tapé | Pages prises |
|---|---|
| rien | toutes, dans l'ordre du fichier (le comportement d'avant le bandeau) |
| `1,3,5-8` | celles-là, dans cet ordre |
| `8-5` | 8, 7, 6, 5 : une plage à l'envers se lit à l'envers |

- **Les numéros sont ceux des pages du fichier**, à partir de 1, avec la
  syntaxe de la ligne de commande (`fyp pages`, `fyp merge --pages`) : la
  lecture (`ui/src/pagerange.ts`) suit `parse_pages` de
  `crates/fyp-cli/src/main.rs` règle pour règle et message pour message,
  et les deux parcourent la même table de cas,
  `tests/fixtures/page-ranges.tsv`. Les pages du document ouvert, elles, se
  choisissent dans la grille : elles y restent toutes, telles qu'affichées.
- **Le bandeau montre en permanence ce que la fusion ajouterait** (ADR 0004,
  point 6) : « 7 pages ajoutées à la fin : 3 de « B.pdf », 4 de
  « C.pdf » ; le document en aura 10. », ou « devant la page 2 » pour
  `Fusionner ici…`. Il suit ses champs et la grille : si la page visée
  change de place, le numéro suit ; si elle est supprimée, le bandeau le
  dit et la fusion est refusée en place, refus qui s'efface quand la page
  revient (Ctrl+Z).
- **Un refus s'affiche à côté de son champ, et rien n'est fusionné** : un
  numéro qui n'en est pas un (« numéro de page invalide : « abc » »), une
  page que le fichier n'a pas (« page 13 hors limites : le document a
  12 pages, numérotées de 1 à 12 », `0` compris), une page tapée deux fois
  (« la page 3 est demandée deux fois »). Entrée ramène alors le clavier
  au premier champ refusé. La ligne de commande, elle, prend deux fois une
  page tapée deux fois ; la fenêtre ne le propose pas pour l'instant
  (`docs/backlog-ui.md`).
- C'est un formulaire : Entrée dans un champ lance la fusion, son action par
  défaut empêchée, une soumission rechargerait la page et perdrait le
  document (`form-action 'none'`, ADR 0007). `Annuler` et Échap le ferment,
  ce qui ne perd rien ; ouvrir la vue d'une page le ferme aussi. Un seul
  bandeau de réglage à la fois : demander un découpage ferme celui de la
  fusion, et inversement.
- Côté Rust, le sélecteur répond chaque fichier choisi avec son nombre de
  pages, ou pourquoi il sera ignoré (`pick_merge_files`) : protégé par un
  mot de passe, illisible, refusé par le noyau ; le bandeau l'écrit à la
  place du champ. La fusion elle-même est `ops::merge_selected`
  (`merge_documents`, qui reçoit une liste de pages par fichier, `null`
  pour toutes), appelé avec le document gardé en mémoire, pris en entier,
  et chaque fichier lu de nouveau depuis le disque : le noyau reçoit des
  documents ouverts, pas des chemins (ADR 0004). Le côté Rust vérifie les
  listes à son tour, le fichier ayant pu changer depuis qu'il a été choisi,
  et refuse la fusion entière, sans rien réécrire, en nommant le fichier et
  la page ; le bandeau reste alors ouvert avec ce refus, jusqu'à ce qu'un
  champ change : un clic dans la grille ne l'efface pas. Le document est
  réécrit en mémoire comme pour une rotation, relu sans réparation, en
  clair s'il était chiffré ; le catalogue, les métadonnées et l'`/ID`
  restent ceux du document (`docs/architecture.md`, « Fusion »).
- Les pages ajoutées prennent des indices nouveaux, à la suite de celles du
  fichier, et entrent dans l'historique comme un déplacement : Ctrl+Z les
  retire de l'ordre sans rien demander au côté Rust, elles restent dans le
  document en mémoire, où l'enregistrement les laisse, et Ctrl+Y les rend.
  Elles sont sélectionnées, la première amenée en vue, et leur étiquette
  dit « (ajoutée) » plutôt que « (était N) » : elles n'ont pas de numéro
  dans le fichier ouvert. C'est `Enregistrer sous…` qui écrit le résultat.
- Une fusion attend son tour parmi les rotations, et les rotations demandées
  après l'attendent.
- Chaque fichier est ouvert sans mot de passe. Un fichier protégé par un mot
  de passe, un fichier illisible ou que le noyau refuse même après
  réparation est ignoré, avec un bandeau qui le nomme et dit pourquoi ; les
  autres sont fusionnés sans lui, et la barre d'état compte les pages
  ajoutées et les fichiers ignorés. Un fichier réparé à la lecture, ou
  chiffré avec un mot de passe utilisateur vide, est fusionné et annoncé de
  même, ses pages en clair ; un fichier signé l'est aussi, sa signature ne
  couvrant pas le document fusionné. Quand aucun fichier ne peut l'être, le bandeau
  le dit et rien ne change. Le mot de passe d'un fichier à fusionner n'est
  pas demandé (`docs/backlog-ui.md`).
- Une fusion ne perd rien : elle ne pose pas la question des modifications
  non enregistrées, à la différence de l'ouverture d'un autre fichier. Le
  temps qu'elle dure, le document compte comme non enregistré, comme
  pendant une rotation.

### Extraction et découpage

Deux façons de tirer de nouveaux fichiers du document sans y toucher : ni
l'une ni l'autre n'entre dans l'historique, ne modifie le document affiché,
ni ne déplace le point d'enregistrement. Ce qu'elles écrivent est une copie
de ce que la grille montre — les pages dans leur ordre, avec les rotations
appliquées jusque-là, sans les pages supprimées — et, comme
`Enregistrer sous…`, elles attendent la fin d'une rotation en cours pour que
le fichier écrit la contienne.

| Action | Où | Clavier |
|---|---|---|
| `Extraire la sélection…`, `Extraire…` | menu contextuel d'une vignette, barre de sélection | Ctrl+E |
| `Découper` | barre d'outils | Ctrl+D |

**Extraire la sélection…** écrit les pages sélectionnées, dans l'ordre de la
grille quel que soit l'ordre dans lequel elles ont été sélectionnées, dans le
fichier choisi par le sélecteur d'enregistrement ; le nom proposé est celui
du document suivi de `-extrait`. Sans sélection, l'action ne fait rien et ne
dit rien : il n'y a pas d'erreur à signaler. Depuis la grille seulement, comme
la fusion. Côté Rust, c'est la commande `save_document`, la même qu'un
enregistrement, avec son argument `extract` : la même liste d'indices de
pages passée à `ops::extract_pages`, le même fichier relu avant d'être
annoncé. Deux choses la distinguent d'un enregistrement : l'interface ne
retient pas le fichier écrit comme point d'enregistrement (`history.ts`), et
le côté Rust refuse d'écrire sur le fichier du document ouvert, ou sur le
dernier fichier écrit par `Enregistrer sous…`.

- **Le fichier du document ouvert n'est jamais remplacé par une
  extraction.** Choisi dans le sélecteur, Windows demande s'il faut
  remplacer un fichier existant, sans dire que c'est celui du document ;
  l'extraction est alors refusée avant toute écriture, et un bandeau le
  dit : « Extraction impossible : « rapport.pdf » est le fichier du
  document ouvert, qu'une extraction ne remplace jamais ; choisissez un
  autre nom. Rien n'a été écrit. » Sans ce refus, le fichier n'aurait plus
  gardé que les pages extraites, et la fenêtre aurait continué de tenir le
  document pour intact. Le même fichier atteint par un autre chemin (autres
  majuscules, détour par `dossier\..`, lien symbolique) est reconnu : quand
  le fichier choisi existe, les deux chemins sont comparés une fois rendus
  canoniques par le système (`fs::canonicalize`). Quand l'un des deux ne se
  rend pas canonique (un disque virtuel où Windows ne donne pas le chemin
  final d'un fichier), leurs formes absolues sont comparées sans tenir
  compte de la casse ; si elles diffèrent, on ne peut pas conclure, et
  l'extraction est refusée. C'est aussi le cas quand le fichier protégé
  n'est plus là où il était (déplacé ou renommé, peut-être vers le nom
  choisi) et que le fichier choisi existe ; un nouveau fichier, lui, est
  toujours écrit. Le bandeau nomme alors le fichier choisi, puis le
  document : « impossible de vérifier que « autre.pdf » n'est pas le
  fichier du document ouvert (« rapport.pdf ») … ». Le chemin du document est
  gardé absolu dès l'ouverture : un document ouvert par un chemin relatif
  en ligne de commande reste le même fichier quand un sélecteur change
  ensuite le dossier courant. Deux liens physiques vers un même fichier
  restent deux chemins (`docs/backlog-technique.md`).
- **Le dernier fichier enregistré n'est jamais remplacé par une
  extraction**, pour la même raison : après `Enregistrer sous…` vers
  `B.pdf`, la fenêtre tient le travail pour enregistré ; une extraction
  vers `B.pdf` l'aurait réduit aux pages extraites sans que rien ne le
  dise. Elle est refusée de même (« « B.pdf » est le fichier tout juste
  enregistré, qu'une extraction ne remplace jamais … »). Un nouvel
  `Enregistrer sous…` vers un autre fichier libère `B.pdf` ; une
  extraction, elle, ne compte pas comme un enregistrement.
- **Un autre fichier existant est remplacé**, comme par `Enregistrer
  sous…`, une fois accepté dans la question de Windows ; un fichier qui
  n'existe pas encore est créé. `Enregistrer sous…`, lui, peut toujours
  remplacer le fichier du document ouvert : c'est le document entier qu'il
  écrit, et le fichier écrit devient le point d'enregistrement.

**Découper** ouvre un bandeau au-dessus de la grille, jamais une boîte
modale (ADR 0004), qui règle le partage :

| Réglage | Effet |
|---|---|
| `toutes les N pages` | des fichiers de N pages, le dernier plus court si le compte n'est pas un multiple |
| `avant chaque page sélectionnée` | une coupure devant chaque page sélectionnée ; proposé seulement quand la sélection en donne au moins une, une coupure devant la première page ne produisant rien |

Le bandeau montre en permanence ce qu'il écrirait (« 3 fichiers : 5 + 5 + 2
pages. »), et suit la sélection et l'ordre tant qu'il est affiché (ADR 0004,
point 6). C'est un formulaire : Entrée dans le champ lance le découpage, son
action par défaut empêchée, une soumission rechargerait la page et perdrait
le document (`form-action 'none'`, ADR 0007). `Annuler` et Échap le ferment,
ce qui ne perd rien, à la différence de la question posée avant de perdre des
modifications, qu'Échap ne répond jamais. Ouvrir la vue d'une page le ferme
aussi : le découpage est un geste de la grille.

- Les parties sont des tranches de **l'ordre affiché**, pas des plages du
  fichier : le côté Rust reçoit une liste d'indices de pages par partie et
  les écrit une à une par `ops::extract_pages`, comme `fyp split`.
  `ops::split` du noyau, lui, prend des plages du fichier ; il ne peut pas
  servir ici, où une page a pu être déplacée ou supprimée.
- Les fichiers vont dans le dossier choisi par le sélecteur natif, nommés
  `<nom du document>_partie-01.pdf`, `_partie-02.pdf`, etc., numérotés à
  partir de 1 avec autant de chiffres qu'il en faut et jamais moins de deux,
  pour qu'un gestionnaire de fichiers, qui trie les noms comme du texte, les
  liste dans l'ordre. (La ligne de commande nomme les siens autrement,
  d'après les pages de chaque partie : `docs/backlog-ui.md`.)
- **Aucun fichier existant n'est remplacé.** Les noms sont d'abord
  confrontés au dossier ; si l'un est pris, rien n'est écrit et le bandeau
  nomme les fichiers en travers (trois au plus, le reste compté). Une
  partie qui porterait le nom du fichier du document ouvert ou du dernier
  fichier enregistré est refusée avec les mots de l'extraction, qui
  conseillent alors un autre dossier : le nom des parties vient du
  document. Toutes les
  parties sont construites et relues sans réparation avant que la première
  ne soit écrite : une partie que le noyau refuse laisse le dossier tel
  quel. Des parties qui pèseraient ensemble bien plus que le document ne
  le justifie (huit fois sa taille par partie, plus 2 Gio, comme
  `fyp split`) sont refusées de même : « les fichiers du découpage
  pèseraient plus de 2432 Mio au total, bien plus que ce document ne le
  justifie ; rien n'a été écrit ». Seules les premières parties tenant dans
  1 Gio attendent en mémoire ; les autres sont reconstruites à leur tour
  d'écriture, et relues de nouveau. Chaque fichier est ensuite écrit comme
  un enregistrement, et ne prend son nom que s'il est encore libre (un lien physique, qui refuse en
  une seule opération un fichier apparu entre-temps).
- **Un découpage arrêté au milieu** ne peut plus l'être que par le disque
  (plein, retiré), par un fichier apparu entre la vérification des noms
  et l'écriture, ou par une partie reconstruite qui ne se relirait plus
  (le noyau la construit à l'identique : cela n'arrive pas). Les parties déjà écrites restent, chacune complète ; la
  partie en cours ne laisse rien, ni temporaire ; les suivantes ne sont pas
  écrites. Le bandeau les compte : « découpage arrêté : 2 parties sur 6
  déjà écrites, complètes, dans D:\\… ; « doc_partie-03.pdf » : écriture
  impossible (…) ». Arrêté à la première partie, il dit qu'aucun fichier
  n'a été écrit.
- Un refus, quel qu'il soit — « 0 », un nombre qui n'en est pas un, plus de
  pages que le document n'en a, un nom déjà pris, des parties trop
  lourdes — s'affiche **dans le
  bandeau**, qui reste ouvert : c'est le dossier ou le nombre qui doit
  changer. Rien n'est écrit dans ces cas.
- À la fin, un bandeau et la barre d'état disent combien de fichiers ont été
  écrits et où (« 3 fichiers écrits dans D:\\… : de « doc_partie-01.pdf » à
  « doc_partie-03.pdf ». »).
- Un document chiffré est extrait et découpé **en clair**, comme il est
  enregistré ; l'extraction le dit dans un bandeau. Un document signé donne
  un rappel après l'une comme après l'autre.

Pourquoi Ctrl+E et Ctrl+D : ces combinaisons ne servent nulle part ailleurs,
ni dans les raccourcis du navigateur que l'interface neutralise (WebView2 n'a
ni favoris ni barre d'adresse, voir « Raccourcis du navigateur neutralisés »),
ni dans le clavier de l'application. Ctrl+K reste réservé à la palette de
commandes (ADR 0004).

### Signets et liens

Depuis le 24 décembre 2026 (session v0.6.0-B), la fenêtre lit les signets
et les liens que le noyau sait lire (`fyp_core::navigation`) :

- **Le panneau des signets**, à gauche de la fenêtre, montre un signet par
  ligne, en retrait selon son niveau (le retrait cesse de croître au
  douzième niveau, pour qu'un titre reste lisible). Il est absent, son
  bouton `Signets` aussi, quand le document n'en a pas. Le bouton ou F6 le
  replie et le rouvre, dans la grille comme dans la vue d'une page ; c'est
  un état de la fenêtre, gardé d'un document à l'autre. Les titres perdent
  leurs caractères de contrôle et de direction d'écriture (qui pourraient
  cacher ou réordonner ce qui est montré), et sont coupés à 300 caractères.
  Après une fusion, les signets des fichiers ajoutés suivent ceux du
  document.
- **Un clic sur un signet** montre sa page dans la vue d'une page, ouverte
  au besoin. La page est cherchée dans l'ordre affiché : déplacée, elle est
  trouvée à sa nouvelle place ; supprimée, la barre d'état le dit et rien
  ne bouge. La vue de destination (zoom, position dans la page) n'est pas
  appliquée : on arrive sur la bonne page, au zoom en cours.
- **Les liens de la page affichée** sont des zones posées sur son image,
  invisibles jusqu'au survol (contour, curseur main) ; leur bulle dit où
  ils mènent. Le côté Rust les donne en fractions de la page telle qu'elle
  est montrée (sa `/CropBox` dans sa `/MediaBox`, `/Rotate` appliqué) :
  elles suivent le zoom d'elles-mêmes, et une page tournée les déplace.
  `/Rotate` est lu comme PDFium le lit pour dessiner la page (un réel
  tronqué, des quarts de tour entiers : `-45` ne tourne pas, `-135` fait
  trois quarts). La vue ne demande les liens que de la page affichée, une
  fois par page. Une page agrandie se fait glisser aussi depuis un lien :
  la page ne suit le pointeur qu'au-delà de 4 pixels, et un appui qui a
  déplacé la page ne suit pas le lien.
- **Un lien interne** mène à sa page, comme un signet.
- **Un lien web** (`http`, `https`, `mailto`) ne s'ouvre jamais au clic : un
  bandeau montre d'abord le site où il mène, mis à part, puis l'adresse
  complète. Le site est le nom enregistré, sans ce qui pourrait le
  déguiser : le nom d'utilisateur avant `@`, le port, les sous-domaines
  (`https://banque.fr.autre-site.com/` mène à `autre-site.com`), les
  échappements `%XX` de l'ASCII ; une adresse IP est montrée entière. Le
  nom montré n'a que de l'ASCII visible : un nom en Punycode (`xn--…`)
  reste tel quel, et un caractère d'une autre écriture reste en `%XX`
  (`https://%D0%B0pple.com/` montre `%d0%b0pple.com`, pas un « аpple »
  cyrillique qu'on prendrait pour `apple.com`), de même qu'un caractère de
  direction ou invisible ; seuls les points d'autres écritures (`。`, `．`,
  `｡`), que le navigateur lit comme des points, en deviennent
  (`ui/src/navigation.ts`). Seul le bouton
  « Ouvrir dans le navigateur » (« Ouvrir dans la messagerie » pour
  `mailto`) l'ouvre ; `Fermer` ou Échap ferment le bandeau sans rien ouvrir.
- **L'ouverture** passe par la commande `open_link`, qui revérifie
  l'adresse quoi que la page envoie (`http`, `https`, `mailto`, ASCII
  visible, 8 Kio au plus ; `javascript:`, `file:` et le reste refusés ;
  une adresse web sans site et un courriel qui demande une pièce jointe
  aussi, voir ci-dessous) puis la confie au système d'un seul appel
  (`ShellExecuteExW`, par
  `tauri-plugin-opener` appelé depuis Rust seulement), jamais à un
  interpréteur de commandes qui relirait `%`, `&` ou `|`. Windows bâtit
  ensuite la ligne de commande du programme associé au schéma, souvent
  `"…" "%1"` : un `"` de l'adresse peut y fermer les guillemets, mais le
  refus des espaces garde tout le reste dans le même argument, si bien
  qu'aucune option ne s'y glisse. La page n'a aucune permission du module.
  Hors de Windows, l'ouverture est refusée avec un message.
- **Une adresse web sans site** (`http:///C:/x`, `https://:443/`,
  `http://moi@/`) n'est pas suivie : le bandeau n'aurait aucun site à
  montrer, et de `http:///C:/x` un navigateur saute les barres et prend le
  mot suivant (`c`) pour site. L'hôte se lit comme dans le bandeau
  (`has_host`, `src/links.rs`).
- **Un `mailto:` n'emporte que ce qui écrit un message** : `to`, `cc`,
  `bcc`, `subject`, `body`, `keywords`, `in-reply-to`, `references`
  (RFC 6068). Certaines messageries ont lu `attach=` ou `attachment=` comme
  un fichier de la machine à joindre : une adresse qui le demande, même
  déguisé (casse, `%XX` une ou plusieurs fois, glissé dans un autre champ),
  est refusée entière plutôt que réécrite, pour que l'adresse ouverte reste
  celle du fichier ; de même tout autre paramètre, tel qu'il est écrit dans
  la requête, et une adresse encodée plus de quatre fois sur elle-même. Un
  courriel dont le texte cite une adresse web portant
  `?attachment=…` est donc refusé aussi.
- **Une cible non suivie** (action `/Launch`, adresse `javascript:`,
  destination introuvable…) reste visible : signet grisé, lien sans effet,
  la raison dans sa bulle et, au clic, dans la barre d'état.
- **Échap** ferme le bandeau d'un lien sans l'ouvrir et rend le focus à ce
  qui l'avait (la page affichée, un signet).

### Modifications non enregistrées

Le document est **modifié** quand ce qu'`Enregistrer sous…` écrirait n'est
pas sur le disque : l'ordre des pages, ou la rotation d'une page, diffère du
fichier tel qu'il a été ouvert, ou tel qu'il a été enregistré en dernier.
C'est le contenu qui compte, pas le chemin suivi (`history.ts`, `modified`) :

- annuler jusqu'à revenir à l'état d'origine rend le document intact ;
- une rotation suivie de la rotation inverse, plutôt que de Ctrl+Z, le rend
  intact aussi : le côté Rust a réécrit le document deux fois, mais ses pages
  sont celles du fichier, et l'enregistrement réécrit de toute façon le
  fichier entier ;
- `Enregistrer sous…` le rend intact, quel que soit le fichier écrit : ce
  qu'il enregistrerait est sur le disque. Le document en mémoire reste le
  fichier ouvert, sous son nom, et une modification faite après, ou
  l'annulation d'une modification faite avant, le rend modifié de nouveau ;
- une réparation à l'ouverture ou un chiffrement que l'enregistrement ne
  reporte pas ne sont pas des modifications : ils sont annoncés par leurs
  bandeaux ;
- une rotation en cours, dont le résultat n'est pas encore connu, compte
  comme non enregistrée le temps qu'elle dure (`unsaved`).

Le nom du document, dans la barre d'outils, porte en dessous « modifié » tant
que c'est le cas, dans la couleur du texte (`--text`, aucun rôle ajouté). Le
titre de la fenêtre ne le dit pas : il ne prend même pas le nom du document
(`docs/backlog-ui.md`).

Perdre ces modifications demande d'abord. Trois chemins les perdaient sans
un mot ; les deux qui existent sont couverts, le troisième n'existe pas :

- **fermer la fenêtre** : la croix, Alt+F4 et le menu du système. La
  demande passe par le côté Rust, seul à voir la fermeture :
  `on_window_event` de Tauri reçoit `CloseRequested` avec un `api` dont
  `prevent_close` garde la fenêtre ouverte, sans `unsafe`. L'interface lui
  dit à chaque changement si le document porte des modifications
  (`document_modified`) ; sur ce mot seul, la fermeture est refusée et
  l'événement `fyp://close-requested` porté à l'interface, qui pose la
  question. Elle ferme elle-même la fenêtre une fois la question réglée
  (`close_window`, qui appelle `destroy` : `close` relancerait
  `CloseRequested`). Un document intact se ferme sans rien demander, y
  compris quand l'interface ne répondrait plus ; si l'interface ne peut pas
  être prévenue, la fenêtre se ferme plutôt que de rester ouverte pour de
  bon ;
- **ouvrir un autre fichier** : Ctrl+O, le bouton `Ouvrir`, un dépôt de
  fichier. L'interface pose la question avant d'ouvrir. Le mot de passe
  tapé pour un fichier chiffré poursuit une ouverture déjà choisie : il ne
  redemande pas ;
- **un fichier passé en ligne de commande** n'est lu qu'au lancement, avant
  toute modification ; lancer l'application une seconde fois avec un fichier
  ouvre une seconde fenêtre, dans un second processus, sans toucher à la
  première. Ce cas n'existe pas.

La question est un bandeau au-dessus de la grille, pas une boîte modale :
l'ADR 0004 veut pour l'irréversible un arrêt explicite en place, à
confirmation active, et c'est le seul endroit où une boîte se serait
justifiée. Ce qui empêche réellement la fermeture n'est pas le bandeau, mais
le refus du côté Rust, qui le précède : la fenêtre ne se ferme que sur la
demande de l'interface. Le bandeau nomme le document et ce qu'on allait
faire (« « nom.pdf » a des modifications non enregistrées. Les enregistrer
avant de fermer 4YouPDF ? », « … avant d'ouvrir « autre.pdf » ? »), et offre
trois issues, jamais deux :

| Bouton | Effet |
|---|---|
| `Enregistrer sous…` | le sélecteur de fichiers ; le fichier écrit, la fermeture ou l'ouverture se fait ; sélecteur annulé ou écriture ratée, rien d'autre ne se passe, la question est à reposer |
| `Fermer sans enregistrer`, `Ouvrir sans enregistrer` | l'action, telle quelle |
| `Annuler` | rien : le document reste, avec ses modifications et son historique |

Le clavier va sur `Annuler` : Entrée pressée par réflexe ne perd rien. Le
bandeau n'a pas de croix, ne disparaît ni sur un clic ailleurs ni sur Échap,
et une seconde demande (Alt+F4 de nouveau, un autre dépôt) le remplace par
la question correspondante : une seule à la fois. Ouvrir un autre document
le remplace avec les autres bandeaux. On peut continuer à travailler pendant
qu'il est affiché.

### Raccourcis du navigateur neutralisés

wry laisse actifs les raccourcis de navigateur de WebView2 : F5 rechargeait
la page de l'interface, et les modifications non enregistrées disparaissaient
sans un mot avec l'historique d'annulation (un fichier passé en argument
était rouvert tel qu'il est sur le disque) ; Ctrl+P imprimait l'interface.
wry sait les couper tous (`with_browser_accelerator_keys`), mais Tauri 2.11
ne transmet pas ce réglage, et atteindre `AreBrowserAcceleratorKeysEnabled`
autrement passerait par un appel COM `unsafe`, interdit dans le dépôt.
L'interface les neutralise donc (`ui/src/shortcuts.ts`) : un écouteur de
`keydown`, posé sur la fenêtre en phase de capture, empêche l'action par
défaut de chaque raccourci de la liste avant tout autre écouteur.

| Ce que ferait WebView2 | Touches neutralisées |
|---|---|
| Recharger la page, avec ou sans le cache | F5, Maj+F5, Ctrl+F5, Ctrl+R, Ctrl+Maj+R ; touche Actualiser du clavier, seule, avec Maj ou avec Ctrl |
| Imprimer | Ctrl+P ; Ctrl+Maj+P, l'impression par la boîte de dialogue du système dans Chromium |
| Chercher dans la page | Ctrl+F, Ctrl+G, Ctrl+Maj+G, F3, Maj+F3 |
| Zoomer, déjà coupé ici par la configuration (plus bas) ; la vue d'une page leur donne son zoom (« Zoom ») | Ctrl+plus, Ctrl+Maj+plus, Ctrl+moins, Ctrl+Maj+moins, Ctrl+0 ; Ctrl avec plus, moins ou 0 du pavé numérique |
| Revenir en arrière, avancer | Alt+←, Alt+→ ; touches Précédent et Suivant du clavier |
| Navigation au curseur | F7 |
| Téléchargements | Ctrl+J |
| Outils de développement | F12, Ctrl+Maj+I, Ctrl+Maj+J, Ctrl+Maj+C |

La liste reprend le tableau des raccourcis que coupe
`AreBrowserAcceleratorKeysEnabled` dans la documentation de WebView2
(« Differences between Microsoft Edge and WebView2 »), avec ses Ctrl++,
Ctrl+- et Ctrl+0 sous les formes que leur donne Chromium (avec Maj, au pavé
numérique). S'y ajoutent F12, que nomme la référence de
`AreBrowserAcceleratorKeysEnabled` hors de ce tableau, et Ctrl+Maj+P ; Échap
en est retiré : la vue d'une page s'en sert, et le navigateur ne fait
qu'arrêter avec lui une page en cours de chargement. Les autres raccourcis
de ce document sont coupés dans WebView2, comme Ctrl+S ou Ctrl+O, ou sans
objet ici, sauf F6 et Maj+F6 (« Focus Next Pane », « Focus Previous
Pane »), que ce document dit actifs en hébergement fenêtré, celui de wry :
ils restent hors de la liste (`docs/backlog-ui.md`), F6 étant depuis la
session v0.6.0-B la touche du panneau des signets (« Signets et liens »),
que l'application reçoit et dont elle empêche l'action par défaut. Un raccourci qui
agirait encore malgré tout s'ajoute à `BROWSER_SHORTCUTS`.

- **Neutraliser n'est pas abandonner.** Seule l'action du navigateur est
  empêchée : l'événement poursuit son chemin jusqu'aux écouteurs de
  l'application, et chaque touche de la liste reste libre pour une commande
  à venir, sauf celles des outils de développement (plus bas). Ctrl+plus,
  Ctrl+moins et Ctrl+0 ont reçu le zoom de la vue d'une page (« Zoom ») ;
  deux besoins attendent encore (`docs/backlog-ui.md`) : Ctrl+F, F3 et
  Ctrl+G, la recherche de texte ; Ctrl+P, l'impression du document.
- **Les touches de l'application ne sont pas dans la liste**, hors celles
  du zoom, qui y sont pour ce que ferait WebView2 et que la vue d'une page
  reprend à sa suite : ni Ctrl+O, Ctrl+S, Ctrl+Z, Ctrl+Y ou Ctrl+A, ni F4,
  F6, les chiffres de la vue, R, Maj+R, Échap, Suppr, Retour arrière ou les
  flèches. Un raccourci n'est reconnu
  qu'avec exactement ses modificateurs : R et Maj+R font toujours pivoter
  quand Ctrl+R est neutralisé, les chiffres restent à la vue quand Ctrl+0
  l'est, et AltGr, que Windows signale comme Ctrl+Alt, tape toujours « @ »
  ou « € », dans un mot de passe comme ailleurs. Alt avec une touche de
  fonction reste à Windows (Alt+F4 ferme la fenêtre). `ui/tests/shortcuts.test.ts`
  le vérifie touche par touche. Dans la grille, Alt+← et Alt+→ déplacent
  pourtant la sélection comme ← et →, le traitement des flèches ne regardant
  pas Alt : une commande sur ces touches demandera d'abord de corriger ce
  point (`docs/backlog-ui.md`).
- **Reconnus par leur code de touche virtuelle de Windows** (`keyCode`),
  comme les reconnaît Chromium, sur lequel WebView2 est construit : `key`
  les manquerait sur une disposition non latine, et `code`, une position sur
  un clavier américain, prendrait d'autres touches pour eux en Bépo ou en
  Dvorak.
- **Outils de développement neutralisés dans tous les builds.** wry les
  coupe déjà en release, mais le build qu'on essaie doit se comporter comme
  celui qu'on livre. Leurs raccourcis sont les seuls que le filtre arrête en
  plus d'en empêcher l'action par défaut. Il arrête aussi ce que Tauri prend
  pour Ctrl+Maj+I : dans un build de développement, Tauri ajoute à la page un
  écouteur qui ouvre les outils sur Ctrl et Maj tenus avec la touche placée
  comme I sur un clavier américain, quels que soient les autres
  modificateurs et la disposition (AltGr+Maj+I, Win+Ctrl+Maj+I, Ctrl+Maj+D en
  Bépo), sans regarder l'action par défaut. Arrêter ces touches n'empêche
  pas ce qu'elles tapent. Constaté le 14 septembre 2026 par DevTools : sans
  cet arrêt, chacune de ces touches ouvrait les outils. Un build de
  développement garde deux autres chemins vers eux, le clic droit
  (« Inspecter ») du menu contextuel natif et le port de débogage de
  WebView2, ouvert par `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`. La release
  les ferme côté Rust : la feature `devtools` de tauri reste absente, ce
  qu'un test vérifie, `src/main.rs` retire la variable de l'environnement
  et un script d'initialisation ferme le menu natif. Le menu est, avec le
  titre « — DEV », l'une des deux différences visibles entre les deux
  builds, et la variable, l'écart hors de la vue (voir « Fenêtre durcie »
  et « Construire et lancer »).
- **Le zoom reste d'abord à la configuration.** Tauri garde le zoom de
  WebView2 coupé (`zoomHotkeysEnabled`, faux par défaut) : Ctrl+molette,
  pincement et, d'après la documentation de WebView2, Ctrl+plus et
  Ctrl+moins. Un test de `src/main.rs` vérifie qu'aucune fenêtre ne
  l'active, ni dans `tauri.conf.json`, ni dans `tauri.bundle.json`, ni dans
  un fichier de configuration propre à Windows. La liste garde les touches
  de zoom pour le jour où ce réglage changerait, et la vue d'une page leur
  donne sa commande ; la molette n'y est pas : l'intercepter sur tout le
  document demanderait un écouteur non passif que chaque défilement de la
  grille attendrait. La vue d'une page écoute la sienne, non passive, sur
  elle seule, et y prend Ctrl+molette (« Zoom »).
- **Mesuré.** La documentation de WebView2 annonce que ses raccourcis
  passent avant la page. Le 14 septembre 2026, avec le runtime WebView2
  152.0.4191.66, F5, F12 et F3 envoyés comme messages de fenêtre à WebView2
  arrivaient d'abord à la page : ils rechargeaient l'interface, ouvraient
  les outils de développement ou la barre de recherche, sauf quand la page
  empêchait leur action par défaut. Ce n'était pas une vraie touche. Les
  combinaisons avec Ctrl ou Alt, dont Ctrl+R et Ctrl+P, n'ont pas pu être
  envoyées ainsi : elles restent à essayer au clavier, et le même essai
  (F5, Ctrl+R, Ctrl+P) dira après chaque mise à jour de WebView2 si c'est
  toujours vrai.
- **Le menu contextuel natif de WebView2**, hors des vignettes, avec
  « Actualiser » et « Imprimer », est fermé en release par le script
  d'initialisation de `src/main.rs`, et gardé dans un build de
  développement pour son « Inspecter » (voir « Fenêtre durcie »).
  `docs/backlog-ui.md` n'en garde qu'un menu d'édition propre à
  l'application pour les champs de texte, si le besoin apparaît.

### Fenêtre durcie

Le 19 septembre 2026, la fenêtre a reçu quatre mesures, décidées et
justifiées ligne par ligne par l'ADR 0007, et tenues par des tests de
`src/main.rs` (voir « Tests ») : une CSP stricte, des permissions réduites
à ce que l'interface appelle, une release sans outils de développement,
une release sans menu contextuel natif.

- **La CSP** (`tauri.conf.json`, `app.security.csp`), une directive par
  ligne à partir de `default-src 'none'`, n'admet que `main.js` et
  `styles.css` (`'self'`), les images `data:` des vignettes et de la vue
  d'une page, et l'IPC de Tauri (`connect-src ipc: http://ipc.localhost`,
  servi dans le processus, jamais par le réseau) ; `base-uri` et
  `form-action` sont à `'none'`. Ni `'unsafe-eval'` ni `'unsafe-inline'` :
  l'interface ne pose que des propriétés CSSOM (`menu.style.left = …`), que
  la CSP n'interdit pas, et la page d'attente de `build.rs` est passée d'un
  attribut `style=` à un élément `<style>`, auquel Tauri donne un nonce.
  L'ancienne CSP (ADR 0006, `default-src 'self'`) admettait
  `'unsafe-inline'` sans besoin et, faute de `connect-src`, refusait l'IPC à
  chaque lancement, rabattu sur `postMessage` avec un avertissement. Pas de
  `devCsp` : le build d'essai tourne sous la politique du build livré.
  `freezePrototype: true` (Tauri gèle `Object.prototype` avant tout script
  de la page ; l'interface n'assigne jamais de propriété héritée) et
  `withGlobalTauri: true` (`ui/src/api.ts` lit `window.__TAURI__`, sans
  Node.js ni npm) sont gardés. La CSP ne régit pas la navigation de la
  fenêtre elle-même (`on_navigation`, `docs/backlog-technique.md`).
- **Les permissions** (`capabilities/default.json`, fenêtre `main`) sont
  `core:event:allow-listen`, pour la fermeture refusée et le glisser-déposer,
  que Rust émet, et une permission par commande de `src/main.rs`, chacune
  définie avec sa raison dans `permissions/commands.toml`, que tauri-build
  lit comme manifeste de l'application : dès qu'il existe, une commande sans
  permission est refusée à la page. `core:default` et `dialog:default`, des
  ensembles entiers que la page n'appelait jamais, sont retirés ; les
  sélecteurs de fichiers sont ouverts côté Rust (`app.dialog()`), où le
  plugin reste initialisé. La page ne peut plus émettre d'événement
  (`event.emit`) : l'interface n'émet jamais. `core:window:allow-set-title`
  n'est pas accordé, à dessein : `setTitle` reste refusé comme avant
  (`docs/backlog-ui.md`, « le titre de la fenêtre ne prend pas le nom du
  document »), parce que l'accorder ferait entrer le nom du document dans
  le titre sans le suffixe « — DEV » de `window_title` ; c'est la correction
  de ce bug, une session à part.
- **Les outils de développement** restent hors de la release : la feature
  `devtools` de tauri est absente (`Cargo.toml`, `features = []`), aucun
  `open_devtools(` n'apparaît dans `src/`, et un test le garde ; sans la
  feature, wry pose `SetAreDevToolsEnabled(false)` hors `debug_assertions`.
  Restait `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` : WebView2 lit les
  variables d'environnement, puis le registre, et ajoute les arguments
  trouvés à ceux de l'application, si bien que `--remote-debugging-port=…`
  ouvrait le port de débogage du build release (mesuré le 19 septembre
  2026). `main()` la retire de l'environnement avant que WebView2 ne
  démarre, en release seulement (`keeps_webview2_browser_arguments()` vaut
  `cfg!(debug_assertions)`) ; mesuré après sur `target/release/fyp-app.exe`,
  port fermé, application démarrée normalement. La surcharge par le
  registre (`AdditionalBrowserArguments`) et les autres variables
  `WEBVIEW2_*` ne sont pas neutralisées : `docs/backlog-technique.md`, avec
  la condition qui rouvrirait le sujet.
- **La fenêtre ne navigue jamais** (session v0.6.0-B, ADR 0006) : un
  `on_navigation` n'admet que l'origine de l'interface
  (`http://tauri.localhost` sous Windows, `tauri://localhost` ailleurs),
  sans port ni nom d'utilisateur, et un `on_new_window` refuse toute autre
  fenêtre (`window.open`, `target="_blank"`). Un lien web passe par
  `open_link`, jamais par la fenêtre (« Signets et liens »).
- **La fenêtre ne télécharge rien** (session v0.6.1-C) : `on_navigation` ne
  voit pas un téléchargement, et un lien `<a download>` cliqué par un script
  de la page écrivait dans Téléchargements sans rien demander. Un
  `on_download` les refuse tous.
- **La page n'a aucun sélecteur de fichiers du navigateur** (session
  v0.6.1-F) : `showSaveFilePicker`, `showOpenFilePicker` et
  `showDirectoryPicker` écrivaient ou lisaient sans commande Rust, sans
  qu'`on_download` les voie. `BROWSER_ARGUMENTS` (`src/main.rs`) coupe la
  fonction `FileSystemAccessLocal` de Blink : elles n'existent plus dans la
  page, ni dans un cadre qu'elle crée. Donner des arguments remplace ceux de
  wry : la constante répète son `--disable-features`, à comparer à chaque
  mise à jour de wry, et laisse de côté `--autoplay-policy`, l'interface ne
  jouant rien. Un champ `<input type="file">` ouvrirait encore la
  boîte de lecture du système ; l'interface n'en a pas et il n'écrit rien.
  `window.print()` ouvrirait l'aperçu d'impression : ces deux restes sont
  dans `docs/charte.md` (« Manque »). WebView2 refuse un profil déjà ouvert avec
  d'autres arguments : de deux copies dont les arguments diffèrent, sur le
  même profil, la seconde n'affiche pas sa fenêtre.
- **Aucun script de la page n'atteint le réseau par le navigateur**
  (session v0.6.1-F). La
  CSP et `on_navigation` ne suffisaient pas : WebRTC lui échappe, et une
  navigation ou un cadre refusés, une préconnexion ou un préchargement
  ouvraient quand même une connexion avant d'être arrêtés (mesuré sur la
  boucle locale). `BROWSER_ARGUMENTS` lui retire tout hôte, par nom, par
  adresse ou par un proxy de la machine (`--host-resolver-rules`), et
  interdit l'UDP à WebRTC (`--webrtc-ip-handling-policy`). L'interface et
  les commandes, servies à l'intérieur du processus, n'en dépendent pas.
  Le cas du proxy a été mesuré une fois, hors de `navigation.py`
  (`docs/sessions/v0.6.1-F-tests.md`). La même règle arrête des demandes que
  WebView2 faisait pour lui-même, notamment à `config.edge.skype.com` et
  `edge.microsoft.com` (session v0.6.1-G). Windows seulement : ailleurs, ces
  arguments sont ignorés.
- **WebView2 ne se connecte pas au compte Microsoft** (session v0.6.1-H) :
  dès le deuxième lancement sur un même profil, son processus principal
  chargeait `oneauth.dll` et ouvrait une connexion que la règle des hôtes ne
  voit pas. Quatre fonctions ajoutées au `--disable-features` de
  `BROWSER_ARGUMENTS` l'empêchent. En version 159, `msOneAuthWAM` et
  `msForceOneAuthWAM` suffisent, ensemble ; les deux autres viennent
  d'un utilisateur de la version 158. Si l'une des deux premières cessait
  d'agir, les deux autres aggraveraient les choses : la connexion partirait
  dès le premier lancement (mesuré). Aucune n'est documentée : relancer
  `tools/ui_smoke/own_traffic.py` quand WebView2 change de version. Windows
  seulement.
- **Un plantage n'envoie pas de rapport à Microsoft** (session v0.6.1-G) :
  les rapports partent d'un processus à part (`crashpad-handler`), qui
  ignore la règle des hôtes. `BROWSER_ARGUMENTS` porte
  `--edge-webview-disable-crash-reporting=1`, l'argument que WebView2 donne
  lui-même à son navigateur quand une application active
  `IsCustomCrashReportingEnabled`, réglage que wry n'expose pas. La valeur
  compte : sans `=1`, rien ne change, et `--disable-breakpad` ou
  `--disable-crash-reporter` non plus. L'argument n'est pas documenté :
  relancer `tools/ui_smoke/crash_reports.py` quand WebView2 change de
  version. Les copies de mémoire restent dans le profil
  (`EBWebView\Crashpad\reports`). Un plantage que Windows traite lui-même,
  sans WebView2, n'a pas été essayé. Windows seulement.
- **Le menu contextuel natif** de WebView2 ne s'ouvre jamais en release :
  `src/main.rs` injecte par `initialization_script` la constante
  `NO_NATIVE_CONTEXT_MENU`, un écouteur de `contextmenu` posé sur la fenêtre
  en phase de capture, avant les scripts de la page et à chaque chargement,
  qui empêche l'action par défaut où que tombent le clic droit, la touche
  Menu ou Maj+F10. Le menu des vignettes continue de fonctionner : `main.ts`
  écoute `contextmenu` sur la grille sans regarder `defaultPrevented`. Rien
  côté natif : Tauri 2.11 ne transmet pas `with_default_context_menus` de
  wry, et l'atteindre par `with_webview` demanderait un appel COM `unsafe`,
  interdit. Conséquence assumée : les champs de texte (mot de passe, numéro
  de page) perdent le menu couper/copier/coller de WebView2, Ctrl+X, Ctrl+C
  et Ctrl+V y fonctionnant toujours (`docs/backlog-ui.md`). Que le menu ne
  s'ouvre pas sur le build release n'est pas vérifié par script, son port
  de débogage étant fermé : c'est la checklist manuelle, sur ce build.

Le menu natif, gardé dans un build de développement, est avec le titre
« — DEV » l'une des deux différences visibles entre les deux builds, et la
variable de débogage, gardée elle aussi, l'écart hors de la vue (voir
« Construire et lancer ») ; le test
`a_release_build_alone_closes_the_native_menu_and_the_debugging_port`
vérifie que la release seule injecte le script et retire la variable.

## Tests

`cargo test -p fyp-app` : description des fixtures (pages, réparation,
chiffrement, mot de passe faux), ouverture ratée qui laisse le document en
cours ouvert, enregistrement d'un réordonnancement, extraction d'une
sélection (l'ordre demandé, les rotations appliquées, le document laissé
tel quel ; jamais sur le fichier du document ouvert, qu'on l'atteigne par
le même chemin, d'autres majuscules sous Windows ou un détour par un
dossier, alors qu'un autre fichier existant est remplacé), découpage (un
fichier par partie, tranches de l'ordre affiché ; parties nommées d'après
le document et numérotées ; aucun fichier existant remplacé, et rien
d'écrit dans ce cas ; découpage refusé sans rien écrire : partie vide,
plus de parties que de pages, page inexistante ou donnée deux fois,
dossier qui n'en est pas un, parties trop lourdes ; parties au-delà de
1 Gio reconstruites à l'identique), rotation (relative à la
rotation de chaque page, héritée ou non, ramenée dans 0..360, enregistrée ;
document chiffré tourné en clair ; rotation refusée sans effet ; rotation
appliquée seulement au document qu'elle vise, jamais à un fichier ouvert
entre-temps), fermeture refusée seulement tant que l'interface déclare le
document modifié (un document ouvert ou fermé ne l'est plus ; une ouverture
ratée garde les modifications ; l'interface injoignable, la fenêtre se
ferme), fusion des pages choisies de trois documents (celles de
chaque fichier dans l'ordre tapé, à l'envers pour l'un, relues sans
réparation, puis enregistrées dans l'ordre de la grille avec la rotation ;
liste refusée en entier, sans rien réécrire, pour une page demandée deux
fois, hors limites, une liste vide ou pas autant de listes que de
fichiers ; fichier ignoré qui garde sa liste pour lui ; fichiers choisis
comptés, ou dits ignorés et pourquoi), emplacements de PDFium (un paquet
ne cherche jamais dans le dépôt dont il vient), dossier `data` qui rend une
copie portable, configuration (fenêtre ouverte par l'application, pas de
version propre, zoom de WebView2 laissé coupé ; CSP stricte, présente et
sans `'unsafe-eval'`, `'unsafe-inline'` ni source distante ; permissions
exactement celles de l'interface, chaque commande de `generate_handler!`
définie dans `permissions/commands.toml` avec sa raison ; feature
`devtools` absente et aucun `open_devtools` ; script du menu contextuel et
variable de débogage réservés à la release, selon le profil sous lequel les
tests tournent),
le protocole du processus de rendu (chaque trame relue comme écrite ;
trames hostiles refusées sans panique : longueur énorme, dimensions fausses,
trame tronquée, genre ou version inconnus, octets au hasard), le service de
rendu contre de faux travailleurs en mémoire (mort pendant un dessin puis
relance, document et mot de passe renvoyés ; silence passé le délai ;
mensonges ; page ou ouverture refusée après deux chutes ; rendu coupé après
trop de relances ; fermeture, y compris pendant une demande),
et, par `tests/render_worker.rs`, le vrai exécutable en mode travailleur :
refus d'une autre version, arrêt quand son entrée se ferme et sur ce qui
n'est pas le protocole, bibliothèque absente dite ; puis, quand
`app/pdfium/` est présent, rendu réel d'une page en PNG à travers lui, à la
taille d'une vignette, à celle de la vue d'une page et à la largeur
maximale, et d'une page tournée, dessinée couchée ; travailleur tué pendant
un dessin, demande suivante servie ; fichier chiffré redessiné après une
relance, mot de passe absent de la ligne de commande ; page trop haute
refusée.

`python tools/build_ui.py` vérifie les types (`tsgo`), puis exécute les
tests de `ui/tests/` : chaque `*.test.ts` est assemblé par esbuild et lancé
par QuickJS-ng, sans DOM ni Node ; `--check` s'arrête là. Ils portent sur
la logique qui se passe du DOM : les bandeaux à l'ouverture d'un fichier
(échec, mot de passe, succès), la question avant de perdre des modifications
(nomme le document et le fichier à ouvrir, trois issues, une question à la
fois, mot de passe qui poursuit une ouverture choisie), l'historique des
pages (déplacements et suppressions annulés sur place, rotations faites et
annulées par un côté Rust simulé, une à la fois, rotation refusée sans
effet ; ce qui compte comme modifié : contenu comparé au fichier ouvert ou
enregistré, annulation et rotation inverse qui rendent le document intact,
rotation en cours non enregistrée, point d'enregistrement), le numéro tapé
pour aller à une page (position dans l'ordre actuel, y compris après
déplacements et suppressions ; numéro hors de portée ou qui n'en est pas un ;
légende, aide et refus), l'extraction de la sélection (disponible seulement
avec un document, la grille en charge et des pages choisies ; les pages
désignées dans l'ordre de la grille ; le nom proposé), la barre de sélection
(le compte, les pages qui se suivent en intervalle, une longue liste
arrêtée), la place d'une page dans sa vignette, le découpage (lecture
du nombre de pages par fichier et ses refus ; coupures tirées de la
sélection, la première page exclue ; partage de l'ordre affiché toutes les N
pages ou aux coupures ; ce que le bandeau annonce avant, et dit après), les
listes de pages tapées (chaque cas de `tests/fixtures/page-ranges.tsv`, lu
comme par la ligne de commande, qui parcourt la même table ; champ vide pour
toutes les pages ; page tapée deux fois refusée, de quelque façon qu'elle
revienne), la fusion (champ de chaque fichier lu, refus dans les mots de la
ligne de commande, fichier ignoré sans champ et pourquoi ; une liste par
fichier demandée au côté Rust, `null` pour toutes, rien tant qu'une liste
est refusée ; aperçu : combien de pages, de quels fichiers, où, et ce que le
document aura ; un seul bandeau de réglage à la fois, fusion ou découpage), le
nombre de vignettes demandées à la fois selon
ce que fait la vue d'une page, ce que la barre d'état dit du rendu, le zoom
de la vue d'une page (paliers
jusqu'au plafond du moteur, qui dépend de la page et de l'écran ; point de
la page sous le pointeur qui reste en place ; bornes du déplacement et bords
qui tournent la page ; crans de molette ; touches, dont celles d'un clavier
AZERTY), et les raccourcis du navigateur neutralisés
(chacun de la liste, aucune touche de l'application, aucun raccourci tenu
avec d'autres modificateurs ; arrêtés au filtre, seuls ceux des outils de
développement et ce que Tauri prend pour Ctrl+Maj+I). Le panneau lui-même (disposition, défilement,
clics), le champ du numéro, le glisser et la molette de la vue, le bandeau
de découpage lui-même (ses boutons radio, son aperçu, ses refus affichés),
celui de la fusion et l'écouteur qui neutralise les raccourcis passent par
le DOM : ils n'y sont pas testés.

`python tools/ui_smoke/merge_pages.py` pilote un build de développement par
le port de débogage de WebView2 (CDP), sur des fichiers dont chaque page dit
ce qu'elle est : la fusion des pages choisies de trois documents, jusqu'au
fichier enregistré relu page par page ; les refus en place ; `Fusionner
ici…` qui suit la page visée ; un seul bandeau de réglage à la fois ; le
sélecteur natif, dont le côté Rust compte les pages ; l'extraction refusée
sur le fichier du document ouvert. Il se relance après
`python tools/build_ui.py` et `cargo build -p fyp-app`, aucune autre
instance de 4YouPDF ouverte. Comme tous les scripts de ce dossier, il ouvre
la fenêtre sur un bureau Windows jamais affiché (`hidden_desktop.py`) : rien
ne se montre, et le clavier reste à qui travaille sur la machine.

`python tools/ui_smoke/pages_screen.py`, dans les mêmes conditions, vérifie
l'écran des pages : double-clic sur une page non sélectionnée, grille qui ne
bouge pas quand on sélectionne, chaque bouton des deux barres, sélection
lisible sans la couleur, ordre de Tab et anneau du clavier ; rien de coupé ni
de superposé à 1100 × 760, à 640 × 400 et aux échelles 125, 150 et 200 %,
avec des signets, un nom de fichier très long, 1 010 pages et des bandeaux
empilés. Il laisse ses captures dans `target/ui_smoke/visuel/`.

`python tools/ui_smoke/signed.py`, dans les mêmes conditions, ouvre
`signed.pdf` et lit le bandeau, puis le rappel après un enregistrement, une
extraction et un découpage ; `signature-empty.pdf` ne donne ni l'un ni
l'autre, et y fusionner `signed.pdf` est annoncé.

`python tools/ui_smoke/navigation.py`, dans les mêmes conditions, ouvre
`outline.pdf` et `links.pdf` : le panneau des signets (lignes, retraits,
F6, bouton), un clic sur un signet et sur un lien interne qui montre la
bonne page, les cibles non suivies, le bandeau d'un lien web et son site,
l'adresse que son bouton confie au côté Rust (l'ouverture elle-même est
remplacée par un enregistrement, pour qu'aucun navigateur ne s'ouvre), un
lien vers une page supprimée ; puis `open_link` qui refuse pour de vrai
`javascript:`, `file:` et `ms-settings:`, et la fenêtre qui reste sur
l'interface après `location.href`, un lien de la page cliqué,
`window.open` ou un formulaire envoyé ; enfin, sur une page agrandie, un
appui sur un lien qui glisse déplace la page sans suivre le lien, et un
appui immobile le suit. Il vérifie aussi que la page n'a aucun sélecteur de
fichiers du navigateur, que dix chemins vers le réseau n'atteignent pas
l'écoute du script sur 127.0.0.1, qu'un `<a download>` n'écrit rien dans
Téléchargements, et que les liens piégés de `links-trapped.pdf` n'ont pas de
bandeau.

`python tools/ui_smoke/crash_reports.py` fait planter trois fois WebView2
(processus graphique, page, navigateur), sur un profil neuf et un PDF
fabriqué, lit dans le registre de WebView2 qu'aucun envoi n'est tenté, et
vérifie qu'aucun de ses processus n'ouvre de connexion hors de la machine.
Lancé sur un build sans l'argument, il envoie de vrais rapports à Microsoft.

`python tools/ui_smoke/own_traffic.py` lance six fois l'application sur un
même profil neuf, la dernière pendant une minute et demie, et relève les connexions
TCP de ses processus dans les tables de Windows (`connections.py`, qui dit ce
qu'il ne voit pas) : aucune ne sort de la machine.

`python tools/ui_smoke/render_worker.py`, dans les mêmes conditions et avec
PDFium (`tools/fetch_pdfium.py`), tue le processus de rendu de la fenêtre
réelle, entre deux demandes puis pendant un dessin, et vérifie par le DOM et
la liste des processus : la demande qui échoue en mots et la suivante servie
par un autre processus, la page refusée après deux chutes, le rendu coupé
après huit relances et la barre d'état qui le dit, la ligne de commande du
travailleur réduite à son argument, et aucun processus `fyp-app` après la
fermeture de la fenêtre ni après sa mort.
