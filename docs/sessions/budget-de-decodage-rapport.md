# Rapport de session budget-de-decodage

1er janvier 2027, sur le PC de Martin, branche `claude/v0.6.2-decode-budget`,
partie de `main` (`2c57eef`).

## 1. État des lieux et choix retenus

Depuis la session chaine-de-filtres, chaque flux a ses plafonds, mais rien
ne bornait leur somme : un fichier de 17 Ko fait de 50 flux piégés occupait
`fyp info` 5 à 15 s selon la charge de la machine.

- **Deux comptes, pas un** : un bloc deflate vide coûte des microsecondes
  par octet lu et ne rend rien ; un flux de blancs rend mille fois ce qu'il
  lit. Le budget compte ce que les filtres lisent (64 Kio plus 4 fois le
  fichier) et ce qu'ils rendent (`max_output`, 256 Mio, plus 128 fois le
  fichier).
- **Un budget par lecture de la structure** : la chaîne `/Prev`, le scan de
  reconstruction, le document ouvert. Un fichier sain mais abîmé passe par
  les trois.
- **Seul le premier décodage d'un object stream compte** : la fenêtre rend
  la mémoire et relit, un document ouvert ne s'use pas.

Ajouté après le testeur et le relecteur :

- le travail d'un prédicteur compte 16 fois sa taille, la lecture de
  l'en-tête d'un object stream 12 fois ;
- un flux refusé avant ses filtres compte aussi, puisqu'il a été copié.

**Un effet de bord corrigé.** `is_signed` passait sous silence un objet
refusé pour une limite. Avec le budget, un fichier piégé dont `/SigFlags`
annonce une signature aurait répondu « non signé » au lieu de « signé ». La
recherche croit maintenant `/SigFlags` dans ce cas, comme quand elle
rencontre sa propre limite.

**Ce que la session ne règle pas.**

- Un seul flux de 250 Mio à prédicteur coûte encore environ 4 s, deux fois si
  la table est reconstruite : le budget borne la somme, pas un flux seul.
- `fyp links` relit un long objet compressé pour chaque page qui le désigne :
  11 Ko, plus de 25 s. Ancien, sans rapport avec la décompression ; entrée
  prioritaire du backlog.
- Quand la table est reconstruite, les flux au-delà du budget sont laissés de
  côté sans message, comme tout flux illisible à cet endroit.

## 2. Commandes et permissions

Aucune.

## 3. Fichiers modifiés

| Fichier | Changement |
|---|---|
| `crates/fyp-core/src/filters.rs` | `Spent` (ce que coûte un décodage), `DecodeBudget` ; un échec compte ce qui a vraiment été décodé |
| `crates/fyp-core/src/document.rs` | le cache des object streams tient le budget du document ; relectures bornées dans les deux comptes |
| `crates/fyp-core/src/recover.rs`, `xref.rs` | le même budget pour le scan et pour la chaîne `/Prev` |
| `crates/fyp-core/src/signature.rs` | un objet refusé pour une limite fait croire `/SigFlags` |
| `crates/fyp-core/tests/decode_budget.rs` | nouveau : six tests et le générateur de la fixture |
| `crates/fyp-core/tests/signature.rs` | un cas change d'attente (§ 1) |
| `crates/fyp-core/tests/roundtrip.rs` | la fixture refusée exprès est sautée |
| `tests/fixtures/streams-long-to-decode.pdf`, `README.md` | fixture et sa description |
| `docs/architecture.md`, `docs/feuille-de-route.md`, `docs/backlog-technique.md` | à jour |
| `docs/sessions/budget-de-decodage*.md` | brief, compte rendu, relecture, rapport |

Hors de mon fait : rien. `Cargo.lock` n'a pas changé, aucun type public non
plus. `CHANGELOG.md` est laissé à la clôture du palier, qui y ajoutera cette
session et chaine-de-filtres, sous « Sécurité ».

## 4. Découpage en commits

Un seul commit : `fix(core): bound what the streams of a file may cost
together`.

Pourquoi : le code, ses tests, sa fixture et sa documentation ne tiennent pas
l'un sans l'autre, et la pull request est fusionnée en *squash*.

