# Relecture budget-de-decodage

Relu : le diff non committé et les trois fichiers non suivis, face au brief. Je n'ai lancé ni `cargo test`, ni `clippy`, ni `fmt`, comme demandé : leur résultat n'est pas vérifié ici. J'ai exécuté le `fyp-after.exe` déjà compilé (17 h 43, après la dernière modification des sources) sur les fichiers de `target/agents/budget/atk/`, sans rien écrire. L'arbre de travail a le même `git status` après mon passage.

## Bloquant

Rien.

## À corriger

1. **Un prédicteur coûte bien plus que ce que le budget compte.**
   - Le commentaire de `Spent` (`filters.rs`) dit qu'un octet rendu coûte « about a nanosecond ». C'est faux dès qu'il y a un prédicteur : `tiff1.pdf` (724 octets, un flux de 60 Mio, TIFF à 1 bit) prend 1,1 à 1,3 s, soit près de 19 ns par octet.
   - `tiff50.pdf` (23 Ko, 50 flux) prend 3,2 à 3,5 s à `fyp info` (quatre mesures), contre 5,4 s avant la session. Il n'est pas dans le tableau du brief, mais c'est la même attaque, et elle dépasse les deux secondes visées.
   - Par extrapolation, non mesurée : deux flux proches de 256 Mio passent le budget, soit une dizaine de secondes, et le scan puis le document paient chacun leur part.
   - De plus, `decode_chain` compte `out.len()` quand l'étage réussit, donc la taille après prédicteur. Avec un prédicteur PNG et des lignes d'un octet, la sortie vaut la moitié de ce qui a été décompressé. Un prédicteur qui échoue est, lui, compté en entier.
   - Remède : compter `inflated.max(out.len())`, majorer les octets passés par un prédicteur, corriger le commentaire, et ajouter un test qui vérifie le compte d'un prédicteur réussi. Sinon, le dire dans `docs/architecture.md` et compléter le backlog (voir plus bas).

2. **Dans le document ouvert, un object stream qui échoue avant le décodage ne coûte presque rien au budget.**
   - Dans `Document::load_object_stream`, `parse_at` copie les données du flux et les déchiffre. Un `/N` ou un `/First` absent, ou un objet qui n'est pas un flux, sort ensuite avec `spent` à zéro.
   - Dans `decode_chain`, `spent.taken` n'est ajouté qu'après `filter_chain` : plus de dix filtres, ou un `/Filter` invalide, ne comptent rien non plus.
   - `StreamCache::insert` ne débite alors que le poids de l'erreur. Des flux qui se chevauchent gardent donc sur ce chemin un coût quadratique, plus lourd si le fichier est chiffré. Cela contredit l'objectif (« un travail borné par la taille du fichier ») et la décision 5.
   - Lu dans le code, non mesuré, et antérieur à la session.
   - Remède : débiter `data.len()` dès que le flux est parsé, sans le compter une seconde fois dans `decode_chain`, avec un test de flux chevauchants sans `/N`.
   - Les deux autres lecteurs ne sont pas touchés. Le scan lit des tranches disjointes, et la chaîne `/Prev` s'arrête au premier échec.

