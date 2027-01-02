# Architecture

## Vue d'ensemble

```
┌──────────────────────────────────────────────────────────┐
│  app/ (Tauri)          fyp-cli                            │  interfaces
├──────────────────────────────────────────────────────────┤
│  fyp-host   — découverte, sandbox WASM, permissions       │  hôte
├──────────────────────────────────────────────────────────┤
│  fyp-plugin-api — manifeste, traits, types d'échange      │  CONTRAT (versionné à part)
├──────────────────────────────────────────────────────────┤
│  fyp-conformance                                          │  services
├──────────────────────────────────────────────────────────┤
│  fyp-core — lexer, objets, xref, filtres, writer          │  noyau
├──────────────────────────────────────────────────────────┤
│  fyp-crypto — handler de sécurité standard (7.6)          │  primitives
└──────────────────────────────────────────────────────────┘
        plugins/* ──dépendent du contrat──▶ fyp-plugin-api
                  ··peuvent embarquer, dans leur binaire WASM··▶ fyp-core
```

Les flèches de dépendance vont toujours vers le bas. `fyp-core` ne connaît ni
les plugins, ni l'hôte, ni l'interface. Il s'appuie sur `fyp-crypto`, crate
feuille qui ne dépend d'aucune autre crate du projet : elle reçoit les valeurs
du dictionnaire `/Encrypt` et des octets, jamais des objets PDF.

Un module ne dépend jamais de l'hôte ni d'une interface. Il parle à l'hôte
par le seul contrat, et peut embarquer `fyp-core` comme bibliothèque : ce
code est compilé dans son binaire WebAssembly et s'exécute dans la sandbox,
sans rien lui accorder de plus (c'est le cas du module de fusion). Le noyau
compile donc aussi pour `wasm32-wasip1`, vérifié par la CI.

Quatre diagrammes Mermaid complètent ce document dans `diagrams.md` : les
couches et leurs dépendances, le parcours d'un fichier à l'ouverture, le
modèle objet face à la structure logique d'un document, et le cycle de vie
d'un module.

## Couches du noyau (`fyp-core`)

| Couche | Module | Norme | État |
|---|---|---|---|
| 1. Lexique | `lexer` | ISO 32000-2, 7.2 | fait, testé |
| Flux de contenu, lecture seule | `content` | ISO 32000-2, 7.8.2 | fait, testé ; dit seulement quelles ressources un contenu nomme |
| 2. Objets | `object`, `parser` | 7.3 | fait, testé |
| 3. Fichier | `version`, `xref` | 7.5 | fait, testé (table classique, flux xref, chaîne `/Prev`, `/XRefStm` des fichiers hybrides) |
| 4. Filtres | `filters` | 7.4 | fait, testé (Flate + prédicteurs TIFF/PNG, ASCIIHex, ASCII85, RunLength, `/Crypt`) ; LZW et filtres image à venir |
| 5. Chiffrement | `encryption` + `fyp-crypto` | 7.6 | fait, testé (révisions 2 à 6 : RC4 40 à 128 bits, AES-128, AES-256 ; mot de passe utilisateur ou propriétaire ; crypt filters `/StmF`, `/StrF`, `/Identity` et nommés ; `/EncryptMetadata`) ; chiffrement à l'écriture à venir |
| 6. Document | `document`, `recover` | 7.7 | fait, testé (objets via la xref et les object streams, catalogue, nombre de pages, xref reconstruite par scan) |
| 7. Écriture | `writer` | 7.5.5, 7.5.8 | fait, testé (table classique ou flux xref, round-trip sur toutes les fixtures, `fyp rewrite`) |
| 8. Opérations de pages | `ops` | 7.7.3, 12.3 | fait, testé (fusion avec une sélection de pages par document, extraction, découpage, rotation, suppression ; `fyp merge`, `fyp pages`, `fyp split`) |
| 9. Navigation | `navigation` | 7.9.2.2, 7.9.6, 12.3, 12.5.6.5, 12.6.4 | fait, testé (signets, liens d'une page, destinations nommées, actions `/GoTo` et `/URI` ; lecture seule ; `fyp outline`, `fyp links`) |
| 10. Signature | `signature` | 12.7.5.5, 12.8 | présence seulement, testée (`Document::is_signed`, lecture seule ; `fyp info`) ; aucune validation |

Principe de tolérance : la lecture accepte ce que les lecteurs majeurs
acceptent (xref reconstruite par scan, `/Length` faux, `endobj` manquant,
en-tête décalé, données Flate tronquées ou sans en-tête zlib). L'écriture est
stricte et produit toujours un fichier conforme.

Tolérances issues du rapport corpus, chacune avec sa fixture dans
`tests/fixtures/` : génération `65536` sur l'entrée libre de tête (bornée à
65535 au lieu de rejeter la table) ; entrée « en usage » à l'offset 0, dans
une table ou un flux xref, lue comme libre ; en-tête `%PDF-1.` sans chiffre
mineur (version 1.0) ; fichier sans `%PDF` mais commençant par un
commentaire et contenant des objets, tenté avec la version supposée 1.4,
`QuickInfo::header_present` valant alors `false`.

Seconde série, issue du nettoyage du rapport (septembre 2026), chacune avec
sa fixture et son test :

- `no-header-junk.pdf` — aucun `%PDF` et une première ligne quelconque :
  un fichier sans en-tête est tenté dès qu'il contient un en-tête d'objet
  `N G obj` dans son premier kilo-octet, comme le font Poppler et qpdf
  (« may not be a PDF file, continuing anyway »).
- `object-zero.pdf` — un objet `0 0 obj` listé « en usage » dans la table :
  l'objet 0 est la tête de la liste libre (7.5.4), jamais un objet ; l'entrée
  est lue comme libre, l'objet ignoré, y compris par le scan (qpdf
  `obj0.pdf`, `issue-99.pdf` dont le `/Root 0 0 R` cède la place au
  catalogue trouvé).
- `root-dangling.pdf` — table saine dont le `/Root` ne mène à rien : la
  vérification de la table exige que `/Root` désigne une entrée existante
  dont l'objet se parse en dictionnaire (un parsing complet, pour ce seul
  objet) ; sinon la table est rejetée et le scan retrouve le catalogue par
  son `/Type`.
- `startxref-off.pdf` — `startxref` pointe à côté de la table : avant de
  scanner, `Document` cherche la section à l'offset décalé de la position de
  l'en-tête (déchets avant `%PDF`, qpdf `leading-junk.pdf`), puis le mot-clé
  `xref` ou un flux `/Type /XRef` le plus proche dans une fenêtre de
  512 octets. La section trouvée est vérifiée comme les autres ; un mauvais
  choix mène au scan, pas à une lecture fausse. `Document::relocated_startxref()`
  signale la correction, `fyp info` l'affiche, le rapport corpus la compte
  (13 fichiers).
- `root-direct.pdf` — catalogue écrit directement dans le trailer
  (`/Root << … >>`, pdf.js `issue9105_other.pdf`) : accepté à la lecture,
  conservé par le scan, promu en objet indirect par le writer.

### Filtres et limites

`filters::decode_stream(dict, data, resolve)` applique la chaîne `/Filter`
(nom ou tableau) avec les `/DecodeParms` correspondants. Toute sortie est
plafonnée par `DecodeLimits::max_output` (256 Mio par défaut) : un flux qui
se décompresse au-delà donne `Error::LimitExceeded`, jamais une allocation
démesurée. `Document::open_with_limits` propage ce plafond aux flux xref,
aux object streams et à `Document::decoded`.

Le plafond par étage ne suffit pas quand les étages s'enchaînent : un flux
de quelques centaines d'octets, décompressé deux fois puis recopié cent
fois, ou décompressé en blocs deflate vides, occupait le lecteur de
longues secondes sans rien donner. Deux plafonds bornent donc la chaîne,
pour tous les appels : dix filtres au plus par flux (`MAX_FILTERS`), et ce
que les filtres se passent de l'un à l'autre ne dépasse pas, en somme,
64 Kio plus 16 fois les octets du flux dans le fichier. Seul le dernier
étage va jusqu'à `max_output`. Dans le corpus, un vrai flux enchaîne deux
filtres au plus, et le premier ne donne jamais plus de 8,6 fois les octets
du flux. Au-delà, `Error::LimitExceeded` : une réécriture s'arrête et le
dit. De `/DecodeParms`, seuls les paramètres des filtres présents sont lus.
Exception : quand la table est reconstruite par scan, un object stream
refusé est laissé de côté sans le dire, comme tout object stream illisible à
cet endroit (`recover.rs`).

Ces plafonds valent flux par flux, et un petit fichier peut en contenir des
dizaines, ou les faire se chevaucher. Les flux qui portent la structure du
fichier (flux xref, object streams) partagent donc un budget
(`filters::DecodeBudget`), fait de deux comptes, parce que l'un ne borne pas
l'autre : les octets que les filtres lisent, 64 Kio plus 4 fois le fichier
(un bloc deflate vide coûte des microsecondes par octet lu et ne rend rien),
et ceux qu'ils rendent, `max_output` plus 128 fois le fichier. Dans le
corpus, les flux de structure d'un vrai fichier font au plus 0,93 fois sa
taille avant décodage, et 8,5 fois après. Ce qui coûte plus cher qu'une
décompression compte davantage : 16 fois sa taille pour un prédicteur,
12 fois pour l'en-tête d'un object stream. Le budget
est vérifié avant même de parser le flux suivant, et seul le dernier flux
peut le dépasser. Chaque lecture de la structure a le sien, pour qu'un
fichier abîmé, lu trois fois, ne soit pas refusé à la troisième :

- la chaîne `/Prev`, `/XRefStm` compris : au-delà, le scan prend le relais ;
- le scan de reconstruction : au-delà, les object streams restants sont
  laissés de côté, comme un flux illisible ;
- le document ouvert : au-delà, un object stream pas encore lu donne
  `Error::LimitExceeded` ; ce qui a été lu reste lisible. Seul le premier
  décodage de chaque flux compte : rendre la mémoire (`release_decoded`) puis
  relire n'use rien, et un document peut rester ouvert des heures, tant que
  ses object streams tiennent ensemble dans le cache.

Les contenus de pages (`Document::decoded`) restent hors budget : l'appelant
les demande un à un.

Les décodeurs ne dimensionnent rien d'après une valeur lue dans le fichier
(`/N`, `/Size`, `/Index`, `/W`, `/Columns`) : les boucles s'arrêtent à la
fin des données réellement présentes, et les largeurs absurdes sont refusées
(`Error::BadXref`).

