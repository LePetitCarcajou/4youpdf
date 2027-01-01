# Compte rendu du testeur — session budget-de-decodage

**Résumé.** 30 fichiers hostiles ou témoins et 1 953 fichiers réels ou fixtures essayés. Aucun défaut bloquant : les fichiers du tableau du brief passent tous sous 0,6 s, et le corpus comparé donne des sorties identiques.
Deux défauts à corriger : un prédicteur TIFF ou PNG fige encore `fyp info` et `fyp links` 6 à 11 s sur 23 à 77 Ko (D1) ; le compte de l'en-tête n'a aucun test (D2).
Cinq points pour le backlog ou la documentation (D3 à D7), dont deux gels anciens de plus de 25 s.
**Limite importante** : mes consignes d'exécution m'interdisaient de créer le moindre fichier, même sous `target/`. Je n'ai donc ni essayé `fyp rewrite`, ni lancé cargo, ni cassé le code dans une copie.

## 1. Vérifications de base

| Commande | Résultat |
|---|---|
| `cargo test`, `clippy`, wasm, corpus | Non relancés, sur consigne de la session |
| Arbre de travail avant et après | Inchangé : même `git status` (12 lignes), même empreinte de `git diff` (`181dd7f1…`), celle de `tree-before.txt` ; les trois fichiers non suivis ont aussi la même empreinte en cours de passage |
| `run.sh` sur `atk/` et la fixture, avant et après | Voir section 2 |
| Comparaison du corpus : 1 912 fichiers (pdfjs et qpdf entiers, un fichier veraPDF sur dix), `info`, `links`, `outline` | 5 736 comparaisons, 0 différence (code de sortie, stdout, stderr). Aucun délai dépassé, 1,98 s au plus (`freeculture.pdf`, 1,93 s avant) |
| Même comparaison sur les 41 fixtures | 123 comparaisons, 4 différences : `links` de la fixture nouvelle (voulue), et 3 fois le seul libellé d'erreur de `filters-empty-blocks.pdf` (D7) |

## 2. Cas essayés

Les fichiers de `atk/` sont sur le disque. Les autres ont été fabriqués en mémoire par un script Python en ligne, avec la fonction `doc()` de `gen.py`, et donnés au programme par un tube nommé Windows. Aucun script n'est donc à relancer : les recettes sont en section 3. Les durées viennent d'un seul passage, et d'autres suites pouvaient tourner sur la machine.

« Attendu » vaut deux secondes au plus, sauf mention contraire.

### Fichiers du tableau du brief (`fyp info`)

| Cas | Avant | Après | Verdict |
|---|---|---|---|
| `empty50.pdf` | 4,6 s | 0,31 s | conforme |
| `empty50-rebuilt.pdf` | 9,8 s | 0,59 s | conforme |
| `overlap60.pdf` | 5,4 s | 0,24 s | conforme |
| `prev60.pdf` | 5,2 s | 0,32 s | conforme |
| `blanks50.pdf` (`links`, après seulement) | non mesuré | 0,09 s | conforme |

### Autres attaques

| Cas | Taille | Avant | Après | Verdict |
|---|---|---|---|---|
| `blanks50-rebuilt.pdf`, `info` | 23 Ko | 3,3 s | 0,32 s | conforme |
| `pairs30-rebuilt.pdf`, `info` | 13 Ko | 8,6 s | 0,45 s | conforme |
| `streams-long-to-decode.pdf`, `links` | 13,5 Ko | 3,4 s | 0,16 s | conforme |
| 900 et 3 000 flux qui se chevauchent, `info` et `links`, plus `info` table reconstruite | 295 et 987 Ko | non mesuré | 0,16 à 0,40 s | conforme |
| 6 000 object streams sans `/N`, `/Length` faux | 511 Ko | 0,05 s au plus | 0,03 s au plus | non concluant : la lecture s'arrête au premier flux en erreur |
| `tiff50.pdf`, `info` | 23 Ko | 5,8 s | **3,4 s** | **D1** |
| TIFF 1 bit, 40 × 60 Mio, `links` | 23 Ko | > 25 s | **3,2 s** | **D1** |
| le même, table reconstruite, `info` | 23 Ko | > 25 s | **6,3 s** | **D1** |
| PNG `/Columns 1`, 40 × 60 Mio, `links` | 23 Ko | > 25 s | **3,0 s** | **D1** |
| le même, table reconstruite, `info` | 23 Ko | > 25 s | **6,1 s** | **D1** |
| TIFF 1 bit, 3 × 250 Mio, reconstruite, `info` | 42 Ko | 17,4 s | **8,8 s** | **D1** |
| TIFF 1 bit, 8 × 60 Mio, flux rallongés, `links` | 77 Ko | 8,6 s | **5,3 s** | **D1** |
| le même, table reconstruite, `info` puis `links` | 77 Ko | non mesuré | **8,5 s et 10,7 s** | **D1** |
| Chaîne `/Prev` de 6 flux xref TIFF, 60 Mio chacun, `info` | 57 Ko | 4,3 s | **4,2 s** | **D1** |
| 8 × 60 Mio de blancs, reconstruite | 76 Ko | 0,8 s, 19 objets | 0,44 s, **16 objets** | **D3** |
| 50 pages sur un même objet de 7 Mio, `links` | 8 Ko | 7,8 s | **7,9 s** | **D4**, ancien |
| 200 pages sur un même objet de 7 Mio, `links` | 11 Ko | > 25 s | **> 25 s** | **D4**, ancien |
| 10 flux TIFF de 60 Mio lus à tour de rôle, `links` | 2,5 Mo | > 25 s | **> 25 s** | **D5**, ancien |
| Témoin sain `sane200.pdf` | 37 Ko | 200 pages | 200 pages | conforme |

