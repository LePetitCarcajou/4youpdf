# Compte rendu du testeur — session securite-bombes

**Résumé.** 49 PDF hostiles, 14 fautes injectées, corpus comparé avant/après (4711 fichiers).
Les cinq fichiers de l'annexe n'avortent plus ; le corpus est inchangé.
Défauts : 0 bloquant au sens du « Critère de fin », 3 à corriger, 4 pour le backlog.
Le plus grave (D1) : un PDF de 15 Ko fait encore avorter `links`, `pages extract` et `merge`, et ni `SECURITY.md` ni le backlog ne nomment ce chemin. Il existait avant la session, mais il contredit l'« Objectif » du brief.
D2 est une régression : des fichiers écrits avant la session sont maintenant refusés, dont un de l'annexe.

Tout est sous `/home/user/4youpdf/target/agents/securite-bombes/testeur/`, abrégé `T/` : PDF dans `T/bombes/`, scripts dans `T/scripts/`. « Avant » désigne `538620d` compilé en release (`T/fyp-avant`), « après » l'arbre de travail (`T/fyp-apres`). Mémoire plafonnée à 5,5 Gio (`RLIMIT_AS`, `T/scripts/run.py`). État Git et empreinte du diff identiques avant et après mon passage.

## 1. Vérifications de base