Ne rien dimensionner d'après un nombre déclaré ne suffit pas : une ligne de
flux xref peut coûter un millième d'octet de fichier et devient une entrée
de quelque 44 octets de mémoire. La table a donc un plafond, partagé par
toute la chaîne `/Prev` et ses `/XRefStm` : un million d'entrées
(1 048 576), plus une par tranche de 4 octets de fichier. Le fichier le plus
dense du corpus en a une pour 23 octets, le plus gros en a 65 564 ; une
entrée de table classique en occupe au moins 6 et un objet ordinaire au
moins 8, donc seules des données compressées atteignent le plafond. Les
lignes décodées, elles, sont bornées à huit fois ce nombre : une mise à jour
incrémentale peut relister les mêmes objets, pas sans fin. Au-delà,
`Error::BadXref` nomme la limite et le scan prend le relais, sous le même
plafond d'entrées. Une entrée libre compte comme les autres et masque
toujours l'objet d'une section plus ancienne.

### Object streams

Un objet de type 2 dans la xref (`XrefEntry::InStream { stream_num, index }`)
est lu dans son object stream (7.5.7). Le flux décodé est gardé en cache ;
seul le parsing de l'objet demandé est refait. Le cache est borné par
`DecodeLimits::max_retained` (512 Mio par défaut, index des flux compris,
soit quarante fois le plus gros besoin du corpus) : le flux le plus
anciennement utilisé en sort le premier, et un flux qui n'y tient pas seul
donne `Error::LimitExceeded`. Un chargement qui échoue est retenu lui aussi,
pour ne pas décoder le même flux à chaque objet demandé. Un document qui
fait tourner des flux trop gros pour tenir ensemble les décode de nouveau,
jusqu'à 16 fois `max_retained` rendus et 16 fois le fichier lus au total,
échecs compris, puis reçoit une erreur : sans cette
borne, le plafond changerait une saturation de mémoire en attente sans fin.
Un objet compressé s'étend sur 8 Mio au plus (2 Mo pour le plus gros du
corpus), et une fois lu ne pèse pas plus que la moitié de `max_retained`
(256 Mio) : `<<//>>` répété occupe 150 fois son texte, et une opération en
tient plusieurs copies de travail. Le writer, les opérations de pages et la
lecture des signets et des liens rendent ces erreurs de limite au lieu de
laisser l'objet de côté comme un objet cassé.

Le temps d'une opération est borné aussi (session lecture-des-pages,
v0.6.3). Un objet minuscule après 7 Mio de blancs coûte ces 7 Mio à chaque
lecture, et un fichier de 3 Ko peut le faire relire à chacune de ses pages.
Une opération lit donc à travers une `Reading` (`Document::reading`) : passé
32 Mio plus 16 fois la taille du fichier de texte parcouru
(`Document::text_read`, décrit sous « Présence d'une signature »), chaque
objet demandé est une `Error::LimitExceeded`. Les fonctions internes de `ops`
et de `navigation` reçoivent une `Reading`, pas un `Document` : en lire un
sans borne demande de l'écrire. La borne repart à chaque opération, pour
qu'un document gardé ouvert ne s'use pas ; `ops::split` en compte donc une
par partie. Une fusion en a une par document. `ops::pages_within` rattache la
lecture des pages à l'opération de l'appelant : la fenêtre s'en sert pour les
pages et leurs dimensions.

Une fois lus, les objets ont leur propre plafond : plusieurs numéros peuvent
désigner le même objet compressé, et les pages partagent ce dont elles
héritent. Ce qu'une opération garde ou écrit ne dépasse pas la moitié de
`max_retained` plus 128 fois la taille du fichier
(`Document::expansion_cap`) ; au-delà, `Error::LimitExceeded`. Chacun de ces
ensembles est compté à part : les pages lues (`ops::pages`), les copies des
opérations de pages (objets, numéros attribués, champs de formulaire,
destinations nommées), le fichier écrit, et ce que rend une lecture de
`navigation` (titres, adresses, arbre des noms). Le facteur est large pour ne
pas refuser un document sain fait surtout de petits dictionnaires compressés,
comme l'arbre de structure d'un PDF balisé.

Une fusion additionne la part proportionnelle de ses documents, mais ne compte
la part fixe qu'une fois. Elle copie les documents l'un après l'autre et
réduit le cache de ceux qui attendent, pour que tous tiennent ensemble dans un
`max_retained`, en plus du document en cours. `ops::split` borne aussi la
somme de ses parties, à 2 Gio de plus que `expansion_cap` : chaque partie d'un
document sain peut porter les mêmes polices et images. La CLI et la fenêtre
(`Session::split`), qui écrivent les parties une à une, n'en gardent que 1 Gio
entre la vérification et l'écriture, et reconstruisent les autres (`Parts`
dans la CLI). Elles refusent avant toute écriture un découpage dont les
parties dépasseraient ensemble 8 fois la source par partie, plus 2 Gio : cela
arrête un petit fichier qui se déploie dans des milliers de parties, pas un
fichier de quelques mégaoctets fait pour remplir le disque. Un appelant qui
garde plusieurs documents ouverts peut rendre leurs flux décodés par
`Document::release_decoded` : `fyp merge --pages` et la fusion de la fenêtre
le font après avoir compté les pages de chaque fichier.

Deux règles de la norme sont vérifiées et donnent
`Error::BadObjectStream` : un object stream ne contient pas de stream, et
n'est pas lui-même dans un object stream. Si `index` ne désigne pas le bon
numéro d'objet, la liste `numéro offset` de l'en-tête fait foi.

Fichiers hybrides (7.5.8.4) : les entrées de la table classique priment,
puis celles du flux `/XRefStm`, puis `/Prev`. Une entrée libre de la table
n'occulte pas le flux `/XRefStm` de la même section, car c'est ainsi que les
objets compressés sont cachés aux lecteurs antérieurs à PDF 1.5.

### Reconstruction de la xref par scan

`Document::open` lit d'abord la table déclarée par `startxref` (ou trouvée
à côté, voir `startxref-off.pdf` ci-dessus), puis la vérifie : chaque
entrée `n` doit avoir son en-tête `N G obj` à l'offset annoncé (trois
jetons, pas de parsing complet), chaque objet compressé doit désigner un
object stream stocké dans le fichier, et le `/Root` du trailer doit mener à
un dictionnaire lisible (ou être lui-même un dictionnaire). Si la lecture
ou la vérification échoue (`startxref` absent, offset faux, table
malformée, boucle `/Prev`, `/Root` pendant), `recover::reconstruct`
reconstruit l'index en scannant le fichier. C'est un recours, jamais le
chemin normal.

Règles du scan :

- Il cherche les mots-clés `obj` et `trailer` du début à la fin. Un `obj`
  est un en-tête s'il est précédé de `N G` et suivi d'une frontière de
  jeton ; les lignes de commentaire `%` sont ignorées.
- Un candidat n'est retenu que si l'objet se parse. Le parsing se fait sur
  une tranche coupée à son `endobj` (ou au prochain en-tête si `endobj`
  manque), puis une seconde fois jusqu'au vrai `endobj` si la première
  coupe échoue. Cette seconde passe gère `N G obj` dans une chaîne ou dans
  les données d'un stream : le scan reprend après l'objet accepté, donc ces
  faux en-têtes ne sont jamais examinés.
- Plusieurs définitions d'un même numéro : la dernière du fichier gagne.
- Les object streams trouvés sont ouverts et leur contenu indexé ; ils
  comptent à la position du stream qui les contient pour la règle
  précédente. Un object stream indécodable est ignoré.
- Le trailer est la fusion, dans l'ordre du fichier, des dictionnaires
  `trailer` et des dictionnaires de flux xref (`/Root`, `/Info`, `/ID`,
  `/Encrypt`), sans `/Prev` ni `/XRefStm`, `/Size` recalculé. Si `/Root` ne
  désigne aucun objet trouvé, le dernier objet `/Type /Catalog` (au premier
  niveau ou dans un object stream) le remplace.
- Le travail est linéaire : les positions des prochains mots-clés sont
  mises en cache, et un budget global d'octets parsés (huit fois la taille
  du fichier) arrête le scan sur les fichiers construits pour rendre chaque
  candidat coûteux. La recherche du mot-clé `stream` d'un candidat s'arrête
  à son `endobj` et son parcours est débité du même budget. Un object
  stream est relu sur la tranche où le scan l'a accepté, jamais sur le
  fichier entier, où un `/Length` visant un `endstream` lointain ferait
  relire le reste du fichier à chacun ; la recherche du catalogue y lit
  chaque objet une seule fois, sur les données coupées à l'objet suivant,
  et ne relit sur toutes les données que le premier objet du flux qui ne
  se parse pas sur sa coupe.
  Le décodage des object streams a son propre budget (« Filtres et
  limites ») ; ils sont décodés l'un après l'autre et aucun
  n'est gardé. Leurs en-têtes ne font pas dépasser à la table le plafond
  d'entrées d'une table déclarée : les objets en trop sont laissés de
  côté. Un fichier sans aucun objet valide donne
  `Error::Unrecoverable`, qui porte l'erreur de la table déclarée.

Un fichier réparé ne se fait jamais passer pour sain :
`Document::reconstructed()` renvoie la cause, `Xref::kind()` vaut
`SectionKind::Reconstructed`, et `fyp info` affiche « xref reconstruite par
scan ».

### Écriture

`writer::Writer::new(version).xref_style(style).write(&document)` sérialise
un document ouvert, sain ou réparé, en un fichier conforme à une seule
section : en-tête `%PDF-x.y` suivi du commentaire binaire (quatre octets
≥ 128), tous les objets indirects, la section xref, le trailer, `startxref`
et `%%EOF`. La lecture est tolérante, l'écriture est stricte :

- Chaque objet lisible est écrit au premier niveau sous son numéro et sa
  génération d'origine. Les objets compressés sortent de leur object stream
  (génération 0). Les object streams et les flux xref de la source ne sont
  pas recopiés : ils décrivent la disposition de l'ancien fichier, pas le
  document. Un objet illisible est omis ; une référence vers lui vaut
  `null`, comme dans la source.
