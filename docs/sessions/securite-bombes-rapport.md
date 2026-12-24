# Rapport — session securite-bombes : un PDF ne fait plus avorter le noyau faute de mémoire

Session menée dans le cloud le 24 décembre 2026, sur la branche
`claude/project-thread-lep9jw`, après la validation des décisions par
Martin. `app/`, `fyp-host`, `fyp-cli` et `fyp-plugin-api` n'ont aucun
changement de code.

## 1. État des lieux et choix retenus

Les deux failles se reproduisent telles que l'audit les décrit. Un petit
fichier compressé pouvait demander plusieurs gigaoctets, et le programme
s'arrêtait net. Trois plafonds les ferment :

- **La table des objets** compte au plus un million d'entrées, plus une par
  tranche de 4 octets de fichier, pour toute la chaîne `/Prev` et
  `/XRefStm`. Au-delà, l'erreur nomme la limite et la reconstruction prend
  le relais, sous le même plafond.
- **Les flux d'objets décodés** sont gardés dans un cache de 512 Mio
  (`DecodeLimits::max_retained`) qui évince le plus anciennement utilisé.
  Un échec est retenu lui aussi.
- **Les objets une fois lus** ont leur plafond (`Document::expansion_cap`).
  Le brief ne le prévoyait pas, mais l'objectif en dépend : le testeur a
  montré qu'un PDF de 15 Ko épuisait la mémoire sans passer par la table ni
  par le cache.

Questions que le brief me laissait :

| Question | Réponse |
|---|---|
| Mécanisme de la décision 1 | Un plafond du nombre d'entrées et un plafond des lignes lues (huit fois plus), partagés par la chaîne. Le fichier le plus dense du corpus a une entrée pour 23 octets, le plus gros en a 65 564. |
| Valeur du plafond de la décision 3 | 512 Mio : quarante fois le plus gros besoin du corpus (13 Mo). |
| Entrée de backlog sur les fichiers reconstruits | Réduite, pas fermée : leur mémoire est bornée, pas leur durée. |

**wasmtime (décision 6).** `fyp-host` n'active que `runtime`, `cranelift`,
`std` et `parallel-compilation`. Aucun des trois avis ne l'atteint :
RUSTSEC-2026-0691 demande les fibres asynchrones, 0692 le compilateur
Winch, 0693 le ramasse-miettes.

**Changements de comportement**, tous constatés sur des fichiers fabriqués :

- `rewrite` et les opérations de pages rendent une erreur quand une limite
  empêche de lire un objet. Avant, l'objet était laissé de côté sans le
  dire. Un flux d'objets trop gros mais inutile bloque donc la réécriture
  (testeur D6).
- Un objet compressé de plus de 8 Mio est refusé (le plus gros du corpus
  fait 2 Mo), ainsi que quelques fichiers bizarres (D9, D10, au backlog).
- `DecodeLimits` a un champ public de plus : un programme qui construit
  cette structure champ par champ doit l'ajouter.

**Ce qui n'est pas fermé.** La lecture des signets et des liens, la fusion
et le découpage en très nombreuses parties ont encore des chemins sans
plafond. `SECURITY.md` le dit, chaque cas est au backlog. Je recommande une
session de suite.

## 2. Commandes et permissions

Aucune nouvelle ni modifiée.

## 3. Fichiers modifiés