| Commande | Résultat |
|---|---|
| `cargo test -p fyp-core` | vert (114 tests unitaires, et les tests d'intégration) |
| `cargo test -p fyp-host -p fyp-cli -p fyp-crypto -p fyp-conformance -p fyp-plugin-api` | vert |
| `cargo clippy -p fyp-core --all-targets -- -D warnings` | vert (reste un avertissement de cargo sur la dépendance d'espace de travail `fyp-conformance`) |
| `cargo fmt -p fyp-core -- --check` | aucune différence |
| `cargo build -p fyp-core --target wasm32-wasip1` | vert |
| `cargo deny check` | vert ; sur la copie « avant », il signale RUSTSEC-2026-0691, 0692 et 0693 |
| `cargo update -p wasmtime --precise 48.0.12` rejoué sur une copie de `HEAD` | `Cargo.lock` identique à celui de la session : les lignes `windows-sys` viennent de cette commande |
| `cargo check` des cibles de fuzz (copie) | vert |
| `python3 -m unittest discover -s tools/tests` | 30 tests, vert |
| Corpus en release, avant et après | mêmes chiffres : 4570 / 81 / 46 / 13, 0 panique, 1 délai dépassé (`isartor-6-1-12-t01-fail-a.pdf`, dans les deux). Rapports identiques cause par cause, hors durées, chemins et tableau par lot |

`app/ui/` n'a pas changé : ni `build_ui.py` ni `tools/ui_smoke/` n'ont été lancés.

## 2. Cas essayés

### Annexe

| Fichier, commande | Avant | Après | Verdict |
|---|---|---|---|
| `xref-bomb-16`, `info` | 2,0 s, 712 Mio | 0,1 s, 78 Mio, limite nommée | bon |
| `xref-bomb-64`, `info` | non rejoué | 0,2 s, 142 Mio | bon |
| `xref-bomb-250`, `info` | avorté | 0,3 s, 305 Mio | bon |
| `objstm-bomb-8x200`, `rewrite` | écrit, 1797 Mio | **refusé**, 229 Mio | D2 |
| `objstm-bomb-40x200`, `rewrite` | avorté | refusé, 236 Mio, limite nommée | critère tenu, mais message faux (D2) |

### Variantes du flux xref (`T/scripts/gen.py`)

| Cas | Obtenu après | Verdict |
|---|---|---|
| `/W [0 1 0]` ; `/W [1 1 1]` type 1 à l'offset 0, puis type 2 ; `/Index` à 600 plages | 0,2 à 0,4 s, 305 Mio au plus, plafond d'entrées nommé | bon |
| `/Index` à 300 plages qui se recouvrent | 0,6 s, plafond de lignes nommé | bon |
| `/Index` énorme ; `/W [0 0 0]` | erreur claire | bon |
| 10 sections `/Prev` sous le plafond ; idem en hybride `/XRefStm` | 90 Mio, plafond partagé | bon |
| 60 sections relistant les mêmes objets | 1,3 s, plafond de lignes | bon |
| 60 puis 400 sections `/Index [0 0]`, filtre double (42 Ko, 283 Ko) | 7,5 s puis **54,5 s**, 260 Mio | D4 (60 sections avant : 8,3 s) |
| 1,5 million de `null` compressés, table saine | `info` 0,2 s, `rewrite` 1,6 s, tout écrit | bon |

### Cache des flux d'objets (`T/scripts/gen2.py`, sonde `T/probe`)

| Cas | Avant | Après | Verdict |
|---|---|---|---|
| 3 flux de 200 Mio en alternance, 150 pages, `rewrite` | 0,9 s, 772 Mio | **41,5 s**, 661 Mio, écrit | D5 |
| idem, `pages extract` | 0,8 s, écrit | **46,1 s, refusé** | D5 |
| 300 flux de 2 Mio en alternance, `pages extract` | 1,0 s, 1209 Mio | 16,2 s, 526 Mio | D5 |
| 2 flux de 250 Mio, 2000 pages en alternance | 0,6 s | 0,6 s, 511 Mio | bon |
| 8 flux de 200 Mio lus dans l'ordre, `rewrite` | 2054 Mio | 2,2 s, 662 Mio | bon |
| Flux dont l'index dépasse le plafond (12 millions de paires) | non mesuré | refusé en 0,3 s, limite nommée | bon |
| Flux qui échoue, 250 Mio, 100 000 objets, `rewrite` | plus de 40 s (arrêté) | 0,1 s | bon, décision 4 prouvée |
| 8 threads sur un même `Document` | — | ni blocage ni panique, 1,9 Gio au plus | bon |
| `max_retained` à 0, 1, 100, 5000 et `usize::MAX` | — | erreurs nommées, pas de panique | bon |

### Fusion et pages

| Cas | Avant | Après | Verdict |
|---|---|---|---|
| `merge` de 9 fois un fichier de 491 Ko | 4616 Mio | 4332 Mio | D3 |
| `merge` de 14 fois ce fichier (6,9 Mo) | avorté | **avorté** | D3 |
| 16 pages avec un tableau direct de 14 Mio, 230 Ko, `links` | avorté | **avorté** | D1 |
| 60 numéros sur le même objet page, 15 382 octets, `links` | avorté | **avorté** | D1 |
| 20 numéros, 14 961 octets, `links` et `merge` | — | **avorté** | D1 |

### Corpus et régression

`T/scripts/cmp.py` lance `info`, `links`, `rewrite` et `pages extract 1` avec les deux binaires sur les 4711 fichiers, et compare codes de sortie, textes et octets écrits : **0 différence**. Témoin : le script signale bien `d-pad17.pdf`, qui diffère. La fixture `xref-bomb-16.pdf` est reproduite à l'octet près par `generate_xref_bomb`.

### Les tests détectent-ils une faute ? (`T/scripts/mutate.py`, dans une copie)

14 fautes injectées une à une, 13 détectées : plafonds de section, de `/Prev` et de lignes, budget partagé, entrées libres ignorées, plafond de `recover`, erreur non mémorisée, éviction, LRU, relectures, coupe à 16 Mio, limites avalées par `writer` et par `ops`, index non pesé.
Une survit : supprimer `budget.check(&section.entries, stm)` dans `load_section` (voir D7).

## 3. Défauts

### D1 — Les dictionnaires de page compressés font encore avorter le noyau (à corriger, le plus grave)

- **Reproduction** : `T/bombes/e-sh20.pdf` (14 961 octets). Un object stream dont l'en-tête donne 20 numéros au même offset ; l'objet est une page avec `/J [0 0 0 …]`, 7 Mi d'entiers, sous la coupe de 16 Mio. `fyp links e-sh20.pdf` : `memory allocation of 402653184 bytes failed`, SIGABRT. Avec 4 pages, `links` prend 1,3 Gio et `merge` 4 Gio.
- **Cause** : `ops::walk` garde le dictionnaire complet de chaque page dans `Page.dict`. Le plafond du cache ne compte pas les objets une fois analysés.
- **Portée** : `session::page_infos`, dans l'application, appelle `ops::pages` dès l'ouverture. Lu dans le code, non exécuté.
- **Documentation** : `SECURITY.md` cite les attributs hérités, la réécriture et les liens. L'entrée de backlog sur la réécriture parle de `Writer::emit` et de `Builder::out`. Ni l'une ni l'autre ne couvre ce chemin de lecture. L'« Objectif » (« ouvrir, décrire, réécrire ou fusionner ») n'est donc pas atteint, et la décision 8 demande au minimum de le nommer.
- **À décider par la session** : borner la somme des objets de page retenus, ou nommer le chemin dans les deux documents.
- **Test si corrigé** : `crates/fyp-core/src/ops.rs`, `pages_of_compressed_dictionaries_stay_bounded`. PDF fabriqué dans le test, N numéros sur le même offset ; il compte les octets ou objets retenus et attend une erreur qui nomme la limite.

### D2 — Fausse erreur « objet de plus de 16 Mio » (à corriger, régression)

Dans `Document::get_compressed`, la condition `parsed.is_err() || parser.pos() >= cut.len()` se trompe dans deux cas, dès que le flux décodé s'étend plus de 16 Mio après l'objet :

- **Objet court suivi de blancs** : après un dictionnaire ou un entier, le parseur lit le jeton suivant et traverse les blancs jusqu'à la coupe. `T/bombes/d-pad17.pdf` (page de 55 octets, flux de 17 Mio) et `e-ws-int.pdf` (`42`) sont refusés ; ils étaient écrits avant. C'est aussi pourquoi `objstm-bomb-8x200.pdf` n'est plus réécrit.
- **Erreur de syntaxe loin de la coupe** : `T/bombes/e-broken-real.pdf`, un objet `<< /A [1 2 >>` puis 200 000 petits objets ordinaires, sans remplissage. Avant, l'objet cassé était laissé de côté et le reste écrit ; maintenant tout le `rewrite` échoue. Le commentaire du test (« A syntax error far from the cut is still reported as such ») n'est vrai que pour un flux de moins de 16 Mio.

Aucun fichier du corpus n'est touché, faute de flux aussi gros.

- **Tests à ajouter** dans `crates/fyp-core/src/document.rs` : `a_short_object_followed_by_much_white_space_is_read` (dictionnaire et entier, 17 Mio d'espaces, attend l'objet) et `a_syntax_error_in_a_large_object_stream_is_not_a_limit` (attend `BadObjectStream`, et une réécriture qui réussit).
- Les tests actuels manquent le cas : `pages_in_padded_streams` s'arrête à 4 Mio.

### D3 — `merge` additionne un cache de 512 Mio par document (à corriger, au moins dans les documents)

- **Reproduction** : `fyp merge` avec 14 fois `T/bombes/d-8x64.pdf`, 6,9 Mo en tout : avorté, comme avant la session.
- La décision 3 dit « par document » et le code la respecte. Mais l'« Objectif » cite la fusion, et `SECURITY.md` dit la mémoire des object streams bornée sans préciser « par document ouvert ».
- **Test si corrigé** : `crates/fyp-core/src/ops.rs`, `merging_many_documents_keeps_one_retained_cap`, qui compte les octets retenus sur l'ensemble des sources.

### D4 — Temps non borné sur la chaîne `/Prev` (backlog)

Une section `/Index [0 0]` à filtre double décode 250 Mio pour quelques centaines d'octets et ne débite aucune ligne du budget : 283 Ko coûtent 54,5 s, sans excès de mémoire. Antérieur à la session. Le backlog ne décrit que l'équivalent pour les object streams d'un fichier reconstruit.

### D5 — Le plafond échange de la mémoire contre du temps (backlog)

Un fichier de 614 Ko passe de 0,9 s à 41,5 s, et `pages extract` échoue après 46 s alors qu'il réussissait avec 773 Mio. Le coût est borné et documenté dans `architecture.md`, mais 64 fois 512 Mio laisse décoder 32 Gio. L'allocation n'est jamais rendue : un `Document` gardé ouvert refuse ensuite tout flux évincé. Constaté seulement sur des fichiers fabriqués.

### D6 — Un object stream inutile mais trop gros bloque la réécriture (backlog)

`T/bombes/e-garbage300.pdf` : page saine, et un object stream de 300 Mio que rien ne référence. `rewrite` réussissait, il échoue maintenant en nommant la limite de 256 Mio. Le changement est voulu et écrit dans `Writer::write` ; à signaler dans le rapport comme changement de comportement.

### D7 — Le contrôle du plafond dans `load_section` n'a pas de test propre (backlog)

`a_hybrid_stream_shares_the_entry_cap` passe sans ce contrôle, car la fusion `/Prev` rattrape l'excès. Test possible : même fichier sans `/Prev`, avec une table classique et un `/XRefStm` qui dépassent le plafond ensemble mais pas séparément.

## 4. Ce que je n'ai pas pu vérifier

- **L'application** (ouverture d'`e-sh20.pdf` dans la fenêtre) : pas de Windows ici. L'effet de D1 à l'ouverture est déduit du code.
- **Exécution en 32 bits** : `fyp-core` compile pour `wasm32-wasip1`, mais je n'ai exécuté aucun test sur cette cible.
- **Fichiers chiffrés** combinés aux bombes : non essayés.
- **L'exposition de `fyp-host` aux trois avis `wasmtime`** : non analysée ; j'ai seulement constaté que `cargo deny` ne les signale plus.
- **`cargo test --workspace`** : non lancé ; `fyp-app` n'a donc pas été testé ici.
- Les durées viennent d'une machine à 4 cœurs ; les ordres de grandeur comptent, pas les valeurs.
- Un nettoyage de `T/out/` (`rm`) a été refusé par un contrôle de sécurité ; je ne l'ai pas contourné. Mes fichiers restent sous `T/` (1,6 Go), à supprimer à la main si besoin.

---

# Second tour

> Le texte d'origine du second compte rendu n'a pas pu être enregistré mot
> pour mot : la session l'a perdu avant de l'écrire. Ce qui suit est le
> résumé de la session, pas les mots du testeur.

Le premier tour est corrigé : D1 et D2 ne se reproduisent plus. Dix-huit
fautes introduites exprès dans une copie, quatorze détectées par les tests.
Les quatre autres : trois débits du plafond dans `ops.rs` (attribut hérité
copié dans une page, copie d'un objet, ajout des pages) et `RELOAD_FACTOR`
à 64, qui est un réglage.

- **D8 (à corriger)** : la mémoire des petits dictionnaires est
  sous-estimée d'un facteur six environ. `[<<//>><<//>>…]` fait encore
  avorter `links` (`o-res-kids.pdf`, `w-10-15.pdf`) et la fusion de deux
  fois `t-dict-8-1p.pdf` sous 5,5 Gio. Tests demandés :
  `pages_full_of_tiny_dictionaries_stop_at_the_expansion_cap`,
  `copies_of_one_compressed_object_stop_at_the_expansion_cap`,
  `what_pages_inherit_counts_once_per_page`.
- **D9 (backlog)** : un object stream de plus de la taille limite d'un
  objet, dont le dernier objet est vide ou non fermé, ou dont un objet suit
  autant de blancs, est refusé par `rewrite`.
- **D10 (backlog)** : 50 000 pages sans contenu qui héritent d'un
  `/Resources` direct de 60 polices sont refusées.
- **D11 (backlog)** : `rewrite` travaille de 14 à 17 s avant de refuser
  certains fichiers dont les flux ne tiennent pas ensemble dans le cache.