- Chaînes littérales échappées (`\(`, `\)`, `\\`, `\n`, `\r`, `\t`), ou
  hexadécimales dès qu'un octet n'est pas de l'ASCII imprimable. Noms avec
  `#xx` pour tout octet hors `!`..`~`, les délimiteurs et `#`. Réels sans
  notation scientifique (`Display` de `f64` n'en produit jamais), avec
  `.0` pour garder réel un réel entier ; un réel infini ou NaN est
  `Error::Unwritable`. Dictionnaires triés par clé (`BTreeMap`), donc
  sortie déterministe.
- Streams recopiés tels quels, données encodées et `/Filter` conservés,
  `/Length` remplacé par la longueur exacte, directe.
- Trailer réduit aux clés qui décrivent le document (table 15) : `/Root`,
  `/Info` s'il mène à un objet écrit, `/ID`, plus `/Size`. Ni `/Prev` ni
  `/XRefStm`. `/ID` : la première chaîne est conservée si la source en a
  une, sinon dérivée du contenu ; la seconde est toujours recalculée
  d'après le contenu (14.4), donc réécrire un fichier déjà réécrit donne
  exactement les mêmes octets. La dérivation est le MD5 du corps du
  fichier : les mêmes octets sur toutes les plateformes, wasm32 compris,
  si bien qu'un module qui embarque le noyau écrit ce qu'écrirait l'hôte.
- `XrefStyle::Table` : une seule sous-section à partir de 0 (7.5.4), une
  entrée de 20 octets par numéro, liste des entrées libres chaînée
  (0 → premier trou → … → 0), générations des entrées libres de la source
  conservées. Les numéros trop épars (plus de `MAX_TABLE_PADDING`
  entrées de remplissage, 1 Mi) sont refusés : c'est la protection contre
  un numéro d'objet hostile qui ferait grossir la sortie sans limite.
- `XrefStyle::Stream` : flux xref Flate, `/W [1 n 2]`, `/Index` par plages
  de numéros contigus (pas de remplissage), qui se liste lui-même sous le
  numéro suivant le plus grand numéro écrit. La version d'en-tête est
  portée à 1.5 au minimum.
- Refus explicites : `/Root` qui ne mène à aucun objet écrit, offset
  au-delà des dix chiffres d'une entrée de table.
- Catalogue direct dans le trailer de la source : écrit comme objet
  indirect sous le numéro suivant le plus grand numéro écrit, et référencé
  par le trailer (7.5.5 exige une référence).
- Entrée chiffrée : la sortie est **en clair**. `Document` fournit les
  chaînes et les flux déchiffrés, le dictionnaire `/Encrypt` n'est pas
  recopié et le trailer n'a pas d'entrée `/Encrypt`. Le chiffrement à
  l'écriture est un jalon ultérieur ; d'ici là, tout appelant qui réécrit
  un fichier chiffré doit le dire (`fyp rewrite` l'affiche avant d'écrire).

`fyp rewrite entrée.pdf sortie.pdf [--xref-stream] [--password …]
[--force]` applique le writer avec la version de l'entrée, puis relit le
résultat avant de l'écrire : la commande refuse, sans rien écrire, un
résultat dont la relecture a besoin d'une reconstruction ou dont le
`startxref` manque sa table (`Document::relocated_startxref`).

**Écriture d'un fichier par la CLI** (`crates/fyp-cli/src/output.rs`,
depuis le palier v0.5.1). Chaque commande qui écrit (`rewrite`, `merge`,
`pages`, chaque partie de `split`, `run … -o`) refuse un fichier qui
existe déjà, sauf avec `--force` ; le refus nomme le fichier et l'option,
et arrive avant tout calcul. Les octets vont dans un fichier temporaire
du même dossier dont le nom commence par un point (caché sous Unix
seulement, `.<nom>.<processus>-<compteur>.fyp-tmp`), vidé sur
le disque (`sync_all`), qui prend ensuite le nom de la cible en une seule
étape : un renommage avec `--force`, un lien physique sans (il échoue si
le nom vient d'apparaître ; sur un système de fichiers sans liens, le nom
est revérifié puis renommé). Jusque-là, la cible garde ses octets ; un
échec supprime le fichier temporaire et le message dit que le fichier
existant n'a pas été modifié, ou qu'aucun fichier n'a été créé. Le fichier
remplacé passe ses droits au nouveau (sauf setuid, setgid et sticky), dès sa
création sous Unix ; sous Windows, un fichier en lecture seule remplacé
avec `--force` l'est aussi, et le nouveau reste en lecture seule (depuis la
clôture du palier v0.5.1) ; un lien symbolique donné comme cible est suivi (avec
`--force`, le fichier vers lequel il mène est remplacé et le lien reste), et
un lien sans cible est refusé. Deux plages de `fyp split` qui donneraient la
même partie sont refusées avant toute écriture.
`fyp split` vérifie toutes ses parties avant d'écrire la première ; si
l'écriture d'une partie échoue, les précédentes restent, complètes, et le
message dit combien. Rien de cela n'est dans `fyp-core`, qui ne touche pas
au disque.

Test central (`crates/fyp-core/tests/roundtrip.rs`) : chaque fixture est
ouverte, écrite dans les deux styles, rouverte. Le second document n'a pas
été reconstruit, a le même nombre de pages, les mêmes numéros d'objets
lisibles (object streams et flux xref exclus des deux côtés), et chaque
objet est égal au modèle près (`/Length` mis à part pour les streams) ;
une seconde écriture reproduit les mêmes octets. Le même parcours
s'applique à `tests/corpus-private/` quand ce dossier local existe.

### Chiffrement

`Document::open` lit le dictionnaire `/Encrypt` du trailer (handler de
sécurité standard, ISO 32000-2, 7.6) et essaie le mot de passe vide, en tant
que mot de passe utilisateur puis propriétaire : c'est le cas de la grande
majorité des fichiers chiffrés, qui restreignent l'usage sans interdire la
lecture. `Document::open_with_password` prend un autre mot de passe ;
`Document::open_with` combine limites et mot de passe. Ensuite tout est
transparent : les chaînes et les flux rendus par `get` sont en clair, y
compris les object streams (déchiffrés en bloc avant d'en extraire les
objets). `Document::encryption()` dit si le fichier était chiffré et
comment (`Encryption` : révision, longueur de clé, chiffre des flux et des
chaînes, `/EncryptMetadata`, mot de passe propriétaire ou non) ; `fyp info`
l'affiche.

Le module `encryption` de `fyp-core` traduit le dictionnaire en
`fyp_crypto::Params` (tables 20, 21 et 25) : `/V`, `/R`, `/Length`, `/O`,
`/U`, `/OE`, `/UE`, `/P`, `/EncryptMetadata`, et pour les révisions 4 et
plus les crypt filters de `/CF` choisis par `/StmF` et `/StrF`
(`/Identity` par défaut). `fyp-crypto` fait le reste : dérivation de la
clé (algorithmes 2 à 7 pour RC4 et AES-128, 2.A et 2.B pour AES-256),
validation du mot de passe, clé par objet (algorithme 1, numéro et
génération), RC4, AES-CBC avec vecteur d'initialisation en tête et
bourrage PKCS#5. Ses primitives viennent des crates RustCrypto auditées
(`aes`, `cbc`, `md-5`, `rc4`, `sha2`), acceptées par `cargo deny`.

Ce qui reste en clair, conformément à 7.6.3 : le dictionnaire `/Encrypt`
lui-même, l'`/ID` du trailer, les flux xref, et le flux de métadonnées
quand `/EncryptMetadata` vaut `false`. Un flux qui nomme son propre crypt
filter (`/Filter /Crypt`, `/DecodeParms /Name`, 7.4.10) est déchiffré avec
ce filtre à la lecture de l'objet, et le filtre est retiré du dictionnaire :
le modèle objet vu par l'appelant, et donc par le writer, est celui d'un
fichier non chiffré.

Tolérances : `/Length` d'un crypt filter inférieur à 40 lu en octets
(Acrobat écrit `/Length 16`), AES-128 imposant 128 bits quoi que dise
`/Length`, révision 2 toujours à 40 bits, `/P` non signé accepté, `/O`,
`/U`, `/OE` et `/UE` plus longs que prévu tronqués et plus courts complétés
par des zéros comme le fait qpdf (`short-O-U.pdf` du corpus : seuls les 16
premiers octets de `/U` comptent en révision 3 et 4), données AES sans vecteur
d'initialisation ou avec un bloc incomplet déchiffrées au mieux, bourrage
invalide conservé, crypt filter nommé mais absent de `/CF` traité comme le
chiffre des flux, `/Encrypt` qui ne mène à aucun objet ignoré.

Erreurs, jamais de panique : `Error::BadEncryption` pour un dictionnaire
inutilisable (révision inconnue, `/O`, `/U` ou `/P` absents ou vides, `/Length` qui
n'est pas une taille de clé, `/StmF` sans définition dans `/CF`, `/CFM`
inconnu), `Error::WrongPassword` quand ni le mot de passe utilisateur ni le
propriétaire ne correspond, `Error::Unsupported` pour un handler autre que
`/Standard` (clé publique, 7.6.5). Limites connues : SASLprep n'est pas
appliqué aux mots de passe des révisions 5 et 6 ; la reconstruction par
scan n'ouvre pas les object streams d'un fichier chiffré (leur contenu
n'est indexé qu'après, quand ils sont lus par `Document`).

### Opérations de pages (`ops`)

`ops::merge`, `merge_selected`, `extract_pages`, `delete_pages`, `rotate`
et `split` construisent toutes un document neuf à partir des pages
conservées, puis le confient au writer (`Writer::write_objects`, qui sérialise un ensemble
d'objets fourni par l'appelant avec son trailer). Indices de pages 0-based
dans l'API, 1-based dans la CLI (`1,3,5-8`, `8-5` pour l'ordre inverse),
avec une erreur nette hors limites.

- **Liste des pages** (`ops::pages`) : parcours de l'arbre 7.7.3 par pile
  explicite (un arbre profond ou dégénéré ne fait pas déborder la nôtre),
  ensemble des nœuds visités contre les boucles (qpdf `pages-loop.pdf`),
  nœud sans `/Type` pris pour une page sauf s'il a `/Kids`, page écrite
  directement dans `/Kids` acceptée. Les attributs héritables (table 30 :
  `/Resources`, `/MediaBox`, `/CropBox`, `/Rotate`) sont résolus dans
  chaque page, qui devient indépendante de son arbre. Une page listée deux
  fois dans l'arbre n'est prise qu'une fois.
- **Copie du graphe** : les pages conservées reçoivent leurs numéros
  d'abord (pour que les références entre pages conservées se résolvent
  quel que soit l'ordre), puis chaque objet atteignable est copié à la
  demande sous un nouveau numéro, par document source. Rien d'autre n'est
  embarqué : un balayage final ne garde que ce qui est atteignable depuis
  le trailer. Les nœuds de l'ancien arbre ne sont jamais copiés ; l'arbre
  de sortie est plat (un seul `/Pages`).