## 3. Défauts

### D1 — Un prédicteur coûte bien plus que ce que le budget compte. À corriger

**Ancien dans son principe, mais c'est un contournement du budget nouveau.** `spent.given` compte les octets rendus au tarif de Flate (environ 1 ns, d'après le brief). Un flux de 60 Mio derrière un prédicteur TIFF d'un bit, ou PNG avec `/Columns 1`, coûte environ 1 s, soit 16 ns par octet. Le plafond de 256 Mio plus 128 fois le fichier vaut donc plusieurs secondes, et le scan puis le document le paient chacun.

Le travail reste borné, comme le demande l'objectif, et ces fichiers ne sont pas dans le tableau. Mais le but affiché, « ne fige plus l'ouverture », n'est pas atteint.

- **Reproduction sur disque** : `fyp-after.exe info target/agents/budget/atk/tiff50.pdf`, 3,4 s.
- **Reproduction la plus forte** : avec `doc()` de `gen.py`, `start=99999999`, 8 flux `[/FlateDecode /FlateDecode]`, `/DecodeParms [null << /Predictor 2 /Colors 1 /BitsPerComponent 1 /Columns 8000 >>]`, 60 Mio de zéros après la page, 9 000 octets nuls ajoutés à chaque flux. Ce rembourrage relève les deux plafonds.
- **Chaîne `/Prev`** : elle s'arrête sur la limite de lignes (8 502 600), pas sur le budget de décodage.
- **Piste** : débiter la sortie d'un prédicteur à un tarif plus élevé, comme `header_cost` le fait pour l'en-tête. Le tarif doit laisser passer les flux xref sains, qui ont presque tous un prédicteur PNG.
- **Backlog** : « Les prédicteurs et l'index d'un object stream coûtent plus que ce que compte la recherche d'une signature » décrit la même cause, pour la seule recherche d'une signature. L'entrée « Un petit PDF fait de dizaines de flux piégés fige encore l'ouverture », cochée par ce diff, devrait rester ouverte et réduite tant que D1 n'est pas corrigé.
- **Test à ajouter** : `filters.rs`, `a_predictor_costs_more_than_what_it_gives`, qui vérifie `spent` après un prédicteur TIFF 1 bit et un PNG `/Columns 1`. Puis `tests/decode_budget.rs`, une variante `Streams::Predicted`, qui borne le nombre de flux lus par le document et par le scan.

### D2 — Des parties du budget n'ont pas de test. À corriger

**Nouveau. Établi par lecture, sans mutation du code.**

- **`header_cost`** : ses seuls appels sont dans `document.rs` et `recover.rs`, et aucun test ne le nomme ni n'utilise un grand `/First`. Retirer ces lignes devrait laisser la suite verte, alors que c'est lui qui vise `pairs30-rebuilt.pdf` (8,6 s avant, 0,45 s après). Test : `tests/decode_budget.rs`, `long_headers_count_in_the_budget`, avec quelques flux à en-tête de plusieurs millions de paires et une table reconstruite, en comptant les flux listés.
- **Octets rendus** : ce compte n'est éprouvé que pour le document (`what_object_streams_give_is_bounded_for_the_document`). Pour le scan et la chaîne `/Prev`, les tests n'épuisent que les octets lus. Ajouter un cas « 60 Mio de blancs » à chacun.
- **`/XRefStm`** : `architecture.md` le dit couvert par le budget. Le code passe bien par `parse_stream_section`, mais aucun test nouveau ne le montre.