| Fichier | Ce qui change |
|---|---|
| `Cargo.lock` | `wasmtime` 48.0.12 et ses crates, par la seule commande de la décision 6. |
| `crates/fyp-core/src/xref.rs` | Plafond d'entrées et de lignes partagé par la chaîne ; sept tests. |
| `crates/fyp-core/src/filters.rs` | `DecodeLimits::max_retained`. |
| `crates/fyp-core/src/document.rs` | Cache borné, échecs retenus, taille maximale d'un objet compressé, `expansion_cap` ; tests. |
| `crates/fyp-core/src/object.rs` | Mesure de la mémoire d'un objet ; un test. |
| `crates/fyp-core/src/ops.rs` | Le parcours des pages et les copies débitent le plafond ; les attributs hérités sont partagés. |
| `crates/fyp-core/src/recover.rs` | La reconstruction suit le plafond d'entrées ; un test. |
| `crates/fyp-core/src/writer.rs` | Une limite est une erreur, plus un objet perdu ; sortie plafonnée. |
| `crates/fyp-core/tests/document.rs`, `fixtures_gen.rs` | Test et générateur de la fixture. |
| `tests/fixtures/xref-bomb-16.pdf`, `README.md` | Le flux xref de 16 Ko, 16 Mio décodés. |
| `fuzz/fuzz_targets/document.rs`, `filters.rs`, `navigation.rs` | Une ligne chacun, imposée par le nouveau champ. |
| `SECURITY.md`, `docs/architecture.md` | Ce qui est garanti, ce qui ne l'est pas encore, les plafonds. |
| `docs/backlog-technique.md`, `docs/feuille-de-route.md` | Voir § 5 ; ligne de la session. |
| `docs/sessions/securite-bombes*.md` | Brief, tests, relecture, rapport, bilan. |

Hors de mon fait : `tools/fetch_corpus.py`, refusé par le réseau du cloud,
avait réécrit `tests/corpus/SOURCES.md` ; remis dans son état d'avant.

`CHANGELOG.md` n'est pas touché : le dépôt l'écrit à chaque version.

## 4. Découpage en commits

1. `chore(deps): update wasmtime to 48.0.12` — `Cargo.lock`.
   Pourquoi : trois avis de sécurité visent la version précédente, même si
   aucun ne nous atteint.
2. `fix(core): bound the memory a PDF can claim` — `crates/fyp-core`,
   `fuzz`, `tests/fixtures`, `SECURITY.md`, `docs/architecture.md`.
   Pourquoi : un fichier de quelques Ko arrêtait le programme. Les plafonds
   se tiennent, un seul d'entre eux laisserait la faille ouverte.
3. `docs: record session securite-bombes` — `docs/sessions`,
   `docs/backlog-technique.md`, `docs/feuille-de-route.md`.
   Pourquoi : garder les décisions, les essais et ce qui reste à faire.
4. `docs: add the spoken summary of session securite-bombes`.

## 5. Backlog technique

Réduite : « Les object streams d'un fichier reconstruit sont tous décodés à
l'ouverture ».

Ajoutées, datées du 23 décembre 2026 (audit, décision 9) : chemins acceptés
par les commandes de la fenêtre ; mot de passe par `--password` ;
exécutables Windows non signés ; chaîne de filtres sans longueur maximale ;
`ci.yml` et `fuzz.yml` sans `permissions` ; `fyp run` et `./plugins` ;
aucune cible de fuzz ne mesure la mémoire.

Ajoutées, datées du 24 décembre 2026 : arbres de noms et champs de
formulaire d'une fusion ; un cache par document fusionné ; flux décodés de
nouveau ; durée d'une chaîne `/Prev` ; titres de signets et destinations ;
`ops::split` ; débit d'un flux en échec ; fichiers bizarres refusés ;
lenteur de `fyp links` sur un `/Resources` hérité.

## 6. Testeur et relecteur

Deux tours chacun, le maximum. Leurs seconds textes n'ont pas pu être
enregistrés mot pour mot ; les fichiers portent un résumé, signalé comme tel.
**Ni l'un ni l'autre n'a relu les corrections du second tour** : elles ne
sont vérifiées que par les tests et les scripts du § 7.

