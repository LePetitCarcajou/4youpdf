# Session budget-de-decodage — Un petit PDF rempli de flux piégés ne fige plus l'ouverture

**Type** : correctif de sécurité, palier v0.6.2, session ajoutée avant la
clôture · **Lancement** : `/session budget-de-decodage` · **Arrêt en
phase 1** : non · **Crates autorisés** : `fyp-core`. Aucune dépendance
nouvelle, `Cargo.lock` inchangé.

> Martin a répondu « oui vas y » le 1er janvier 2027 à la question de
> corriger cette variante avant la 0.6.2. Le brief et ses choix techniques
> sont de Claude.

## À lire d'abord

- `docs/backlog-technique.md` : « Un petit PDF fait de dizaines de flux
  piégés fige encore l'ouverture » (visée) ; « Une chaîne `/Prev` dont les
  sections décodent beaucoup et ne rendent aucune ligne n'a pas de borne de
  temps » et « Les object streams d'un fichier reconstruit sont tous décodés
  à l'ouverture » (visées aussi) ; « Un object stream abîmé peut faire
  arrêter trop tôt la recherche d'une signature » (voisine).
- `crates/fyp-core/src/filters.rs` : `decode_chain` ; `document.rs` :
  `StreamCache`, `object_stream` ; `xref.rs` : `Budget` ; `recover.rs` :
  `index_object_streams`.
- `docs/sessions/chaine-de-filtres-tests.md`, défauts D2 et D3.

## Ce qui a été mesuré avant d'écrire

`fyp info` de `main` (`2c57eef`), en release, sur le PC de Martin.

| Fichier fabriqué | Taille | Durée |
|---|---|---|
| 50 object streams de blocs deflate vides | 17 Ko | 11,5 s |
| le même, table reconstruite | 17 Ko | 15,7 s |
| 60 object streams qui se chevauchent | 20 Ko | 13,9 s |
| 60 flux xref de blocs vides, chaînés par `/Prev` | 17 Ko | 13,9 s |
| 50 object streams de 60 Mio de blancs (`fyp links`) | 23 Ko | 5,8 s |

Un octet de bloc deflate vide coûte près de 4 µs à lire et ne rend rien ; un
octet rendu coûte environ 1 ns. Il faut donc compter les deux.

Dans le corpus, les flux de structure d'un vrai fichier font au plus
0,93 fois sa taille avant décodage, et 8,5 fois après (13 Mo au plus).

## Objectif

Lire la structure d'un document (sa table, ses object streams) coûte un
travail borné par la taille du fichier, plus une constante. Les fichiers du
tableau sont lus ou refusés en deux secondes au plus, et aucun fichier du
corpus aujourd'hui lu ne cesse de l'être.

## Décisions retenues (recommandation de Claude, 1er janvier 2027)

1. **Un budget de décodage**, en deux comptes : les octets que les filtres
   lisent (64 Kio plus 4 fois le fichier) et ceux qu'ils rendent (256 Mio
   plus 128 fois le fichier).
2. **Chaque lecteur a le sien** : la chaîne `/Prev`, le scan de
   reconstruction, le document ouvert. Un fichier sain abîmé passe par les
   trois, et le deuxième ne doit pas priver le troisième.
3. **Le document ne compte que le premier décodage de chaque object
   stream.** Un document gardé ouvert des heures, dont la mémoire est rendue
   puis reprise, ne s'use pas. Les relectures gardent leur propre borne.
4. **Ce qui est déjà lu reste lisible** quand le budget est épuisé ; le reste
   est une `Error::LimitExceeded`.
5. **Le compte est exact**, échec compris : un flux abîmé ne coûte que ce
   qu'il a vraiment produit.
6. **Aucun type public ne change.**

## Hors périmètre

- Les contenus de pages (`Document::decoded`), décodés un à un à la demande.
- `app/`, `fyp-cli`, `fyp-host`.

## Critère de fin

- Un test par lecteur, qui borne du travail et aurait échoué avant ; une
  fixture.
- Les fichiers du tableau en deux secondes au plus.
- Corpus identique, cause par cause.
- `cargo test` sur `fyp-core`, `fyp-cli` et `fyp-app`, `cargo clippy -p
  fyp-core --all-targets -- -D warnings`, compilation `wasm32-wasip1`.
- `docs/architecture.md`, `docs/feuille-de-route.md` et backlogs à jour.

## Pour le testeur

- Contourner le budget : flux qui se chevauchent, flux qui échouent,
  relectures après éviction, fichier reconstruit, hybride, chiffré.
- Un document sain refusé à tort : gros, très compressé, abîmé, gardé ouvert
  et relu après `release_decoded`, cloné, lu par deux fils.
- `target/agents/budget/gen.py` fabrique les fichiers du tableau ;
  `fyp-before.exe`, à côté, est le programme d'avant la session.

## Pour le relecteur

- Que les trois lecteurs sont couverts et qu'aucun ne compte deux fois.
- Que le changement de compte (décision 5) laisse juste la recherche d'une
  signature et la copie partielle.

## Après la session (Martin)

1. Relire la pull request, la fusionner en *squash*.
2. Clôture du palier v0.6.2, en session à part.