- **Références vers une page supprimée** : elles deviennent `null`, puis
  un nettoyage retire ce qui les portait, décidé sur un instantané pour
  ne pas dépendre de l'ordre de parcours : `/Dest` et actions `/GoTo` dont
  le tableau de destination commence par `null`, entrées des arbres de
  noms et du `/Dests` de PDF 1.1 vers ces pages, annotations de lien sans
  plus de destination ni d'action, entrées `null` de `/Annots`. Ce qui
  tenait aux seules pages supprimées (signets, champs, structure) est
  l'affaire de la copie partielle, plus bas.
- **Fusion** : catalogue, `/Info` et `/ID` du premier document ; version
  d'en-tête la plus haute des entrées ; signets enchaînés sous une racine
  unique (le dernier élément de niveau 1 de chaque document pointe sur le
  premier du suivant, `/Count` additionné) ; destinations nommées de tous
  les documents (`/Dests` 1.1 et arbre `/Names /Dests`) aplaties dans un
  seul nœud feuille trié, le premier document gagnant sur un nom en
  double ; champs de formulaire réunis dans un seul `/AcroForm` (celui du
  premier document qui en a un, `/Fields` concaténés).
- **Sélection à la fusion** (`ops::merge_selected`) : chaque document
  d'entrée porte une `Selection`, `All` (toutes ses pages, ce que fait
  `ops::merge`) ou `Pages`, une liste d'indices 0-based dont l'ordre est
  l'ordre de sortie. Une page peut y revenir plusieurs fois, la liste peut
  être vide, et il faut autant de sélections que de documents ; un indice
  hors limites donne `Error::NoSuchPage`, des sélections qui ne prennent
  aucune page en tout `Error::BadOperation`. Le reste ne change pas : le
  catalogue, l'`/Info` et l'`/ID` viennent toujours du premier document,
  même si la sélection n'en prend aucune page, et la version d'en-tête
  reste la plus haute des documents d'entrée, y compris celle d'un
  document dont aucune page n'est prise. **Une page laissée de côté est
  traitée exactement comme une page supprimée** : les références vers elle
  deviennent `null`, le nettoyage ci-dessus retire ce qui les portait, et
  le résultat est une copie partielle (plus bas), comme après une
  suppression.
  Fusionner un seul document avec une sélection donne d'ailleurs les mêmes
  octets qu'`extract_pages` sur les mêmes indices (un test le vérifie).
  Côté CLI, `fyp merge a.pdf b.pdf --pages all
  --pages 12-10 -o c.pdf` : un `--pages` par fichier, dans le même ordre,
  avec la syntaxe de plages des autres commandes (1-based, `1,3,5-8`,
  `8-5` à l'envers) plus le mot `all` ; sans aucun `--pages`, chaque
  fichier donne toutes ses pages.
- **Rotation** : `/Rotate` existant (hérité compris) plus l'angle, multiple
  de 90, ramené dans `0..360` ; `0` s'écrit par absence de clé.
- **Entrée chiffrée** : déchiffrée par `Document`, sortie en clair ; la CLI
  l'annonce avant d'écrire, comme `fyp rewrite`.
- **Refus qui citent une page** : `Error::NoSuchPage` et
  `Error::DuplicatePage` (une page donnée deux fois à une extraction, une
  suppression ou une rotation) portent l'indice 0-based en donnée ; leur
  texte cite la page à partir de 1, puis l'indice (« page 3 (index 2)
  selected more than once »), comme la plage vide d'`ops::split`. La CLI
  refuse un doublon avant l'appel, en français, avec les mots de la
  fenêtre (« la page 3 est demandée deux fois » ;
  `tests/fixtures/page-ranges-once.tsv`).