| Défaut | Correction | Test |
|---|---|---|
| D1 : des pages compressées font avorter | `expansion_cap` | `many_numbers_for_one_compressed_page_stop_at_the_expansion_cap` |
| D2 : fausse erreur de limite sur un objet court | relecture à la borne de l'objet suivant | `a_short_object_before_megabytes_of_white_space_is_read`, `a_syntax_error_in_a_large_object_stream_is_not_a_limit` |
| D4 : lignes hors de toute plage non comptées | débitées ; le reste au backlog | `rows_no_subsection_claims_are_bounded_too` |
| D5 : 41 s passées à relire des flux | `RELOAD_FACTOR` de 64 à 16 ; backlog | `going_round_streams_that_do_not_fit_together_ends` |
| D7 : contrôle hybride sans test | test seul | `a_table_and_its_hybrid_stream_are_capped_together` |
| B1 : `/Kids` et attributs hérités non débités | débités | `what_a_nested_page_tree_holds_counts_in_the_expansion_cap` |
| B1, second tour : dictionnaire hérité recopié à chaque niveau | valeurs partagées | `what_pages_inherit_counts_once_per_page` (compte une fois par page, pas la recopie par niveau) ; le fichier à 40 niveaux est rejoué à la main |
| D8 : petits dictionnaires sous-estimés | mesure des nœuds et de la place libre | `the_footprint_of_small_containers_counts_their_spare_room`, `pages_full_of_tiny_dictionaries_…`, `copies_of_one_compressed_object_…` |
| Trouvé par la session en rejouant les fichiers : la coupe d'un objet trop long tombait au milieu de `>>`, et `rewrite` retirait l'objet sans le dire | l'erreur nomme la limite | cas ajouté à `a_compressed_object_that_spans_too_much_…`, qui échouait avant |

Restent ouverts, au backlog : D3, D9, D10, D11 et les reliquats de D4 et D5.
D6 est voulu.

## 7. Ce qu'un script a déjà prouvé

**Le corpus, 4 711 fichiers, mêmes chiffres avant et après**, cause par
cause :

| Résultat | Avant | Après |
|---|---:|---:|
| Ouverts sans reconstruction, round-trip complet | 4570 | 4570 |
| Réparés, round-trip complet | 81 | 81 |
| Refusés à l'ouverture | 46 | 46 |
| Ouverts, round-trip en échec | 13 | 13 |
| Panique | 0 | 0 |
| Délai dépassé (`isartor-6-1-12-t01-fail-a.pdf`) | 1 | 1 |
| Durée | 75,4 s | 76,5 s |

`info`, `links`, `rewrite` et `pages extract` donnent en plus les mêmes
octets avant et après sur les 4 711 fichiers. Le corpus vient de clones du
jour (pdf.js 7204814, qpdf 007cd91, veraPDF bb75f4f), plus récents que
`tests/corpus/SOURCES.md`.

**Les fichiers de l'audit**, mémoire plafonnée à 5,5 Gio (mesurés avant les
dernières corrections ; rejoués depuis, sans arrêt brutal) :

| Fichier | Avant | Après |
|---|---|---|
| flux xref 16 Mio, `info` | 2,3 s, 712 Mio | 0,1 s, 78 Mio |
| flux xref 64 Mio, `info` | 9,3 s, 2,8 Gio | 0,1 s, 143 Mio |
| flux xref 250 Mio, `info` | avorté | 0,3 s, 305 Mio, lu |
| 8 flux d'objets, `rewrite` | 2,4 s, 1,8 Gio | 1,9 s, 630 Mio, mêmes octets |
| 40 flux d'objets, `rewrite` | avorté | 5 à 10 s, 636 Mio, écrit, 40 pages |

**Comptes des tests** (décision 7) : le flux xref de 16 Mio donnait une
entrée par octet décodé, 16 777 216 ; la table s'arrête maintenant à un
million environ. Cent objets d'un flux en échec le décodaient cent fois ;
une seule maintenant. Huit flux de 4 Mio restaient tous en mémoire ; sous un
plafond de 10 Mio, deux restent.

**535 essais** (107 fichiers hostiles, cinq commandes) : aucun arrêt faute de
mémoire, pic de 1,7 Gio. Un seul a été coupé par la limite de 90 s du
script : `links` sur un fichier de 5 000 pages, aussi lent avant la session
(backlog). Après la dernière correction, 255 de ces essais ont été rejoués,
aucun arrêt brutal.

Au vert aussi : tests et `clippy` de `fyp-core`, compilation pour
`wasm32-wasip1`, tests de `fyp-host` et `fyp-cli` avec `wasmtime` 48.0.12,
`cargo deny check`, compilation des cibles de fuzz. `fyp-app` n'est pas
testé ici : la CI s'en charge.

## 8. Checklist manuelle

Aucune.
