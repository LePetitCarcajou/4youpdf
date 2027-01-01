# Compte rendu du testeur : chaine-de-filtres

**Résumé.** 35 cas environ, aucun défaut bloquant, 1 défaut à corriger, 3 pour le backlog. Les fichiers du tableau répondent en 9 à 13 ms, et je n'ai pas contourné les deux plafonds sur un flux isolé. Un petit fichier à plusieurs flux fige toujours l'ouverture : 22 Ko coûtent 19 s, avant comme après, et ce coût n'est pas proportionnel à la taille du fichier. Un fichier reconstruit perd un objet trop coûteux sans nommer la limite, contrairement à la décision 3.
**Compte rendu incomplet : aucune faute injectée, aucun `cargo` lancé, `rewrite` non essayé (section 4).**

## Conditions, à lire d'abord

Mon environnement m'interdit de créer ou de modifier un fichier, même sous `target/`. Conséquences :

- Les PDF ont été fabriqués en mémoire par du Python en ligne, puis passés à `fyp` par un tube nommé Windows. **Aucune sonde n'est donc enregistrée** sous `target/agents/chaine-de-filtres/` : les recettes sont dans les tableaux.
- `fyp-after.exe` (15:05:12) est **antérieur** à la dernière modification de `filters.rs` (15:07:03). Je n'ai pas pu le recompiler. `target/debug/fyp.exe` (15:08:12), postérieur, donne les mêmes refus et les mêmes textes sur les 3 fichiers comparés. Les durées « après » viennent de `fyp-after.exe` : recompile-le si cette modification touchait à la logique.
- Chaque durée est une mesure unique, lancement du processus compris, pendant que tes autres calculs pouvaient tourner.

## 1. Vérifications de base

| Vérification | Résultat |
|---|---|
| `cargo test`, `clippy`, build wasm | Non lancés |
| Lecture du diff | Seul `filters.rs` change dans le code de production. `document.rs`, `xref.rs` et `recover.rs` passent tous par `filter_chain` : les plafonds valent partout |
| `git status` en fin de passage | Aucun chemin hors du diff de la session |

## 2. Cas essayés

« Blocs vides » = blocs deflate à codes fixes. Fl = Flate. « Lu » = `fyp links` retrouve le lien placé dans l'object stream piégé.

### Fichiers du tableau (`gen.py`, exécuté en mémoire)

| Cas | Attendu | Obtenu après | Verdict |
|---|---|---|---|
| 16 fichiers : `crypt0` à `crypt400`, `crypt1000-small`, `empty-*` de 1 à 250 Mio, `png1` | moins de 1 s | 9 à 13 ms, limite nommée | OK |
| Fl, Fl (250 Mio), 400 `/Crypt`, par `links` | refus rapide | avant 17,6 s, après 9 ms | OK |
| Fl ×3, 16 Mo de blocs vides, par `links` | refus rapide | avant plus de 20 s, après 9 ms | OK |

### Juste sous les plafonds, un seul flux

| Cas | Taille | Avant | Après |
|---|---|---|---|
| Fl Fl, 64 Ko de blocs vides | 593 o | 108 ms | 104 ms |
| Dix filtres (Fl, 8 `/Crypt`, Fl), 7 Ko de blocs | 566 o | 19 ms | 20 ms |
| 20 Ko d'octets aléatoires après la fin du zlib, pour gonfler le budget | 21 Ko | 529 ms | 533 ms |
| Idem, 60 Ko | 62 Ko | 1 467 ms | 1 427 ms |

Le budget de 16 fois les octets tient, mais il se paie environ 1,5 µs par octet de bloc vide, soit 23 ms par Ko de flux.

### (a) Plusieurs flux piégés (`fyp info`)

| Cas | Taille | Avant | Après | Après, par Ko |
|---|---|---|---|---|
| 10 flux Fl Fl, 64 Ko de blocs vides chacun | 3,7 Ko | 972 ms | 957 ms | 0,26 s |
| 50 flux | 17,5 Ko | 4,6 s | 4,8 s | 0,27 s |
| 10 flux, fichier reconstruit | 3,7 Ko | 1,9 s | 1,9 s | 0,51 s |
| 50 flux, fichier reconstruit | 17,5 Ko | 9,9 s | 9,0 s | 0,52 s |
| 60 flux Fl Fl Fl séparés (témoin) | 22,9 Ko | non mesuré | 5,1 s | 0,22 s |
| **10 flux qui se chevauchent** | 3,9 Ko | 1,2 s | 1,2 s | 0,32 s |
| **20 flux qui se chevauchent** | 7,5 Ko | 3,2 s | 3,2 s | 0,43 s |
| **60 flux qui se chevauchent** | 21,9 Ko | 18,9 s | **19,7 s** | **0,90 s** |

### (b) Chaîne `/Prev`, 60 sections

| Filtres | Taille | Avant | Après |
|---|---|---|---|
| Fl Fl ASCIIHex (cas du backlog) | 24,8 Ko | 4,9 s | 10 ms, table reconstruite par scan |
| Fl Fl, 64 Ko de blocs vides | 16,6 Ko | 5,8 s | **5,4 s** |
| Fl Fl, 64 Mio de blancs au dernier étage | 23,9 Ko | 56 ms | 54 ms, limite de lignes |

Le cas écrit dans le backlog est donc réglé, pas sa variante en blocs vides. Le fichier reconstruit est dans le tableau (a).

### (c) PDFium