- **Copie partielle** (`ops/partial.rs`) : dès qu'une opération laisse au
  moins une page d'une de ses sources (extraction, suppression, partie
  d'un découpage, fusion d'une sélection), le fichier écrit ne garde rien
  de ce qui ne tenait qu'aux pages laissées, ni de ce qui décrit le
  document entier sans être sur une page.
  - À la copie : une référence au catalogue d'une source, ou à une
    annotation que seules des pages laissées listent, vaut `null`, comme
    une référence à une page laissée (une signature peut nommer le
    catalogue, une note répondre à une note d'une autre page) ; une page
    gardée perd ses perles d'articles (`/B`) et sa part du découpage
    d'impression (`/DPart`, ISO 32000-2, 14.12), qui la chaînent aux
    autres pages. Le catalogue est recopié
    entrée par entrée, d'après une liste fermée ; une entrée inconnue
    n'est pas reprise. Ne sont pas repris : les pièces jointes du document
    (`/Names /EmbeddedFiles`, `/Collection`, `/AF`), ses scripts
    (`/OpenAction` autre qu'un saut vers une page gardée, réécrit sans
    `/Next` ; `/AA` ; `/Names /JavaScript`), ses fils d'articles (une
    référence à l'un d'eux vaut `null`, pour l'action `/Thread` d'un lien
    gardé).
  - Sur les objets copiés : part un champ de formulaire sans case sur une
    page gardée, avec sa valeur (cherché depuis `/Fields` et depuis le
    `/Parent` des cases gardées, pour les formulaires qui ne listent pas
    tous leurs champs), et `/XFA` ; un élément de structure sans contenu
    sur une page gardée, avec son `/ActualText` et son `/Alt` ; un signet
    qui menait à une page laissée et n'a plus de signet vivant sous lui
    (un signet qui reste perd le script de son action, `/JS`, et l'action
    qui suivrait la sienne, `/Next`) ; une destination nommée vers une page laissée, nom
    compris, jusque dans les liens et les signets qui la nommaient. Un
    élément de structure vide qui ne dit pas sa page (une cellule vide)
    reste sous un élément qui reste, réduit à `/Type`, `/S`, `/P`, `/K`,
    `/ID` et `/Lang`. `/AcroForm` et `/StructTreeRoot` ne gardent que leurs entrées connues ;
    `/ParentTree`, `/IDTree` et `/Names /Dests` sont réécrits en une seule
    feuille, avec les seules entrées qui restent ; les signets gardés sont
    reliés et comptés de nouveau.
  - Ressources (`ops/partial/resources.rs`) : chaque page gardée ne garde
    de son `/Resources` que les noms que son contenu emploie. Le contenu est
    lu par `content`, jamais réécrit. Sont lus aussi les contenus qui
    dessinent dans une page : formulaires XObject, motifs pavés, glyphes de
    polices de type 3, groupe d'un masque, apparences, icônes et
    recouvrement des annotations gardées. Chacun reçoit de même sa propre
    liste réduite ; `/DR`, celui du formulaire comme ceux que de vieux
    logiciels écrivent dans les champs, garde ce que nomment les `/DA` et
    les apparences des champs gardés. Ce qu'aucune page gardée ne dessine
    (note qu'une réponse seule nomme, données privées d'un logiciel dans
    `/PieceInfo`) reste, mais perd sa liste, qui ramènerait la liste
    commune. Un nom absent de la liste d'un
    contenu est cherché dans toutes les listes au-dessus (le formulaire qui
    le dessine, la page), et reste partout où il est trouvé : les lecteurs
    ne s'accordent pas sur la bonne. Un homonyme qui appartient à une page
    laissée peut donc rester, sans avertissement. Une catégorie vidée reste,
    vide : l'ôter enverrait les lecteurs chercher au-dessus. Une liste partagée n'est jamais modifiée : chaque page en
    reçoit une nouvelle, et l'ancienne tombe si plus rien ne la nomme.
    `/ProcSet` et les espaces `/DefaultGray`, `/DefaultRGB` et
    `/DefaultCMYK`, employés sans être nommés, restent.
  - **Dans le doute, tout reste** : un contenu qui n'est pas lu jusqu'au
    bout avec certitude (filtre non décodé, flux coupé, chaîne jamais
    fermée, fin d'image en ligne ambiguë) laisse entières sa liste et
    celles de ce qui le dessine, et `Leftovers::unread` nomme la page. Si la lecture
    entière bute sur une limite, aucune liste n'est réduite et toutes les
    pages sont nommées ; l'opération, elle, réussit.
  - Bornes : la lecture des contenus n'est pas récursive, un formulaire
    n'est lu qu'une fois, ce qu'elle garde est débité du budget de
    l'opération et ce qu'elle parcourt d'un compte à part. Chaque arbre est lu avec une règle, un objet est l'enfant du
    premier nœud qui le nomme, et un tableau qui est un objet à part est lu
    par son premier lecteur. Un arbre en boucle, très profond, ou dont tous
    les nœuds nomment la même liste d'enfants coûte sa taille ; ce qui est
    lu à côté est débité du budget de l'opération. Une page gardée, ce
    avec quoi elle est dessinée (`/Contents`, `/Resources`, `/Group`,
    `/Thumb` et ce qu'ils atteignent), ses annotations, le catalogue et
    l'arbre des pages ne sont jamais pris pour un nœud : un fichier qui
    range une page ou une police parmi ses champs les garde. Ce qu'une
    page gardée nomme autrement (une action `/AA`, des données privées)
    n'est pas protégé : un champ d'une autre page qu'une action nomme
    part. Une entrée du catalogue illisible est lue comme absente. Ce que porte une annotation gardée (son action, son
    apparence) n'est pas protégé ainsi (`docs/backlog-technique.md`).
  - Restent, et c'est une limite connue : les métadonnées (`/Metadata`,
    dictionnaire d'information), qui décrivent le fichier ; un signet qui
    ne menait nulle part (un titre de chapitre sans cible ni signet
    dessous), avec son titre ; tout ce qui
    est sur une page gardée ; les ressources d'une page qui n'a pas pu être
    lue jusqu'au bout ; `/PageLabels` et `/OCProperties`,
    recopiés entiers (préfixes de numérotation et noms de calques des
    pages laissées). `docs/backlog-technique.md` les porte.
  - Compte rendu : `extract_pages_reporting`, `delete_pages_reporting` et
    `merge_selected_reporting` rendent, avec les octets, un `Leftovers` :
    ce qui n'a pas été repris, par famille ; `fyp` l'écrit sur sa sortie
    d'erreur, une ligne « non repris » par famille. Pour un découpage,
    `ops::left_by_parts` compte ce qu'aucune partie ne porte, au prix
    d'une construction de plus ; s'il bute sur une limite qu'aucune partie
    n'atteint, les parties sont écrites et `fyp` dit que le compte n'a pas
    pu être fait. Une copie qui garde toutes les pages de
    toutes ses sources reprend tout, comme avant.

Pertes connues, par construction de cette première version : à la fusion,
seuls le `/PageLabels`, le `/StructTreeRoot`, le `/Metadata`, les
`/OCProperties`, les pièces jointes du catalogue (`/Names
/EmbeddedFiles`) et les préférences d'affichage du premier document sont
conservés (pages, ressources, annotations, signets, destinations nommées et
champs des autres le sont). Dans une copie partielle, un élément de
structure à cheval dont le `/Pg` était une page laissée garde un `/Pg null` ; un fil d'articles
(`/Threads`, et le `/B` de ses pages) et le découpage d'impression
(`/DPartRoot`, et le `/DPart` de ses pages) ne sont pas repris, plutôt que
nettoyés nœud par nœud. Une page demandée
deux fois dans une extraction est refusée (`Error::DuplicatePage`) plutôt
que dupliquée ; une page qu'une sélection de fusion prend deux fois donne
bien deux pages, mais ce sont deux objets page qui partagent leur contenu,
leurs ressources et leurs annotations, et une référence venue d'ailleurs
(une destination, le `/P` d'une annotation) désigne la dernière des
copies.

Tests de la copie partielle : `crates/fyp-core/tests/partial.rs`, sur
`leftovers.pdf`, `leftovers-loose.pdf`, `shared-resources.pdf` et des
fichiers fabriqués en mémoire, et `partial_resources.rs` pour les
ressources, une forme par test. Tests des opérations (`crates/fyp-core/tests/ops.rs`) : sur les
autres fixtures à arbre de pages et sur une dizaine de fichiers du corpus (signets avec actions,
destinations `/Dests` 1.1, formulaires, arbre profond, arbre bouclé, page
dupliquée, object streams), chaque résultat s'ouvre sans reconstruction,
n'est pas chiffré, a le bon nombre de pages, chaque page conservée est
égale à son modèle source références suivies, aucune référence ne mène à
un objet absent et aucune destination à une page absente. Extraire toutes
les pages dans l'ordre donne un document équivalent et l'opération est
stable (la refaire sur le résultat rend les mêmes octets). Fusion de trois
fixtures de structures différentes (table classique, flux xref, object
streams) et des fichiers du corpus, avec vérification de la chaîne des
signets et du tri des destinations. Les sélections sont éprouvées sur
`mixed12.pdf`, dont les douze pages se distinguent à leur taille et à leur
rotation : sélection simple, ordre inverse, page répétée, sélection vide,
indice hors limites, sélection sur un seul document parmi deux, document
chiffré en entrée, et un résultat réécrit dans les deux styles de xref.
`crates/fyp-cli/tests/merge.rs` passe par le binaire : sans `--pages`, les
octets écrits sont ceux de `ops::merge` ; chaque refus donne un message
lisible sans créer de fichier.

### Navigation (`navigation`)

Lecture seule : le module ne modifie ni les opérations de pages, ni
l'écriture. Deux fonctions, un lecteur pour plusieurs pages (`LinkReader`) et
les types qu'ils rendent :

- `outline(doc)` : les signets (12.3.3) dans l'ordre de lecture, en
  profondeur d'abord, **à plat** : chaque `OutlineItem` porte son titre,
  son niveau (0 pour le premier niveau) et sa cible. Une liste plate est ce
  que l'interface affiche le plus simplement (une ligne par signet, un
  retrait par niveau) et ce que la CLI imprime ; l'arbre se retrouve par les
  niveaux. Aucun signet : liste vide.
- `links(doc, page)` : les liens d'une page (annotations `/Link`,
  12.5.6.5), dans l'ordre de `/Annots`, chacun avec sa zone `/Rect`
  normalisée (gauche ≤ droite, bas ≤ haut, 7.9.5) et sa cible. Un lien sans
  `/Rect` utilisable (quatre nombres finis) ne peut pas être cliqué : il est
  laissé de côté. Page inexistante : `Error::NoSuchPage`. Pour plusieurs
  pages, `LinkReader` lit l'arbre des pages et les destinations nommées une
  seule fois, sous une même borne : c'est ce que fait `fyp links`. La
  fenêtre, qui rouvre le document à chaque page affichée, en crée un par
  page.

La cible commune, `Target`, vaut `Page { index, view }` (page 0-based, vue
`/XYZ`, `/Fit`, `/FitH`… de 12.3.2.2, un zoom 0 valant `null`), `Uri` ou
`Unsupported(raison)`. Seuls `/GoTo` (12.6.4.2) et `/URI` (12.6.4.8) sont
suivis ; `/A` l'emporte sur `/Dest` quand les deux sont là, ce que la norme
interdit (choix de la session v0.6.0-A). Une adresse n'est rendue en `Uri`
que pour `http`, `https` et `mailto`, et sans caractère de contrôle ; elle
est toujours écrite en ASCII visible, tout autre octet (espace, lettre
accentuée ou cyrillique, caractère invisible ou d'inversion de sens) étant
encodé `%XX` (RFC 3986, 2.1), pour que l'adresse montrée soit celle qu'on
suivrait (session v0.6.0-A2). Le noyau et la CLI ne l'ouvrent jamais
(ADR 0006) ; la fenêtre ne l'ouvre que sur le bouton de son bandeau
(« Application desktop »). La raison d'une cible non suivie est toujours de l'ASCII
imprimable : le nom de l'action (`/Launch`), le schéma de l'adresse
(`javascript:`), ou une des constantes `NO_TARGET`, `MISSING_PAGE`,
`UNKNOWN_NAME`, `RELATIVE_URI`, `MALFORMED`, que la CLI traduit.

Destinations nommées (12.3.2.3) : un nom ou une chaîne, cherché dans le
`/Dests` du catalogue (PDF 1.1) puis dans l'arbre `/Names /Dests` (7.9.6).
L'arbre est lu une fois par `LinkReader`, chaque nœud visité une fois, `/Limits`
ignoré : un arbre aux limites fausses ou cyclique donne encore ce qu'il
contient. La cible de
chaque nom est retenue : des milliers de liens peuvent partager une
destination de plusieurs mégaoctets, qu'il ne faut pas recopier pour chacun.
Une destination nommée ne renvoie jamais à un autre nom. Tolérance
des lecteurs majeurs : un numéro de page entier dans une destination locale
(que la norme réserve aux destinations distantes) est lu comme un index
0-based s'il tombe dans le document.

Bornes, chacune une constante documentée : `MAX_OUTLINE_DEPTH` (64
niveaux), `MAX_OUTLINE_ITEMS` (100 000 signets), `MAX_NAME_TREE_DEPTH` (64)
et `MAX_NAME_TREE_ENTRIES` (1 000 000 noms). Au-delà, la lecture s'arrête
là, sans erreur. Un signet atteint deux fois (boucle de `/Next`, `/First`
qui revient sur un parent ou sur la racine) est pris une fois. Les bornes
viennent des ordres de grandeur connus (quelques niveaux, quelques milliers
de signets attendus dans les plus gros manuels). Mesurées le 15 décembre
2026 sur le corpus (4 529 fichiers) : au plus 58 signets dans un fichier,
4 niveaux, 32 768 liens sur une page, loin des bornes
(`docs/backlog-technique.md`, « Les bornes de navigation restent à mesurer
sur le corpus »).

`text_string(bytes)`, publique, décode une chaîne de texte (7.9.2.2) :
UTF-16BE après `FE FF`, UTF-8 après `EF BB BF` (PDF 2.0), sinon
PDFDocEncoding (annexe D.3, table complète, code indéfini → U+FFFD). Les
séquences de langue `ESC … ESC` des chaînes Unicode sont retirées. Elle ne
peut pas échouer. Dans `outline`, un `/Title` absent ou qui n'est pas une
chaîne donne une chaîne vide.

### Présence d'une signature (`signature`)

`Document::is_signed()` dit si un document porte une signature électronique
(ISO 32000-2, 12.7.5.5 et 12.8), en lecture seule, à côté de `encryption()`.
Elle ne dit pas si la signature est bonne : rien ne la vérifie. Trois
endroits, dans l'ordre :

- `/Perms` du catalogue (12.8.6), qui cite une signature de certification ou
  de droits d'usage ;
- l'arbre `/AcroForm /Fields` : un champ `/FT /Sig` dont la valeur `/V` est
  un dictionnaire, l'un et l'autre hérités d'un parent s'il le faut
  (12.7.4.1) ;
- les annotations de chaque page, en remontant `/Parent` : un champ que
  `/Fields` ne cite pas. L'arbre des pages est parcouru ici, sans
  `ops::pages`, pour que ce qu'il coûte soit compté.

Un champ de signature vide n'est pas une signature. Un `/V` présent mais
illisible compte pour une : mieux vaut un avertissement de trop. Une entrée
`null` vaut une entrée absente (7.3.9). La recherche ne laisse pas plus
d'object streams décodés qu'elle n'en a trouvé, pour ne pas alourdir une
fusion. Aucune structure illisible ne fait échouer l'ouverture.

Trois bornes, puisque chaque ouverture lance cette recherche :

- les nœuds déjà vus arrêtent les boucles, et un parent commun à beaucoup
  d'annotations n'est lu qu'une fois ;
- un `Budget` borne la mémoire de ce qui est lu ;
- un compteur du texte parcouru, `Document::text_read`, borne le temps.

Le compteur existe parce que le `Budget` ne voit que les objets obtenus. Un
objet illisible, ou minuscule après 8 Mo de blancs, coûte cher sans rien
peser, et un fichier de 10 Ko peut le faire relire des milliers de fois. Seul
`Document` voit passer ce texte : d'où quelques lignes dans `document.rs`,
`parser.rs` et `filters.rs`, qui comptent sans rien changer à ce qui est lu.
Sont comptés les octets analysés, ceux regardés pour savoir où finit un
objet, le message d'une erreur gardée en cache et rendue de nouveau, et un
huitième des octets décodés, le décodage étant plus rapide que l'analyse.

La limite (`Document::text_cap`, commune à toutes les opérations) est de
32 Mio (une seconde environ) plus 16 fois la taille du
fichier : un gros fichier piégé peut donc durer plus longtemps qu'un petit.
Elle est contrôlée après chaque lecture : un seul décodage très long la
dépasse, défaut ancien de toutes les lectures (`docs/backlog-technique.md`,
« La chaîne de filtres d'un flux n'a pas de longueur maximale »). La
recherche interrompue s'en remet à `/SigFlags`.

Limite connue : un fichier déjà réécrit par 4YouPDF garde l'ancienne
signature et reste annoncé signé (`/ByteRange` n'est pas contrôlé).

`fyp info` affiche « signé », et chaque commande qui réécrit un PDF signé
l'écrit sur la sortie d'erreur, sans changer son code de sortie. La fenêtre
l'annonce (`app/README.md`). Sur le corpus, le 27 décembre 2026 : 17
fichiers annoncés signés sur les 4 485 qui s'ouvrent (44 ne s'ouvrent pas).
MuPDF (PyMuPDF, `Widget.is_signed` sur chaque page) n'en trouve aucun autre.
Trois des 17 n'ont que `/Perms /UR3`, les droits d'usage qu'Adobe posait sur
des formulaires que personne n'a signés.

### Corpus public et rapport

`tools/fetch_corpus.py` télécharge les suites de test publiques (pdf.js,
qpdf, veraPDF) dans `tests/corpus/<lot>/`, dossiers ignorés par Git, et
consigne leur provenance dans `tests/corpus/SOURCES.md`. Le test
`crates/fyp-core/tests/corpus.rs` parcourt tout ce qui s'y trouve : chaque
fichier passe par ouverture, lecture des signets et des liens de chaque
page (`navigation`), écriture dans les deux styles, relecture et
comparaison, sur un thread à part avec délai, si bien qu'une panique ou un
blocage du noyau devient une ligne du rapport au lieu d'arrêter le parcours.
Le rapport `target/corpus-report.md` groupe les problèmes par cause
normalisée (chiffres et chaînes citées effacés) et les classe : paniques et
délais, refus à l'ouverture, échecs de round-trip par étape, tables
reconstruites. Sa section « Navigation » donne le plus grand nombre de
signets, le niveau le plus profond et le plus de liens rencontrés, face aux
bornes du module, et les cibles non suivies par raison. C'est la liste de
travail du jalon « round-trip sur 100 % du corpus » ; le test ne devient
bloquant qu'avec `FYP_CORPUS_STRICT=1`.

### État du corpus et limites assumées

Relevé du 12 septembre 2026, corpus public de 4529 fichiers (pdf.js 982,
qpdf 639, veraPDF 2908), build release : 4472 round-trips complets (4394
sans reconstruction, 78 après reconstruction), 44 refus à l'ouverture,
13 round-trips en échec, aucune panique ni délai. Chaque fichier restant a
été classé, Poppler (`pdftotext`) servant d'arbitre : il n'extrait rien
d'aucun d'eux sans mot de passe. Relevé du 15 décembre 2026 (clôture du
palier v0.5.1), avec la lecture des signets et des liens : 4471
round-trips complets, 44 refus, 13 échecs, aucune panique, et un délai
dépassé, `isartor-6-1-12-t01-fail-a.pdf` (10 000 pages), dont les liens
lus page par page coûtaient le carré du nombre de pages ; `LinkReader` les
lit en moins d'une seconde depuis la session lecture-des-pages (v0.6.3).
Relevé du 1er janvier 2027 (clôture du palier v0.6.3) : 4472 round-trips
complets (4394 sans reconstruction, 78 après), 44 refus, 13 échecs, aucune
panique ni délai.

| Limite | Fichiers | Nature |
|---|---:|---|
| Chiffrés avec un mot de passe utilisateur non vide : `Error::WrongPassword` tant que l'appelant ne le fournit pas | 34 | Comportement voulu ; Poppler exige aussi le mot de passe. Avec le bon mot de passe (`fyp info --password`), les fichiers qpdf `enc-R2`, `enc-R3`, `enc-XI-R6` s'ouvrent. |
| Aucun objet lisible nulle part : `Error::BadHeader` (4 fichiers sans un seul `N G obj`), `Error::Unrecoverable` (5 fichiers : flux xref à `/W [0 0 0]`, fichiers fuzzés tronqués) ou `Error::BadEncryption` (1 fichier : `/Encrypt` à `/Length 160`, sans autre objet) | 10 | Fichiers réellement invalides (qpdf `bad1.pdf`, `issue-141b`, `issue-143`, `issue-147`, `issue-150`, `issue-263`, `issue-335a/b`, `bad-direct-root` ; pdf.js `bug1020226`). |
| Ouverts par scan mais sans aucun catalogue lisible (`/Root` absent ou pendant, aucun objet `/Type /Catalog` qui se parse) : `Error::Unwritable` à l'écriture | 12 | Fichiers fuzzés (qpdf `issue-99b`, `issue-100`, `issue-101`, `issue-146`, `issue-148`, `issue-141a`, `issue-1503`, `inspect`, `bad-content`, `fuzz-16214` ; pdf.js `REDHAT-1531897-0`, `poppler-742-0-fuzzed`). Le catalogue de `issue-99b` est l'objet 0, numéro que 7.5.4 réserve ; renuméroter un objet serait inventer un document. |
| Numérotation trop éparse pour une table classique (objet 2147483647) : `Error::Unwritable` en style table, écrit en style flux xref | 1 | pdf.js `bug1980958.pdf`. Limite de `MAX_TABLE_PADDING`, protection contre une sortie démesurée ; `fyp rewrite --xref-stream` fonctionne. |

Fichier le plus lent, `pdfjs/bug1978317.pdf` (1,5 Mio, 65 563 objets dans
deux object streams) : 2,0 s en release pour les huit passes du test
(ouverture, deux écritures de 13 Mio chacune, relectures, comparaisons,
secondes écritures), soit 2 à 5 µs par objet et par passe. Le temps est
linéaire ; les 11,5 s observées venaient d'un build debug (même rapport,
×6, sur le deuxième fichier le plus lent). La seule quadratique possible,
la recherche d'un objet par numéro dans un object stream dont l'index de la
table est faux, est désormais un `BTreeMap` construit au décodage
(`ObjectStream::by_number`).

## Application desktop (`app/`)

Tauri 2 côté Rust, interface en TypeScript et CSS sans framework, compilée
et testée par trois binaires autonomes (esbuild, tsgo, QuickJS-ng)
récupérés par `tools/fetch_ui_tools.py` : aucun Node.js requis. Voir
`app/README.md` pour construire et lancer.

État à la version 0.6.3 : une fenêtre qui ouvre un PDF, montre ses pages en
vignettes ou une par une en grand, permet de les réordonner, de les faire
pivoter, de les supprimer et d'y ajouter les pages choisies d'autres
fichiers, avec annuler et refaire, et enregistre le résultat ; elle extrait
aussi la sélection vers un nouveau fichier et découpe le document en
plusieurs fichiers, sans toucher au document affiché, chaque fichier écrit
en entier ou pas du tout ; PDFium dessine les pages dans un processus à
part (ADR 0008) ; elle montre les signets dans un panneau et suit les
liens de la page affichée, un lien web ne s'ouvrant que par le bouton de
son bandeau (session v0.6.0-B) ; elle prévient qu'un PDF est signé, sans
vérifier sa signature (session v0.6.1-G) ; pour Windows, un installeur et une
archive portable. Répartition :

- **Côté Rust (`app/src/`)**, la seule partie qui touche au disque et au
  noyau. `session.rs` ouvre le fichier par `Document::open_with_password`,
  liste les pages par `ops::pages` (taille et rotation pour une vignette
  vide au bon format, avant l'image) et enregistre par
  `ops::extract_pages`, après relecture du résultat, qui ne doit ni
  reconstruire la table ni la chercher ailleurs qu'à l'adresse de
  `startxref` (`unsound`). Chaque fichier choisi par l'utilisateur est
  écrit par `output.rs`, copie de celui de la CLI : un temporaire du
  même dossier, vidé sur le disque, qui prend le nom de la cible en une
  étape ; un échec laisse l'ancien fichier octet pour octet et le message
  le dit. Un fichier en lecture seule dont Windows a confirmé le
  remplacement est remplacé et reste en lecture seule. Le chemin du
  document est gardé absolu dès l'ouverture, et le dernier fichier écrit
  par `Enregistrer sous…` est retenu. Une extraction passe par le même
  appel et la même relecture, mais refuse, avant de rien construire,
  d'écrire sur le fichier du document ouvert ou sur le dernier fichier
  enregistré : quand le fichier choisi existe, les deux chemins sont
  comparés une fois rendus canoniques par le système (`fs::canonicalize`),
  sinon par leurs formes absolues, sans tenir compte de la casse sous
  Windows ; si l'on ne peut pas conclure, l'écriture est refusée. Un
  découpage reçoit une liste d'indices de pages par partie, des tranches
  de l'ordre affiché, et les écrit chacune par `ops::extract_pages` dans le
  dossier choisi ; il ne remplace jamais un fichier : les noms sont
  confrontés au dossier et aux deux fichiers protégés, toutes les parties
  construites et relues avant la première écriture, et chaque fichier
  écrit par `output.rs` sous un nom encore libre (un lien physique, qui
  refuse un fichier apparu entre-temps). Seuls le disque ou un tel
  fichier peuvent alors l'arrêter au milieu : les parties déjà écrites
  restent, complètes, et le message les compte. Une rotation passe
  par `ops::rotate` : le document gardé en mémoire est réécrit, relu sans
  réparation (et en clair s'il était chiffré), puis rendu et enregistré
  tel quel. Elle nomme l'ouverture qu'elle vise et n'est jamais appliquée
  à un autre fichier ouvert entre-temps. Une fusion passe de même par
  `ops::merge_selected`, avec le document en mémoire, pris en entier, et
  les pages choisies de chaque fichier lu depuis le disque, toutes quand
  aucune n'est choisie ; chaque fichier est ouvert sans mot de passe et
  vérifié avant, ignoré et signalé s'il ne s'ouvre pas, et une liste de
  pages qui ne tient pas dans son fichier, ou qui y prend une page deux
  fois, refuse la fusion entière : même réécriture, même relecture, même
  règle sur l'ouverture visée. `links.rs` traduit pour la page la
  navigation du noyau : titres des signets sans caractère de contrôle ni
  de direction, zones des liens en fractions de la page telle qu'elle est
  montrée (CropBox dans MediaBox, `/Rotate` lu comme PDFium le lit), et
  le contrôle d'une adresse web (`http` et `https` avec un site, `mailto`
  sans pièce jointe ni autre paramètre dans sa requête que ceux d'un
  message, ASCII visible sans espace)
  refait avant de la confier au système en un seul appel
  (`ShellExecuteExW` par `tauri-plugin-opener`, appelé depuis Rust
  seulement, Windows seulement). `main.rs` expose dix-huit commandes : ouvrir,
  fermer, déclarer les modifications non enregistrées, fermer la fenêtre,
  état du rendu, fichier passé en ligne de commande, rendre une page, faire
  pivoter des pages, fusionner les pages choisies d'autres fichiers,
  enregistrer ou extraire (`save_document`, dont un argument fait refuser
  le fichier ouvert), découper, lire les signets du document
  (`outline`) et les liens d'une page (`page_links`), ouvrir une adresse
  web (`open_link`), et les quatre sélecteurs du système : fichier à
  ouvrir, fichiers à fusionner, chacun compté ou dit ignoré, fichier à
  écrire et dossier (appelés depuis Rust par le plugin `dialog`, pas
  depuis l'interface). Une ouverture qui échoue ne remplace pas le
  document en cours. `main.rs` ouvre aussi la fenêtre, avec le profil de
  WebView2 dans le dossier `data` d'une copie portable, et s'arrête sur un
  message quand WebView2 manque ; la fenêtre n'admet aucune navigation
  hors de l'origine de l'interface (`on_navigation`), n'ouvre aucune
  autre fenêtre (`on_new_window`) et ne télécharge rien (`on_download`) ;
  la page n'a ni les sélecteurs de fichiers du navigateur ni
  de chemin vers le réseau, et un plantage de WebView2 n'envoie pas de
  rapport (`BROWSER_ARGUMENTS`, Windows).
- **Rendu (`app/src/render.rs` et `app/src/render/`)** : PDFium par
  `pdfium-render`, chargé à l'exécution, dans un processus à part
  (ADR 0008) : `fyp-app` relancé avec `--fyp-render-worker`, argument que
  `main()` teste avant tout code de Tauri. `render.rs` est le service du
  processus de la fenêtre : il lance ce travailleur, lui parle par son
  entrée et sa sortie standard en trames binaires à longueur préfixée
  (`render/protocol.rs`), sert les demandes une par une, et le relance
  quand il meurt, se tait plus de 30 s ou répond autre chose que ce qui
  était demandé ; la demande en cours échoue alors, en mots, sans que la
  fenêtre tombe. Une page qui fait tomber le travailleur deux fois n'est
  plus dessinée ; plus de huit relances en une minute, et le rendu est
  indisponible jusqu'au redémarrage, ce que dit l'état du rendu. Le
  travailleur (`render/worker.rs`) ne charge que PDFium et s'arrête quand
  il lit la fin de son entrée, entre deux demandes : fermer la fenêtre
  l'arrête et l'attend ; si la fenêtre meurt, Windows l'arrête avec elle,
  même au milieu d'un dessin (un Job Object « tuer à la fermeture », dans
  lequel il entre avant de recevoir quoi que ce soit) ; sous Linux, il
  s'arrête à la fin du dessin en cours. Un thread de la fenêtre, le
  gardien, lit toutes les 50 ms la mémoire qu'il occupe (`render/memory.rs`)
  et l'arrête au-delà de 1 Gio plus trois fois la taille du document
  envoyé, sous Windows et sous Linux. Il répond par des pixels
  bruts ; la fenêtre vérifie chaque longueur contre un plafond avant
  d'allouer, puis les dimensions de l'image, et encode elle-même le PNG
  (`render/png.rs`). Le document et son mot de passe voyagent dans une
  trame, une fois par document et de nouveau après une relance, jamais par
  la ligne de commande ni l'environnement. Le travailleur garde les droits
  de l'utilisateur : ce n'est pas encore un bac à sable. Un paquet ne
  cherche PDFium qu'à côté de son exécutable ; un build compilé depuis le
  dépôt, dans `FYP_PDFIUM_DIR`, puis `app/pdfium/`, puis à côté de son
  exécutable. Dépendance temporaire et confinée à `render/pdfium.rs`
  (ADR 0005) : l'interface ne voit qu'un service « page N, largeur W →
  PNG » et son état ; sans la bibliothèque, tout fonctionne avec des
  vignettes vides, et aucun travailleur ne reste. Dans un build debug,
  où `image` et `png` ne sont pas optimisés, l'encodage PNG d'une page à
  la taille de la fenêtre coûte plus que son dessin par PDFium (190 ms pour
  1400 pixels de large) ; dans un build release, celui de l'application
  livrée, il n'en prend que 5,3 %, 1,1 ms par page en médiane
  (`docs/banc-rendu.md`, « Temps de référence »). Dans les deux, le filtre
  `Up` est plus de quatre fois plus rapide que le filtre adaptatif par
  défaut, pour des fichiers 12 à 14 % plus gros. Une demande passe par
  trois étapes : ouvrir le document, dessiner la page, l'encoder. Le banc
  de fidélité du rendu (`tools/render_bench`, `docs/banc-rendu.md`) compile
  `render/pdfium.rs` et `render/png.rs` tels quels et appelle ces étapes
  une à une, pour chronométrer séparément le dessin et l'encodage. Pour ses
  tests, `fyp-app` a une cible bibliothèque
  (`app/src/lib.rs`), réduite au rendu : ceux de `app/tests/` y prennent le
  service et le lancent contre le vrai exécutable en mode travailleur.
- **Interface (`app/ui/`)** : l'ordre des pages et l'historique
  annuler/refaire vivent dans l'interface (`history.ts`) ; le côté Rust ne
  connaît que le document ouvert, tourné au fil des rotations. L'interface
  ne calcule aucune rotation : elle garde la taille et la rotation des
  pages que le côté Rust lui renvoie, annule une rotation en demandant la
  rotation inverse et une fusion en retirant de l'ordre les pages ajoutées,
  que le document garde pour le rétablissement, et fait passer rotations et
  fusions une par une, les autres modifications étant refusées jusqu'à la
  fin. Les pages à prendre de chaque fichier fusionné se tapent dans un
  bandeau, lues comme la ligne de commande les lit (`pagerange.ts`, d'après
  la table `tests/fixtures/page-ranges.tsv` que `fyp-cli` parcourt aussi),
  et la fusion les ajoute à la grille, comme une modification que Ctrl+Z
  annule ; l'extraction et le découpage écrivent des copies de l'ordre
  affiché, rotations comprises, sans entrer dans l'historique ni devenir le
  point d'enregistrement (`merge.ts`, `extract.ts`, `split.ts`). Les
  vignettes se chargent
  au fil du défilement (`thumbnails.ts`, `IntersectionObserver`, trois demandes à la
  fois, pages visibles d'abord) et sont mises en cache par page source, si
  bien que réordonner ne redessine rien. Le glisser-déposer des vignettes
  passe par les événements de pointeur, pas par le glisser-déposer HTML5 :
  Tauri l'intercepte pour le dépôt de fichiers natif, qui reste actif. La
  vue d'une page (`viewer.ts`) s'ouvre à côté de la grille, réduite à un
  panneau de vignettes d'une colonne, ou par-dessus quand le panneau est
  masqué : la page courante est rendue à la largeur qu'elle occupe à
  l'écran, puis ses deux voisines. Elle n'envoie qu'une demande à la fois,
  et les vignettes attendent qu'elle n'ait plus rien à dessiner pour passer,
  une à la fois et panneau affiché seulement (`thumbnailSlots`) : passées
  les vignettes que la grille avait déjà demandées à l'ouverture de la vue,
  une page demandée en naviguant ne passe jamais derrière une file
  d'attente du service de rendu, au plus derrière une demande, une voisine en
  cours ou une vignette. Un clic à côté de la page, sur un fond qui fait
  partie de la vue, ne la referme pas : Échap et son bouton `Grille`
  ramènent à la grille, et ouvrir un autre document la ferme. Le numéro
  tapé pour aller à une page est une position dans l'ordre actuel, celle
  que donnent la légende et les
  vignettes, pas un numéro du fichier d'origine (`pagenumber.ts`). Les
  bandeaux sont des données (`notices.ts`) : ceux d'un document ne sont
  remplacés qu'à l'ouverture réussie d'un autre fichier ; une tentative
  ratée, ou un fichier qui attend son mot de passe, laisse le document
  affiché et ses bandeaux en place. Le document est modifié quand ce que
  l'enregistrement écrirait, ordre et rotations, diffère du fichier ouvert
  ou enregistré en dernier (`history.ts`), et rien ne perd ces
  modifications sans demander : l'interface déclare cet état au côté Rust,
  qui refuse la fermeture de la fenêtre (`CloseRequested`, `prevent_close`)
  tant qu'il tient et la lui renvoie ; la question, trois issues dans un
  bandeau, précède aussi l'ouverture d'un autre fichier
  (`app/README.md`, « Modifications non enregistrées »). Les raccourcis de navigateur que wry
  laisse actifs dans WebView2 sont neutralisés par l'interface
  (`shortcuts.ts`), qui empêche leur action par défaut : F5 y rechargeait la
  page, et le travail non enregistré partait avec son historique. WebView2
  n'y donne plus suite, mesuré pour F5, F12 et F3 envoyés comme messages de
  fenêtre ; les combinaisons avec Ctrl ou Alt restent à essayer au clavier
  (`app/README.md`, « Raccourcis du navigateur neutralisés »). L'événement
  n'est pas arrêté et reste aux écouteurs de l'application, sauf pour les
  raccourcis des outils de développement, dont Ctrl+Maj+I et les touches
  qu'un écouteur ajouté par Tauri prend pour lui, et qui ouvriraient sinon
  les outils dans un build de développement ; le zoom de WebView2 reste
  coupé par la configuration de Tauri, et le menu contextuel natif de
  WebView2 est, depuis le 19 septembre 2026, fermé en release par un script
  d'initialisation de `main.rs` et gardé dans un build de développement
  pour son « Inspecter » (ADR 0007). Cette logique, sans DOM, est testée dans
  `app/ui/tests/` par QuickJS-ng, que lance `tools/build_ui.py`.
- **ADR 0004 appliqué** : une seule fenêtre, aucune boîte modale hors des
  sélecteurs de fichiers et de dossier du système et du message qui dit
  quoi installer quand WebView2 manque (le mot de passe d'un fichier
  chiffré est demandé dans un bandeau, les pages d'une fusion et le partage
  d'un découpage se règlent dans un bandeau qui montre leur effet avant de
  l'appliquer, les erreurs et les avertissements s'affichent aussi en
  bandeau ; la vue d'une page et son panneau de vignettes sont des états de
  la fenêtre, sous
  lesquels ces bandeaux restent visibles, et un numéro de page refusé le dit
  dans la barre de la vue), actions contextuelles sur les vignettes (bouton
  de suppression, menu du clic droit, clavier). Un document réparé ou
  chiffré est annoncé avec la cause et la description du chiffrement que
  donne aussi `fyp info`, et l'enregistrement d'un fichier chiffré est
  annoncé comme produisant un fichier en clair ; un document signé, comme
  perdant la validité de sa signature une fois enregistré.
- **Distribution (Windows)** : un installeur NSIS, pour l'utilisateur
  courant et sans droits d'administrateur, et une archive portable, tous
  deux avec PDFium et les licences, non signés, construits par
  `tools/package_app.py`. Le workflow de release les construit sur un tag
  `v*` et les attache à la Release GitHub, ce qu'il fait depuis v0.3.4, le
  17 septembre 2026 ; les essais sur une machine sont à refaire depuis le
  changement d'identifiant. Voir `app/README.md`, « Empaqueter
  pour Windows ».

Ce qui manque encore : la palette de commandes, le panneau de conformité,
les modules, les paquets pour macOS et Linux, la lecture par blocs et le
budget mémoire de l'ADR 0004 (un document ouvert est aujourd'hui entier en
mémoire, deux fois avec PDFium).

## Modules

Un module = un dossier avec `manifest.toml` + `module.wasm`. Voir
`plugin-manifest.md`. Deux runtimes :

- `wasm` : sandbox Wasmtime. Obligatoire pour tout module tiers.
- `native` : crate Rust compilé dans l'hôte. Réservé aux modules du dépôt,
  revus, pour les traitements lourds (OCR, rendu). Pas encore chargé.

### Chargement et exécution (`fyp-host`)

Détail et justification : ADR 0003, section « Mise en œuvre ».

- **Découverte** (`discover`) : chaque sous-dossier qui a un manifeste
  (1 Mio au plus), validé avant toute lecture de code ; les refus sont
  rendus, pas tus. Des modules qui déclarent le même identifiant sont tous
  refusés (`DuplicateId`). La signature n'est pas vérifiée ici : un
  identifiant n'est encore que ce que le module dit de lui-même.
- **Signature** (`signature.rs`, dans `Host::load`) : `module.minisig`, une
  signature minisign de la clé du projet, couvre à la fois `manifest.toml`
  et `module.wasm`. Absente, illisible, d'une autre clé ou fausse, elle fait
  refuser le module avant toute compilation (`HostError::Unsigned`, avec la
  raison), sauf sur un hôte en mode développeur (`Host::accept_unsigned`).
  Un module chargé dit s'il est signé (`LoadedModule::signature_problem`).
- **Chargement** (`Host::load`) : `module.wasm` (8 Mio au plus) parcouru
  une fois (`shape.rs`), refusé si sa forme pourrait coûter trop cher à
  compiler (`ModuleTooComplex`), puis compilé sur un seul cœur, sans
  l'optimiseur de Cranelift, par Wasmtime 48. Refus si le module se sert
  d'une proposition WebAssembly hors de WebAssembly 2.0 (sans `externref`, que l'hôte compilé sans
  ramasse-miettes ne sait pas porter) et du SIMD relâché, ce que `rustc`
  produit pour `wasm32-wasip1` : GC (`rec`, `struct`, `ref.i31`, sous-type
  ouvert), exceptions, références de fonctions typées, appels terminaux,
  constantes étendues, mémoires multiples ou 64 bits, threads, tailles de
  page, arithmétique large, piles commutables, composants ; la configuration
  les désactive toutes par leur nom (`ALLOWED_PROPOSALS` dans `sandbox.rs`),
  y compris celles qu'un Wasmtime futur activerait par défaut. Refus aussi
  si ce n'est pas une commande WASI (`_start`, `memory` non partagée), si
  une importation n'est pas une fonction ou contredit la
  signature WASI de son nom, si le manifeste demande une permission que
  l'hôte ne fournit pas encore (toutes sauf `read_document` et
  `write_document`), déclare une limite au-dessus des plafonds de l'hôte
  (`HostLimits`, `LimitAboveCeiling`) ou porte un caractère de contrôle ou
  de mise en forme bidirectionnelle dans un champ texte. Chaque importation
  hors des quatorze fonctions WASI que l'hôte implémente (`wasi.rs`, aucune
  ne touche au système) est liée à un piège qui la nomme.