## 5. Backlogs

`docs/backlog-technique.md` :

- fermées : « Un petit PDF fait de dizaines de flux piégés fige encore
  l'ouverture » ; « Une chaîne `/Prev` dont les sections décodent beaucoup… » ;
  « Le nouveau décodage d'un object stream en échec… » ; « Un object stream
  abîmé peut faire arrêter trop tôt la recherche d'une signature » ;
- réduites, et renommées d'après ce qui reste : les object streams d'un
  fichier reconstruit (reste la recherche du catalogue) ; les prédicteurs
  (reste un flux seul) ; `is_signed` (reste la table reconstruite) ;
- complétées : « `ops::pages` ne compte pas le texte qu'il parcourt », qui
  devient **prioritaire** ; « Des object streams qui ne tiennent pas ensemble
  dans le cache… » ; « Un object stream refusé pour une limite disparaît sans
  un mot… ».

## 6. Testeur et relecteur

Comme pour chaine-de-filtres, les sous-agents du dépôt n'existaient pas dans
cette session, ouverte hors de son dossier : leur consigne a été suivie par
des agents sans outil d'écriture (type « Explore »). La session a fait
elle-même les fautes injectées et les essais de `fyp rewrite`.

Un tour de correction, relu.

| Défaut | Suite |
|---|---|
| Testeur D1, relecteur 1 : prédicteur sous-compté (3 à 11 s) | corrigé, `a_predictor_costs_more_than_what_it_gives` et `what_object_streams_inflate_to_is_bounded_too` ; reste un flux seul, backlog |
| Testeur D2, relecteur 5 : en-tête, octets rendus et `/XRefStm` sans test | corrigé, même test, `broken_object_streams_count`, `the_sections_of_a_prev_chain_share_one_budget` |
| Relecteur 2 : flux refusé avant ses filtres, non compté | corrigé, `broken_object_streams_count` |
| Testeur D3 : pages absentes sans un mot, table reconstruite | backlog |
| Testeur D4 : un long objet relu pour chaque page | ancien, backlog prioritaire |
| Testeur D5 : relectures après éviction | ancien, réduit par D1, backlog |
| Testeur D6, relecteur 3, 4, 6, 7, 8 : chiffres et commentaires | corrigés |
| Relecteur, seconde passe : `/SigFlags` n'est pas lu si la limite cache le catalogue ou `/AcroForm` | deux phrases précisées, backlog |
| Suite de tests : recherche d'une signature trompée par le budget | corrigé (§ 1), `object_streams_long_to_decode_do_not_make_the_search_last` |

## 7. Ce qu'un script a déjà prouvé

- `cargo test` sur `fyp-core`, `fyp-cli` et `fyp-app`, `clippy` et `fmt` sur
  `fyp-core`, compilation pour `wasm32-wasip1`.
- Corpus : 4 529 fichiers, mêmes résultats, cause par cause. Le testeur a
  aussi comparé les sorties de `info`, `links` et `outline` sur 1 912 fichiers,
  avant les corrections : aucune différence.
- Durées, avec le programme final :

| Fichier fabriqué | Avant | Après |
|---|---|---|
| 50 object streams de blocs vides | 11,5 s | 0,3 s |
| le même, table reconstruite | 15,7 s | 0,6 s |
| 60 object streams qui se chevauchent | 13,9 s | 0,2 s |
| 60 flux xref chaînés par `/Prev` | 13,9 s | 0,3 s |
| 50 flux de 60 Mio de blancs (`fyp links`) | 5,8 s | 0,2 s |
| 50 flux à prédicteur TIFF d'un bit | 5,4 s | 1,2 s |
| 200 object streams sains | 0,1 s, 200 pages | 0,1 s, 200 pages |

- `fyp rewrite` sur quatre de ces fichiers dont la table est bonne : une
  erreur qui nomme la limite, aucun fichier écrit, 2,1 s au plus.
- Neuf fautes injectées dans une copie, une par protection : chacune fait
  échouer un test.

Non essayé : ouvrir un de ces fichiers dans la fenêtre elle-même. Elle passe
par les mêmes fonctions du noyau.

## 8. Checklist manuelle

Aucune.