Processus de rendu de `target/debug/fyp-app.exe`, sans fenêtre. L'ouverture prend 0 à 1 ms partout ; la durée est celle du dessin de la page 1.

| Fichier | Dessin |
|---|---|
| Sain | 1 ms |
| 10 flux de blocs vides (page 1 seule) | moins de 1 ms |
| Fl Fl (250 Mio), 400 `/Crypt` | échec immédiat, `PdfiumLibraryInternalError(Unknown)` |
| Fl Fl, 250 Mio de blancs | **711 ms** pour 1,1 Ko |
| Fl ×3, 1 Mo de blocs vides | 9 ms |
| Fl ×3, 16 Mo de blocs vides | 139 ms |

PDFium ne se fige sur aucun de ces six fichiers. Les flux qui se chevauchent n'ont pas été essayés avec lui.

### Fichiers sains ou bizarres (`fyp links`)

| Cas | Avant | Après | Verdict |
|---|---|---|---|
| Fl Fl, Fl Fl Fl, `[]`, `null`, `/Filter` par référence, A85+Fl, Hex+Fl, RL+Fl, 10 `/Crypt` | lu | lu | OK |
| Fl Fl, 20 Mio de blancs | lu | lu | OK |
| Fl Fl, 100 Mio de blancs | lu | refusé, limite nommée | Conforme au brief |
| 11 `/Crypt` | lu | refusé, limite nommée | Conforme |
| Fl+A85, 400 000 octets nuls (741 o) | lu en 10 ms | refusé | Refus d'un fichier peu coûteux, voir D4 |
| 11 `/Crypt`, fichier reconstruit | lu | **« the page tree holds no page »** | D1 |
| Fl Fl, 100 Mio de blancs, fichier reconstruit | lu | **idem** | D1 |

## 3. Défauts

**D1. À corriger : dans un fichier reconstruit, le refus est avalé.**
- Reproduction : un object stream à 11 `/Crypt` contenant la page, et un `startxref` hors du fichier. `fyp info` sort avec le code 0, annonce 4 objets au lieu de 5 et « pages 1 », sans parler de limite. `fyp links` échoue sur un arbre de pages vide.
- Cause : le `.ok()?` après `decode_stream_with`, dans `recover.rs` (ligne 385), jette la `LimitExceeded`. Cet avalement existait déjà, mais la session y fait tomber des fichiers lus auparavant.
- La décision 3 demande qu'une réécriture s'arrête et le dise. D'après le code, `rewrite` écrirait ici un fichier sans l'objet ; **je ne l'ai pas exécuté**.
- Test : `tests/filter_chain.rs`, `a_chain_refused_in_a_rebuilt_file_is_reported`. Prendre `crypts(11)` avec un `startxref` faux, et exiger que l'ouverture ou `Writer::write` rende `LimitExceeded`. Si ce comportement est accepté, l'écrire dans `architecture.md`.

**D2. Backlog, prioritaire : le coût de plusieurs flux n'est pas proportionnel à la taille du fichier.**
- Le brief, dans « Hors périmètre », affirme le contraire.
- Reproduction : k object streams à la suite, chacun avec un `/Length` qui va jusqu'à un `endstream` commun en fin de fichier. Chaque zlib finit tôt et le reste est ignoré, mais `data.len()` compte tout le reste : chaque flux reçoit 16 fois la suite du fichier. Le coût devient quadratique : 7,5 Ko donnent 3,2 s, 21,9 Ko donnent 19,7 s.
- Pistes : calculer la part variable sur les octets réellement consommés par le premier filtre, ou tenir un budget par document. Ce dernier couvrirait aussi les flux séparés.
- Test, avec le remède : `overlapping_streams_share_one_budget`, qui borne la somme des `handled`, pas du temps.

**D3. Backlog : la part fixe de 64 Kio suffit à figer l'ouverture.**
- Un flux d'environ 300 octets coûte 0,1 s, le double en reconstruction : 0,27 et 0,52 s par Ko.
- Les deux entrées voisines restent ouvertes. Celle de `/Prev` doit changer d'exemple : `[Fl Fl ASCIIHex]` est réglé, `[Fl Fl]` en blocs vides coûte 5,4 s pour 16,6 Ko.

**D4. Backlog, mineur.**
- Le refus pour trop de filtres se lit « would exceed the limit of 0 bytes », ce qui n'a pas de sens pour l'utilisateur.
- Un flux ASCII85 très répétitif, puis compressé, est refusé alors qu'il se lit en 10 ms. Le brief dit que le corpus n'approche pas de cette limite.

## 4. Ce que je n'ai pas pu vérifier

- **Fautes injectées** : elles exigent une copie et une compilation. Que les nouveaux tests échouent sans le correctif **n'est pas prouvé** par mon passage. À faire au minimum : retirer la garde `MAX_FILTERS`, remplacer `may_hand` par `limits.max_output`, supprimer la soustraction sur `may_hand`.
- **`fyp rewrite`** : il écrit un fichier. À essayer en priorité sur D1.
- **`fyp outline` et `app/src/session.rs`** : non essayés.
- **Flux chiffrés et prédicteur sur un étage intermédiaire accepté** : non essayés (`png1` est refusé avant son prédicteur).
- **Corpus et suites de tests** : laissés à la session, comme demandé.
- **Signature placée dans un flux refusé** : `is_signed` rend « non » et le test modifié l'entérine. Je n'ai pas vérifié si l'application avertit encore l'utilisateur dans ce cas.
