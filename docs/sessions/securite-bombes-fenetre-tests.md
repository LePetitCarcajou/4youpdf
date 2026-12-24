# Compte rendu du testeur : securite-bombes-fenetre

**Résumé** : 14 cas essayés, plus 6 fautes injectées. Aucun défaut bloquant, aucun défaut à corriger. Trois remarques de backlog : B1 (contrôle des parties reconstruites), B2 (fautes injectées qui survivent), B3 (documentation). Les deux fichiers piégés passent dans la fenêtre :
- **Découpage** en 2 000 pages : avant, 2 000 fichiers étaient écrits (4 Go sur le disque) avec un pic de 4,1 Gio résidents et 8 Gio privés. Après, le découpage est refusé et rien n'est écrit, pic 1,07 Gio.
- **Fusion** avec lui-même ×14 : avant, pic de 2,9 Gio ; après, 295 Mio, soit ce que coûte déjà l'ouverture.

Les 300 parties reconstruites sont identiques octet pour octet à celles de `fyp split`. Le dépôt n'a pas bougé : même `git status` avant et après, et `app/src/session.rs` est identique à celui de ma copie.

Tout est sous `E:\CODE\4YouPDF\target\agents\securite-bombes-fenetre\` :
- `copie\` : `git archive HEAD`, avec les fichiers modifiés recopiés par-dessus, plus `app\.tools` et `app\pdfium` copiés du dépôt ;
- `cible\` : son propre dossier cible ;
- `bin\avant\fyp-app.exe` (le `session.rs` de HEAD) et `bin\apres\fyp-app.exe` (le diff) ;
- `sondes\`, `pdf\`, `out\` : scripts, fichiers piégés et parties écrites (2,4 Go dans `out\`, à effacer quand on veut).

## 1. Vérifications de base

| Commande (dans `copie\`, `CARGO_TARGET_DIR=…\cible`) | Résultat |
|---|---|
| `cargo test -p fyp-app` | Vert : 51 + 14 tests, dont `a_cut_too_heavy_writes_nothing_and_one_held_in_part_writes_the_same_files` et `the_cap_of_a_cut_is_that_of_fyp_split` |
| `cargo clippy -p fyp-app --all-targets -- -D warnings` | Vert |
| `python tools/build_ui.py` | Vert (types, tests QuickJS, bundle). `app/ui/` ne change pas |
| `python tools/ui_smoke/extract_split.py <cible\debug\fyp-app.exe>` | 31/31 |
| `python tools/ui_smoke/merge_pages.py <cible\debug\fyp-app.exe>` | 41/41 |
| `cargo build --release -p fyp-cli` | Vert. Ce binaire sert de référence aux comparaisons |

## 2. Cas essayés

**Fichiers piégés.** Je les ai fabriqués avec `sondes\gen.py`, `gen2.py` et `gen3.py`. Les pages sont dans un flux d'objets compressé, et chacune pointe par `/X` vers une chaîne compressée de S Mio. Voici les fichiers :

| Fichier | Taille | Contenu |
|---|---|---|
| `pdf\b2000-4.pdf` | 25 Ko | 2 000 pages, chaîne de 4 Mio |
| `pdf\b2000-2.pdf` | 23 Ko | 2 000 pages, chaîne de 2 Mio |
| `pdf\b300-4.pdf` | 7 Ko | 300 pages, chaîne de 4 Mio |
| `pdf\l300-4.pdf` | 8 Ko | Le même, chaque page étiquetée `(P<n>Q)` |
| `pdf\m10-200.pdf` | 200 Ko | 10 pages, plus 200 Mio de remplissage dans le flux des pages : le comptage des pages remplit le cache |

**Méthode.** `sondes\fenetre.py` pilote la vraie fenêtre :
- **Découpage** : Ctrl+D, champ « toutes les 1 pages », bouton de confirmation. Seul le sélecteur de dossier est simulé, comme dans `extract_split.py`.
- **Fusion** : Ctrl+M, candidats simulés, bouton de confirmation. La commande Rust `merge_documents` tourne pour de vrai.
- **Mémoire** : le script relève le résident par échantillons toutes les 0,5 s, puis les pics système `PeakWorkingSet64` et `PeakPagedMemorySize64` (mémoire privée).

**Résultats.** Sauf mention contraire, les mesures portent sur le build de dev, `bin\apres`.

| Cas | Script | Attendu | Obtenu | Verdict |
|---|---|---|---|---|
| Calibrage : `fyp split b2000-4 --every 1` | CLI release | refus | « pèseraient plus de 2432 Mio », rien d'écrit | référence |
| Calibrage : `fyp split b300-4 --every 1` | CLI release | 300 parties | 300 parties de 4 Mio | référence |
| Fenêtre, `b2000-4` page à page | `fenetre.py split` | refus, rien d'écrit, mémoire bornée | Refus dans le bandeau : « les fichiers du découpage pèseraient plus de 2432 Mio au total, bien plus que ce document ne le justifie ; rien n'a été écrit ». 0 fichier. Pic 1 077 Mio résidents, 1 057 Mio privés. 138 s | conforme |
| Fenêtre, `b2000-2` page à page, **avant** | `bin\avant` | — | 2 000 fichiers écrits (4,0 Go). Pic 4 116 Mio résidents, **8 041 Mio privés**. 253 s | défaut reproduit |
| Fenêtre, `b2000-2` page à page, **après** | `bin\apres` | refus | Refus (2401 Mio), 0 fichier. Pic 1 072 Mio résidents, 1 049 Mio privés. 154 s | conforme |
| Fenêtre, `b300-4` page à page (1,2 Gio de parties : 256 gardées, 44 reconstruites) | `fenetre.py split` | 300 fichiers, pic proche de 1 Gio | 300 fichiers, pic 1 081 Mio. Les 600 fichiers (fenêtre et CLI) ont le même SHA | conforme |
| Fenêtre, `l300-4` page à page : chaque partie reconstruite porte-t-elle sa page ? | `fenetre.py split`, puis contrôle des étiquettes | partie n contient `(Pn Q)` et elle seule | 300/300 correctes. **Identiques octet pour octet** à `fyp split --every 1` | conforme |
| Fenêtre, `m10-200` fusionné avec lui-même ×14, **avant** | `bin\avant` | — | 150 pages. Pic 2 831 Mio résidents (échantillons), 3 001 Mio privés | défaut reproduit |
| Fenêtre, même fusion, **après** | `bin\apres` | pas de cache gardé par fichier compté | 150 pages. Pic 288 Mio en cours de fusion, 295 Mio (pic d'ouverture : 291) | conforme |
| Fautes injectées dans `copie\app\src\session.rs` (M1 à M6), contre `cargo test -p fyp-app --bin fyp-app session::` | sed, puis restauration vérifiée par `diff` | — | Voir le détail ci-dessous | 2 détectées, 4 survivent (B2) |

Détail des fautes injectées :

| Faute | Description | Résultat |
|---|---|---|
| M1 | Plafond `most` retiré | Détectée |
| M2 | La reconstruction prend `parts[0]` | Détectée |
| M3 | `>=` au lieu de `>` | Survit |
| M4 | Les deux `release_decoded` de la fusion retirés | Survit (prévu par le brief) |
| M5 | Plus de réouverture du document avant reconstruction | Survit |
| M6 | Le message donne des octets au lieu de Mio | Survit |

**Comparaison avec la CLI**, à la lecture. `split_within` reprend `Parts::build` ligne à ligne : le cumul `saturating_add`, le refus avant contrôle, `fits` (seulement tant que toutes les parties précédentes sont gardées), `shrink_to_fit`, puis `release_decoded` et réouverture si une partie n'est pas gardée. `most_split_bytes` et `KEPT_PARTS` sont identiques. `open_source` appelle `release_decoded` après le comptage, comme `fyp merge --pages`. Seule différence : B1.

## 3. Défauts

### B1. Backlog : une partie reconstruite n'est pas recontrôlée avant d'être écrite

Dans `fyp split`, chaque partie passe par `write_result` → `check_result` au moment de son écriture, reconstruite ou non. Dans `Session::split_within`, une partie reconstruite (`None => build(&doc, part)`) est écrite sans `unsound(...)`. Seul le contrôle du premier passage la couvre.

- **Conséquence** : aucune aujourd'hui, car `ops::extract_pages` est déterministe. Les 300 parties sont identiques octet pour octet à la CLI, et à la partie construite au premier passage. La garantie ne tient donc que par ce déterminisme, alors que la CLI la vérifie.
- **Reproduction** : aucune possible sans faute injectée. C'est une lecture du code.
- **Test à ajouter, si l'on aligne** sur la CLI : `app/src/session.rs`, `a_part_built_again_is_checked_like_the_first_time`. Appeler `split_within` avec `keep = 0` et un `build` de test qui rend une partie saine au premier appel et une partie qui se relit réparée au second (un compteur `static AtomicUsize`, puisque `build` est un `fn`). Attendu : le découpage s'arrête et le message compte « 0 fichier écrit ». Aujourd'hui, un fichier « réparé » serait écrit.

### B2. Backlog : quatre fautes injectées survivent aux tests

- **M3 (`>=` au lieu de `>`)** : `a_cut_too_heavy_…` pourrait tester la borne exacte. `split_within(…, usize::MAX, total)` doit passer, et `total - 1` être refusé, où `total` est la somme des trois parties de `whole`.
- **M6 (unité du message)** : vérifier que le message contient « plus de 0 Mio » pour `most = first * 2`, ou passer `most = 3 << 20` et attendre « 3 Mio ».
- **M5 (réouverture) et M4 (`release_decoded` de la fusion)** : ne sont pas observables hors du noyau, comme le brief le dit. La mesure ci-dessus (2,9 Gio → 295 Mio) tient lieu de preuve pour M4. Rien à ajouter.

### B3. Backlog : documentation

- `docs/architecture.md`, l. 160-163 : deux lignes du paragraphe modifié dépassent largement la largeur du reste du fichier (« et la fenêtre (`Session::split`), qui écrivent les parties une à une, n'en gardent que 1 Gio entre la vérification et »). Il suffit de reformater.
- Le brief range « le remplissage du disque par un découpage page à page » au backlog, mais `docs/backlog-technique.md` n'a aucune entrée sur ce point. Seul `docs/architecture.md`, l. 164-166, le mentionne. Ordre de grandeur, d'après la règle : environ 8 fois la source par partie, plus 2 Gio, dans la fenêtre comme dans la CLI. Une ligne datée serait à ajouter si la session principale le juge utile.

## 4. Ce que je n'ai pas pu vérifier

- **Panne du disque pendant l'écriture d'une partie reconstruite** (dossier mis en lecture seule entre deux écritures). Le chemin `stopped` et `halted` est l'ancien. Je n'ai pas su déclencher le changement de droits au bon moment depuis le script sans course, et je ne l'ai pas essayé.
- **Échec du noyau au second passage** (message « le noyau l'a refusé », partiel) : impossible à déclencher sans faute injectée, puisque la construction est déterministe. Voir B1.
- **Fenêtre pendant un refus long** : le refus de `b2000-4` prend 138 s en build de dev. Je n'ai pas mesuré ce qu'affiche ou bloque l'interface pendant ce temps (la commande tient le verrou de la session). Ce comportement est antérieur à la session et hors du brief.
- **Build release de la fenêtre** : non mesuré. Les chiffres viennent du build de dev ; les bornes (1 Gio gardé, plafond) ne dépendent pas du profil.