- **Exécution** (`LoadedModule::run`) : action, `min_inputs` et paramètres
  vérifiés ; attente d'une place parmi les `max_concurrent_runs` exécutions
  simultanées de l'hôte (le délai court à partir du démarrage) ; requête
  encodée sur l'entrée standard (`fyp_plugin_api::exchange`) ; store neuf
  avec les limites du manifeste ; `_start` sur un thread dédié, époque du
  moteur avancée toutes les 10 ms par un second thread. Les mémoires, tables
  et réponses de toutes les exécutions en cours sont prises sur un budget
  commun (`memory_budget_mib`, 4 Gio par défaut), ainsi que six fois la
  réponse pendant sa re-validation.
- **Arrêts**, tous des `HostError` : temps (`Timeout`), mémoire
  (`MemoryExceeded`), budget commun épuisé (`HostMemoryExhausted`), sortie
  (`OutputTooLarge`), capacité non accordée (`CapabilityDenied`), piège du
  module (`Trapped`, avec sa sortie d'erreur), code de sortie non nul
  (`Exited`), réponse illisible (`BadResponse`), erreur rendue par le module
  (`ModuleFailed`). Tout texte venu du module (message, sortie d'erreur,
  noms d'importation, messages de Wasmtime qui le citent) est borné et rendu
  inerte : caractères de contrôle et bidirectionnels remplacés par U+FFFD.
  Les documents d'entrée sont empruntés en lecture seule.
- **Re-validation** (`revalidate`) : `Document::open` (reconstruction si
  besoin), au moins une page, réécriture par le writer (table classique, ou
  flux xref si la numérotation est trop éparse), relecture sans
  réparation et avec un `startxref` exact (`relocated_startxref`). Seule
  la réécriture est rendue (`RunOutput::document`) ; une reconstruction
  est signalée (`RunOutput::reconstructed`).

Le module de fusion (`plugins/merge`) est une crate à deux cibles : la
bibliothèque (`handle`, testée en natif) appelle `ops::merge`, le binaire
est la commande WASI (`fyp_plugin_api::module::serve`). Compilé pour
`wasm32-wasip1` (environ 550 Kio en release), il n'importe que `fd_read`,
`fd_write`, `environ_get`, `environ_sizes_get`, `random_get` et
`proc_exit`. `python tools/build_modules.py` construit chaque module du
dépôt et le copie en `plugins/<nom>/module.wasm` (ignoré par Git) ;
`python tools/sign_modules.py --secret-key <clé>` le signe ensuite.

`fyp run <action> entrées… -o sortie [--param nom=valeur] [--modules
dossier] [--module id] [--allow-unsigned] [--password …]` emprunte tout ce chemin : découverte,
choix du module qui déclare l'action, entrées chiffrées déchiffrées par
l'hôte (le module ne reçoit jamais le mot de passe), exécution,
re-validation, écriture et relecture du résultat.

Tests (`crates/fyp-host/tests/sandbox.rs`, modules hostiles écrits en WAT) :
boucle infinie simple, dans la section `start` et en appels à l'hôte,
arrêtées au délai ; croissance de la mémoire et mémoire initiale trop
grande ; sortie sans fin ; appels à `path_open`, `sock_accept`,
`clock_time_get`, `poll_oneoff` et à une importation `env` ; pointeurs hors
mémoire (`EFAULT` pour le module, pas de panique) ; aucun dossier
préouvert, environnement vide ; permissions non déclarées ou indisponibles ;
paramètres refusés avant le démarrage ; modules malformés refusés au
chargement ; documents corrompus rejetés à la re-validation, objet illisible
absent de la réécriture ; plafonds de l'hôte, budget mémoire partagé entre
exécutions et clones de `Host` (test unitaire de `sandbox.rs`, qui attend
sur le budget lui-même plutôt que sur un délai), réponse et re-validation comptées dans ce
budget, file d'attente des exécutions ; texte hostile (échappements de
terminal, U+202E, message d'1 Mio) borné et inerte ; imposteur d'un
identifiant du dépôt refusé, identifiants en double,
manifeste surdimensionné ; re-validation du document le plus imbriqué sur
une pile d'1 Mio. Les quatorze fonctions WASI sont confrontées à un modèle
de référence écrit d'après la spécification (`wasi/fuzzing.rs`) : scripts
aléatoires à graine fixe dans `cargo test`, cible `host_wasi` pour
cargo-fuzz (sous Windows : `cargo +nightly fuzz run host_wasi --sanitizer
address`, la cible ne se lie pas sans ASan). Avec `plugins/merge/module.wasm` : mêmes octets que
`ops::merge` sur trois jeux de fixtures (dont un fichier chiffré et un
hybride) et, quand le corpus est là, sur deux de ses fichiers ;
`crates/fyp-cli/tests/run.rs` vérifie la même chose par la ligne de
commande. Ces tests sautent sans `module.wasm`, sauf avec
`FYP_REQUIRE_MODULES=1` : c'est le cas du job `wasm` de la CI, qui construit
d'abord les modules, puis les signe avec la clé de test publiée dans
`tests/fixtures/signed-modules/` (`FYP_REQUIRE_TEST_SIGNATURES=1`). Seuls les
tests unitaires de `fyp-host` font confiance à cette clé : signature valide,
chaque octet changé, fichiers échangés entre deux modules, autre clé,
fichier de signature hostile.
`crates/fyp-host/tests/shape.rs` tient les plafonds de forme : pour chacun,
un module au plafond se charge, un module juste au-dessus est refusé par
son nom et, en release, en moins de 100 ms.

## Feuille de route

`docs/feuille-de-route.md` : l'état du projet, ce que promet la 1.0 et ses
critères de sortie, les jalons proches et les blocs qui suivent, les dettes
connues et les décisions ouvertes. C'est le document à lire en premier ; les
versions y suivent `paliers.md`.

Les ADR et quelques documents parlent des « jalons » de la première feuille
de route, antérieure à ces numéros de version : jalon 0.1, le noyau (v0.0.1
à v0.0.10) ; jalon 0.2, les opérations de pages et les modules (v0.1.0,
v0.3.0, v0.3.1) ; jalon 0.3, l'application (v0.2.0, v0.3.2, v0.3.3). Les
jalons 0.4, 0.5 et 1.0 n'ont plus d'équivalent : la feuille de route les
remplace par des blocs, et chaque phrase d'ADR qui en cite un est datée et
renvoie au bloc voulu.