3. **« Relire n'use rien » est faux pour un flux déjà évincé.**
   - `evicted` n'est jamais vidé, et `StreamCache::insert` le teste en premier. Un flux sorti une fois du cache faute de place débite donc `reloads` à chaque relecture, même après `release_decoded`. Un document dont les flux ne tiennent pas ensemble s'use bel et bien.
   - Le comportement est ancien, et le backlog le dit déjà (« l'allocation n'est jamais rendue à un `Document` gardé ouvert »). Ce sont les phrases nouvelles qui sont trop larges : le commentaire de `loaded` dans `document.rs` (« decoded again for free », « does not wear out ») et `docs/architecture.md` (« n'use rien, et un document peut rester ouvert des heures »).
   - Remède : ajouter « tant que ses object streams tiennent ensemble dans le cache ».

4. **Deux chiffres différents pour la même mesure du corpus.**
   - Le commentaire de `MIN_TAKEN` et `TAKEN_FACTOR` (`filters.rs`) dit 0,98 fois le fichier, en comptant ce que les filtres se passent. `docs/architecture.md` et le brief disent 0,93.
   - `target/agents/budget/measure/src/main.rs` n'additionne que les octets bruts des flux, pas ce que les filtres se passent. Le 0,93 ne correspond donc pas à la définition de `taken`, et je n'ai pas trouvé d'où vient le 0,98.
   - Remède : garder un seul chiffre et dire ce qu'il compte.

5. **Le coût de l'en-tête n'est ni testé ni documenté.**
   - `ObjectStream::header_cost` est une vraie protection : `pairs30-rebuilt.pdf` passe de 8,6 s à 0,4 s. Aucun test ajouté ne la couvre. À la lecture, la retirer ne ferait échouer aucun d'eux.
   - `docs/architecture.md` ne parle que des octets que les filtres rendent, alors que le second compte reçoit aussi 12 fois `/First`, et au moins le poids du flux en mémoire dans le document ouvert.
   - Remède : un test à gros en-tête, et une phrase dans la documentation.

6. **Le commentaire de `Spent::given` promet plus que le code.**
   - Il dit « those of a filter that failed included ». Un échec d'ASCII85 après une longue sortie compte zéro (`Err(_) => 0`), et un dépassement de limite est compté à `max_output`.
   - L'écart est sans danger : la sortie d'ASCII85 est bornée par son entrée, qui est comptée. Il suffit de préciser le commentaire.

7. **La description de la fixture est inexacte** (`tests/fixtures/README.md`).
   - « Les deux ou trois premiers sont lus » : d'après les comptes, c'est deux. Le budget est de 65 536 + 4 × 13 552 = 119 744 octets, et chaque flux en prend un peu plus de 60 000.
   - « Une dizaine de secondes » : `fyp-before.exe` y met 3,9 s ici (une mesure). L'en-tête de `decode_budget.rs` annonce « some fifteen seconds » pour ce type de fichiers. Donner une durée mesurée sur cette fixture, ou dire « plusieurs secondes ».

8. **`DecodeLimits::max_output` a un second rôle que sa documentation publique ne dit pas.** Il est décrit comme le plafond d'un étage de filtre. Il est maintenant aussi la part fixe du budget de chaque lecteur : qui le baisse par `open_with_limits` réduit aussi ce que tout le document peut décoder. Une phrase suffit.

## Pour le backlog

Tout vise `docs/backlog-technique.md`.

- À ajouter :

  `- [ ] **La recherche d'une signature ignore /SigFlags quand le budget de décodage est épuisé** (consigné le 1er janvier 2027, session budget-de-decodage, relecteur ; lu dans le code). signature.rs, Search::read change toute erreur en « illisible » : un champ de signature rangé dans un object stream refusé par Error::LimitExceeded est passé, et is_signed répond non sans consulter /SigFlags, alors que son commentaire promet de le faire quand une limite arrête la recherche. Même effet, plus ancien, pour les autres limites. L'écriture complète d'un tel fichier est refusée. Remède : rendre Stopped sur Error::LimitExceeded.`

- À compléter, « Les prédicteurs et l'index d'un object stream coûtent plus que ce que compte la recherche d'une signature », si le point 1 n'est pas corrigé :

  `Le budget de décodage par document sous-compte aussi les prédicteurs : 50 flux à prédicteur TIFF d'un bit, 23 Ko, occupent encore fyp info 3,3 s (1er janvier 2027, session budget-de-decodage, relecteur).`

- À compléter, « Un object stream refusé pour une limite disparaît sans un mot quand la table est reconstruite » :

  `Depuis le 1er janvier 2027 (session budget-de-decodage), c'est aussi le cas de tous les object streams qui suivent l'épuisement du budget du scan. Ils sont lus dans l'ordre du fichier : ce sont les plus récents qui manquent, et une version plus ancienne d'un objet peut alors servir sans avertissement.`

- À ajouter, pour la clôture du palier :

  `- [ ] **Le CHANGELOG de la 0.6.2 ne dit rien des flux piégés** (consigné le 1er janvier 2027, session budget-de-decodage, relecteur). Ni chaine-de-filtres ni budget-de-decodage n'ont de ligne sous « Sécurité ».`

## Ce qui a été vérifié et tient

- **Les trois lecteurs sont couverts.** La chaîne `/Prev` et `/XRefStm` passent par le même `parse_stream_section`, le scan par `index_object_streams`, le document par `StreamCache`. Chacun vérifie son budget avant de parser le flux suivant, et aucun ne débite deux fois le même décodage. Deux fils qui chargent le même flux ne le débitent qu'une fois au premier décodage.
- **Premier décodage, éviction, `release_decoded`** : les trois cas sont séparés comme le veut la décision 3, à la réserve du point 3. Un clone emporte l'état du budget.
- **`text_read`** : la formule reste équivalente, soit les octets du flux plus ce que chaque filtre rend. Le coût de l'en-tête n'y entre pas. Seul l'échec change : il ne compte plus au pire cas.
- **Copie partielle** : inchangée. `resources.rs` garde son propre compte au pire cas avec `MOST_INFLATION`.
- **Entrées de backlog fermées** : les quatre le sont à raison. L'entrée réduite (recherche du catalogue) l'est aussi. Pour le nouveau décodage d'un flux en échec, la réserve du point 2 demeure.
- **Durées** : les fichiers du tableau passent entre 0,17 et 0,66 s avec `fyp info`, et `blanks50.pdf` en 0,17 s avec `fyp links`.
- **Périmètre** : aucun type public changé, `Cargo.lock` intact, pas d'`unsafe`, aucun fichier hors de `fyp-core`, `docs/` et `tests/`.
- **Non vérifié** : l'identité du corpus cause par cause, la compilation `wasm32-wasip1`, et les suites de tests.

**Verdict** : rien n'empêche le commit, l'objectif est atteint sur les fichiers du tableau, mais les points 1 et 2 laissent deux variantes de la même attaque mal comptées et méritent d'être corrigés dans cette session, avec les phrases inexactes des points 3 à 8.

## Seconde relecture

Relu le diff actuel et le compte rendu du testeur, sans lancer cargo. J'ai exécuté `fyp-after2.exe`, compilé après la dernière modification des sources, sur les fichiers de `atk/` et la fixture.

### Les huit points

1. **Prédicteur : corrigé.** Le compte prend ce qui a été décompressé, plus 16 fois les octets passés par le prédicteur. `tiff50.pdf` passe de 3,3 s à 1,1 s, avec `info` comme avec `links`. `a_predictor_costs_more_than_what_it_gives` et la variante `Predicted` le couvrent pour le document et pour le scan. Un flux seul de 250 Mio reste long : le backlog le dit.
2. **Échec avant décodage : corrigé.** Le débit précède `filter_chain`, et `/N` ou `/First` absent débite les données du flux. Aucun chemin ne compte deux fois. Le test `OverlappingWithoutCount` échouerait sans la correction. Un objet qui n'est pas un flux ne débite toujours que le poids de son erreur, ce qui est acceptable : rien n'est décodé.
3. **Relecture après éviction : corrigé**, dans le commentaire de `loaded` et dans `architecture.md`.
4. **0,93 et 0,98 : corrigé.** Un seul chiffre reste, avec ce qu'il mesure (avant décodage).
5. **Coût de l'en-tête : corrigé.** `LongHeader` et `BrokenHeader` le testent, et `architecture.md` le décrit.
6. **Commentaire de `Spent::given` : corrigé.**
7. **Fixture : corrigé** dans `tests/fixtures/README.md`.
8. **`max_output` : corrigé** dans la documentation publique.

Points du testeur :

- **D1, D2 et D6** sont corrigés. Les deux comptes et `/XRefStm` ont maintenant leur test.
- **D3 et D4** sont au backlog.
- **D5** complète l'entrée existante sur les relectures.
- **D7** ne demandait rien.

### Bloquant

Rien.

### À corriger

- **`/SigFlags` n'est pas toujours cru quand une limite joue.** `limited` traite bien un champ, une page ou un widget refusé. Mais si c'est le catalogue qui est refusé, `is_signed` répond « non » sans commencer la recherche. Si c'est l'objet `/AcroForm`, `sig_flags` relit le même objet, échoue, et la réponse est encore « non ». Le commentaire de `is_signed` (« keeps one of the objects it needs from being read, the document's own word is taken ») et l'entrée de backlog (« Quand la table est bonne, un objet refusé pour une limite fait maintenant croire `/SigFlags` ») promettent donc trop. Lu dans le code, non essayé. Le plus court est de préciser les deux phrases : « sauf si c'est le catalogue ou `/AcroForm` lui-même, qui porte `/SigFlags` ». Répondre « oui » dans ce cas serait un choix de comportement, à laisser au backlog.

### Pour le backlog

- La ligne proposée sur le CHANGELOG n'a pas été reprise. La section 0.6.2 ne mentionne toujours ni `chaine-de-filtres` ni `budget-de-decodage`. À ajouter au backlog, ou à noter dans le rapport pour la clôture du palier.

### Effets des corrections, vérifiés

- **Recherche d'une signature** : une signature trouvée l'emporte toujours sur `limited`. Le prédicteur compte aussi dans `text_read`, comme le dit le backlog. Le cas `/ASCIIHexDecode` de `tests/signature.rs`, qui attendait « non », attend maintenant un arrêt : c'est le changement voulu, et la réponse est plus prudente.
- **Flux xref sains à prédicteur PNG** : ils comptent désormais 17 fois leur taille décompressée. Il reste de la place pour une quinzaine de Mio plus 7,5 fois le fichier.
- **Copie partielle** : inchangée.
- **Durées** : tous les fichiers de `atk/` et la fixture répondent entre 0,07 et 1,1 s, avec `info` et avec `links`.
- **Corpus** : un nouveau relevé existe (`corpus-after2.md`). Le début de sa comparaison avec le précédent ne montre que des durées. Je ne l'ai pas comparé en entier, ni avec l'état d'avant la session.
- **Non vérifié** : les suites de tests, `clippy`, `wasm32-wasip1`, et le résultat des mutations de `mut.py` et `mut2.py`.

**Verdict** : les huit points sont corrigés et rien n'est cassé à la lecture ; le commit peut se faire une fois précisées les deux phrases sur `/SigFlags`.
