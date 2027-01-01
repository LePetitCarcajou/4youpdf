# Rapport de session chaine-de-filtres

1er janvier 2027, sur le PC de Martin, branche `claude/v0.6.2-filter-chain`,
partie de `main` (`73a6bb0`).

## 1. État des lieux et choix retenus

Un flux PDF peut nommer une suite de filtres, appliqués l'un après l'autre.
Chaque étage pouvait rendre 256 Mio, et rien ne limitait leur nombre : un
fichier de 613 octets occupait `fyp info` plus de 25 s. Le même code sert à
l'ouverture dans la fenêtre.

- **Plafonner le nombre de filtres ne suffisait pas** : trois filtres
  figeaient déjà l'ouverture. Deux plafonds, donc : dix filtres par flux, et
  64 Kio plus 16 fois les octets du flux pour tout ce que les filtres se
  passent de l'un à l'autre.
- **Les valeurs viennent du corpus** : sur 4 529 PDF, 163 flux enchaînent
  des filtres, deux au plus (trois dans un fichier aux noms inventés), et le
  premier ne rend jamais plus de 8,6 fois les octets du flux.
- **Le refus est une erreur de limite**, pas un objet laissé de côté : une
  réécriture s'arrête et le dit.

Questions laissées à la session :

- Textes : « data of a stream with more than 10 filters is not read » et
  « data the filters of a stream hand to one another would exceed the limit
  of N bytes ». Une limite de 0 s'écrit désormais « is not read ».
- Test de la recherche d'une signature : sa chaîne est maintenant refusée à
  bas coût. Le test affirme que la recherche va au bout, et un test de
  `filters.rs` garde le compte exact de chaque étage.

**Ce que la session ne règle pas.** Un petit fichier fait de dizaines de
flux piégés fige encore l'ouverture : 22 Ko, 19,7 s, comme avant. Il faut un
budget par document ; c'est une entrée prioritaire du backlog.

**Écart à la décision 3.** Quand la table du fichier est reconstruite, un
object stream refusé disparaît sans message, comme tout object stream
illisible à cet endroit. L'avalement est ancien ; il est documenté et au
backlog.

## 2. Commandes et permissions

Aucune.

## 3. Fichiers modifiés

| Fichier | Changement |
|---|---|
| `crates/fyp-core/src/filters.rs` | les deux plafonds ; `/DecodeParms` lu pour les seuls filtres présents ; une seule boucle pour les deux lectures ; quatre tests |
| `crates/fyp-core/src/lib.rs` | texte d'une limite de 0 |
| `crates/fyp-core/tests/filter_chain.rs` | nouveau : deux familles de fichiers, refus, lecture dans les limites, générateur des fixtures |
| `crates/fyp-core/tests/signature.rs` | un cas change d'attente (§ 1) |
| `crates/fyp-core/tests/roundtrip.rs` | les deux fixtures refusées exprès sont sautées |
| `tests/fixtures/filters-many.pdf`, `filters-empty-blocks.pdf`, `README.md` | fixtures et leur description |
| `docs/architecture.md`, `docs/feuille-de-route.md`, `docs/backlog-technique.md` | à jour |
| `docs/sessions/chaine-de-filtres*.md` | brief, compte rendu, relecture, rapport |

Hors de mon fait : rien. `Cargo.lock` n'a pas changé. `CHANGELOG.md` non
plus : la clôture du palier ajoutera cette session à la section 0.6.2.

**Pull request 44, fusionnée entre-temps.** Elle ajoutait dans `filters.rs`
une lecture sans perte, `decode_stream_whole`, avec sa propre boucle sur les
filtres. Les deux lectures passent maintenant par une seule boucle,
`decode_chain`, donc par les mêmes plafonds
(`a_chain_read_whole_has_the_same_limits`). La branche a été refaite sur
`main` (`8e1af33`) sous le nom `claude/v0.6.2-filter-chain-2`, sans envoi
forcé ; cette reprise est venue après la dernière relecture.

## 4. Découpage en commits

Un seul commit : `fix(core): bound what the filters of one stream may cost`.

Pourquoi : le code, ses tests, ses fixtures et sa documentation ne tiennent
pas l'un sans l'autre, et la pull request est fusionnée en *squash*.

## 5. Backlogs

`docs/backlog-technique.md` :

- fermée : « La chaîne de filtres d'un flux n'a pas de longueur maximale » ;
- réduite : « Une chaîne `/Prev` dont les sections décodent beaucoup… » ;
  mesures mises à jour : « Les object streams d'un fichier reconstruit… » ;
- ajoutées : « Un petit PDF fait de dizaines de flux piégés fige encore
  l'ouverture » (**prioritaire**) ; « Un object stream refusé pour une limite
  disparaît sans un mot quand la table est reconstruite » ; « Un flux sain
  mais très répétitif, encodé deux fois, est refusé » ; « `is_signed` répond
  « non » quand la signature est dans un flux refusé pour une limite ».

## 6. Testeur et relecteur

La session a été ouverte hors du dossier du dépôt : les sous-agents `testeur`
et `relecteur` n'y existaient pas. Leur consigne a été suivie par un agent
sans outil d'écriture de fichier (type « Explore »). Le testeur n'a pas pu
compiler ni enregistrer ses sondes ; la session a fait elle-même les fautes
injectées et les essais de `fyp rewrite` et `fyp outline`.

Un tour de correction, relu : rien ne reste ouvert dans le code.

| Défaut | Suite |
|---|---|
| D1, refus avalé dans un fichier reconstruit | documenté, backlog |
| D2 et D3, plusieurs flux dans un fichier | backlog, prioritaire |
| D4, « limit of 0 bytes » | corrigé, `the_refusal_of_a_long_chain_reads_well` |
| D4, flux répétitif refusé à tort | backlog |
| Relecteur 1 : `/DecodeParms` relu pour chaque élément du tableau | corrigé, `parameters_past_the_last_filter_are_not_resolved` |
| Relecteur 2 : le message donnait le reste du budget, pas la limite | corrigé, `filters_hand_little_to_one_another` |
| Relecteur 3 : le compte des étages n'était plus testé | corrigé, même test, compte exact |
| Relecteur 4 à 6 : commentaire, test du texte, documentation | corrigés |

## 7. Ce qu'un script a déjà prouvé

- `cargo test` sur `fyp-core`, `fyp-cli` et `fyp-app`, `clippy` et `fmt` sur
  `fyp-core`, compilation pour `wasm32-wasip1`.
- Corpus : 4 529 fichiers, mêmes résultats fichier par fichier, avant et
  après.
- Les 16 fichiers piégés fabriqués : 0,1 s environ chacun, au lieu de 25 s
  et plus pour les pires ; `rewrite` et `outline`, essayés sur trois d'entre
  eux, s'arrêtent et nomment la limite.
- Trois fautes injectées dans une copie (pas de limite de nombre, pas de
  limite de ce qui est passé, somme non tenue) : chacune fait échouer un
  test.
- PDFium, sans fenêtre : 0,7 s au plus sur les six fichiers essayés.

Non essayé : ouvrir un de ces fichiers dans la fenêtre elle-même. Elle passe
par les mêmes fonctions du noyau.

## 8. Checklist manuelle

Aucune.