Les autres tests nouveaux comptent des flux ou des octets, pas des secondes, et me paraissent solides.

### D3 — Table reconstruite : des pages lisibles avant disparaissent sans un mot. Backlog

**Nouveau pour ce fichier, mais choix écrit dans `architecture.md`.** Sur 8 flux de 60 Mio de blancs (76 Ko), la table passe de 19 à 16 objets. `fyp info` annonce toujours 8 pages, et `fyp links` répond « aucun lien » avec le code 0. Sans reconstruction, un dépassement du budget donne au contraire une erreur claire.

Je n'ai trouvé aucun fichier réel touché. L'entrée « Un object stream refusé pour une limite disparaît sans un mot quand la table est reconstruite » existe déjà : y ajouter que l'épuisement du budget a le même effet, sur tous les flux restants.

### D4 — Beaucoup de pages sur un même long objet compressé. Backlog, prioritaire

**Ancien, hors décodage** : le flux est décodé une seule fois. Chaque page relit un objet de 7 Mio, sous la limite de 8 Mio. `fyp links` prend 0,11 s pour 5 pages, 1,3 s pour 20, 7,9 s pour 50 et plus de 25 s pour 200 (10,7 Ko).

- **Reproduction** : un seul object stream, en-tête `3 0 4 0 5 0 …` (tous les décalages à 0), corps `<< /Type /Page /Parent 2 0 R`, 7 Mio de blancs, `/MediaBox [0 0 9 9] >>`.
- **Backlog** : l'entrée « `ops::pages` ne compte pas le texte qu'il parcourt » est voisine, mais ne cite que `fyp pages extract` (20 Ko, 8 s). L'étendre à `fyp links`, avec ce fichier plus petit et plus lent.

### D5 — Les relectures après éviction restent très longues. Backlog

**Ancien ; la borne en octets rendus n'a pas changé.** `reloads.given` vaut 16 fois `max_retained`, soit 8 Gio avec les 512 Mio par défaut. Avec le prédicteur de D1, 10 flux de 60 Mio lus à tour de rôle occupent `fyp links` plus de 25 s. Il faut un fichier d'environ 2,5 Mo pour que le budget laisse charger plus que le cache. Corriger D1 réduirait ce cas aussi.

### D6 — Deux chiffres pour la même mesure. À corriger, documentation

`docs/architecture.md` et le brief disent que les filtres lisent au plus 0,93 fois le fichier. Le commentaire de `MIN_TAKEN`, dans `filters.rs`, dit 0,98.

### D7 — `fyp-before.exe` n'est pas exactement `main`. Pour information

Sur `filters-empty-blocks.pdf`, il écrit « data one filter of a stream hands to the next », alors que `HEAD` (`2c57eef`) contient « hand to one another ». C'est donc un programme un peu plus ancien. Je n'ai vu d'écart que ce libellé, mais la colonne « avant » et la comparaison du corpus portent sur ce programme, pas strictement sur `main`.

## 4. Ce que je n'ai pas pu vérifier

- **`fyp rewrite`, `merge`, `pages`, `split`** : ils écrivent un fichier. Ils lisent par le même `Document`, donc D1 et D4 les touchent probablement, mais je ne l'ai pas mesuré.
- **Force réelle des tests** : aucune mutation du code. D2 repose sur la lecture.
- **Fichiers chiffrés et hybrides piégés** : non essayés. Seuls des fichiers chiffrés sains du corpus et des fixtures ont été comparés, sans mot de passe fourni.
- **Document gardé ouvert, cloné ou lu par deux fils** : non essayé, faute de programme d'essai. À la lecture, deux fils qui chargent ensemble le même flux le décodent deux fois et ne le débitent qu'une, et un clone emporte une copie du budget restant.
- **Flate repris en deflate brut** : `flate_decode` peut lire deux fois les mêmes données, débitées une seule fois. Vu dans le code, non mesuré.
- **Flux refusés avant le décodage** (sans `/N`, `/Filter` mal formé) : leurs données sont copiées sans débit. Ma sonde n'a pas atteint ce chemin en nombre.
- **Le reste de veraPDF** : un fichier sur dix seulement.
- **La fenêtre** : non ouverte, sur consigne.
