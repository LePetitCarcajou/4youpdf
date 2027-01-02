# Fixtures

Petits PDF construits à la main, lisibles dans un éditeur de texte, un cas par
fichier. Ils servent aux tests unitaires du noyau.

- `minimal.pdf` — une page A4 vide, xref classique, PDF 1.7. Le plus petit PDF
  valide que doit accepter le noyau.
- `incremental.pdf` — `minimal.pdf` suivi d'une mise à jour incrémentale : une
  nouvelle version de l'objet 3 (MediaBox 612 × 792 au lieu de 595 × 842) et
  une section xref dont le trailer renvoie à la première par `/Prev 209`.
- `prev-loop.pdf` — `minimal.pdf` dont le trailer contient `/Prev 209`,
  l'offset de sa propre table xref : la chaîne `/Prev` boucle sur elle-même.

- `xrefstream.pdf` — les trois objets de `minimal.pdf` et un flux xref
  (ISO 32000-2, 7.5.8) non compressé, `/W [1 2 2]`, qui se liste lui-même.
  Le contenu du flux est binaire : 25 octets, cinq entrées de cinq octets.
- `objstm.pdf` — objets 1 et 2 (catalogue, arbre des pages) dans un object
  stream (7.5.7) compressé Flate ; la page reste un objet ordinaire ; flux xref
  Flate avec prédicteur PNG (`/Predictor 12 /Columns 5`).
- `hybrid.pdf` — fichier hybride (7.5.8.4) : la table classique ne connaît que
  les objets 1 et 2 ; la page (objet 3) est dans un object stream que seul le
  flux xref désigné par `/XRefStm` référence. Ce flux est encodé en
  ASCIIHex pour rester lisible.

Écarts à la norme fréquents dans le corpus, dérivés de `minimal.pdf` à
longueur constante (les offsets restent justes), que le noyau doit accepter
**sans** reconstruction :

- `gen-65536.pdf` — l'entrée libre de tête de la table porte la génération
  `65536` au lieu de `65535` (113 fichiers du corpus pdf.js).
- `inuse-offset-zero.pdf` — `xrefstream.pdf` plus une ligne de type 1 à
  l'offset 0 pour un objet 5 inexistant ; le lecteur la prend pour une entrée
  libre (22 fichiers du corpus). Produit par `fixtures_gen.rs`.
- `no-minor-version.pdf` — en-tête `%PDF-1.` sans chiffre mineur (suivi d'une
  ligne vide pour garder la longueur) ; lu comme PDF 1.0.
- `no-header.pdf` — aucun `%PDF` : la première ligne est un commentaire de
  huit octets au-dessus de 127. Le noyau tente le fichier avec la version
  supposée 1.4 et `quick_info` le signale (`header_present == false`).

Fichiers cassés, dérivés de `minimal.pdf`, que le noyau doit ouvrir en
reconstruisant la xref par scan (`Document::reconstructed()` non vide) :

- `bad-offsets.pdf` — les trois offsets de la table sont permutés : chaque
  entrée pointe sur le mauvais objet.
- `no-startxref.pdf` — les lignes `startxref` / `209` ont été supprimées.
- `garbage-xref.pdf` — la table et le trailer sont remplacés par du texte
  quelconque de même longueur ; `startxref` pointe toujours dessus.
- `prev-loop.pdf` — voir ci-dessus : la boucle `/Prev` est une table
  inutilisable, donc un cas de reconstruction.

Seconde série d'écarts, issue du nettoyage du rapport corpus (voir
`docs/architecture.md`, « Tolérances ») :

- `no-header-junk.pdf` — `minimal.pdf` dont la ligne `%PDF-1.7` est
  remplacée par huit octets quelconques (`XXXXXXXX`) : aucun en-tête, aucun
  commentaire, mais des objets. Accepté sans reconstruction.
- `root-dangling.pdf` — `minimal.pdf` avec `/Root 9 0 R` : la table est
  saine mais son `/Root` ne mène à rien ; reconstruction, le catalogue est
  retrouvé par son `/Type`.
- `startxref-off.pdf` — `minimal.pdf` avec `startxref 205` au lieu de
  `209` : la table est trouvée à côté, sans reconstruction
  (`Document::relocated_startxref() == Some(209)`).
- `object-zero.pdf` — `minimal.pdf` précédé d'un objet `0 0 obj` que la
  table liste en usage : entrée lue comme libre, objet ignoré, pas de
  reconstruction. Produit par `fixtures_gen.rs`.
- `root-direct.pdf` — objets 2 et 3 de `minimal.pdf`, catalogue écrit
  directement dans le trailer (`/Root << … >>`) : accepté, promu en objet
  indirect `4 0` par le writer. Produit par `fixtures_gen.rs`.

Fichier hostile, trouvé par l'audit de sécurité du 23 décembre 2026 :

- `xref-bomb-16.pdf` — une page et un flux xref de 16 Ko, `/W [1 0 0]`, qui
  se décompresse en 16 Mio de lignes d'un octet, autant d'entrées libres :
  712 Mio de mémoire avant la session securite-bombes. La table est refusée
  par une erreur qui nomme la limite, et la page est retrouvée par le scan.
  Produit par `fixtures_gen.rs`.

Chaînes de filtres hostiles (session chaine-de-filtres, 1er janvier 2027),
produites par le test `#[ignore]` de `crates/fyp-core/tests/filter_chain.rs`.
Le catalogue et la page sont dans l'object stream piégé ; le lire est une
erreur qui nomme la limite :

- `filters-many.pdf` — onze filtres `/Crypt`, un de trop.
- `filters-empty-blocks.pdf` — 1,9 Ko, décompressé deux fois : la première
  donne 1 Mo de blocs deflate vides, qui occupaient `fyp info` plusieurs secondes.

Flux piégés en nombre (session budget-de-decodage, 1er janvier 2027), produit
par le test `#[ignore]` de `crates/fyp-core/tests/decode_budget.rs` :

- `streams-long-to-decode.pdf` — 13 Ko, 40 pages, chacune seule dans un
  object stream de 60 Ko de blocs deflate vides une fois décompressé. Chaque
  flux est permis ; ensemble, ils occupaient `fyp info` plusieurs secondes.
  Les deux premiers sont lus, les autres refusés par une erreur qui nomme la
  limite.

Lecture bornée de fichiers aux objets longs à parcourir, produits par le test
`#[ignore]` de `crates/fyp-core/tests/pages_budget.rs` :

- `pages-long-to-read.pdf` — 3 Ko, 200 pages qui suivent chacune 7 Mio de
  blancs dans un même object stream. Le flux n'est décodé qu'une fois, mais
  chaque page reparcourt les blancs : `fyp links` y passait deux minutes. Le
  document s'ouvre, et la lecture de ses pages est refusée par une erreur qui
  nomme la limite.
- `boxes-long-to-read.pdf` — 2 Ko, 20 pages courtes dont la `/MediaBox` est
  un même objet, précédé de 7 Mio de blancs. Le noyau lit les pages ;
  l'application, qui lit aussi leurs dimensions, refuse le fichier.
- `dests-long-to-copy.pdf` — une page de 200 liens vers une même destination
  nommée, un tableau d'un million et demi de nombres. Recopiée pour chaque
  lien, elle occupait `fyp links` neuf secondes ; les liens sont lus.

Fichiers chiffrés par le handler de sécurité standard (ISO 32000-2, 7.6),
mot de passe utilisateur vide, mot de passe propriétaire `owner`, produits
par `fixtures_gen.rs` avec `fyp-crypto` (vecteurs d'initialisation et sels
fixes, donc fichiers identiques à chaque exécution). Chacun contient la page
de `minimal.pdf` avec un flux de contenu Flate puis chiffré, et un
dictionnaire `/Info` dont le `/Title` est une chaîne chiffrée :

- `encrypted-rc4.pdf` — révision 3, `/V 2`, RC4 128 bits, PDF 1.4.
- `encrypted-aes256.pdf` — révision 6, `/V 5`, AES-256 par le crypt filter
  `/StdCF` (`/CFM /AESV3`), PDF 2.0.
- `encrypted-user-password.pdf` — `encrypted-rc4.pdf` avec le mot de passe
  utilisateur `user` : sans mot de passe, `Error::WrongPassword`. Le seul
  fichier du dépôt qui ne s'ouvre pas sans mot de passe, pour les cas où
  l'application en rencontre un sans pouvoir le demander (fusion).

Fichier régulier, pour l'interface plutôt que pour un écart à la norme :

- `mixed12.pdf` — douze pages qui mélangent les orientations : A4 portrait et
  paysage, une de chaque tournée par `/Rotate 90`, Letter, et une page de
  300 × 800 points, plus haute qu'une A4 pour sa largeur. Chacune est
  quadrillée et porte son numéro : c'est de quoi voir d'un coup d'œil si les
  vignettes de l'application restent alignées quelle que soit la forme de la
  page. Produit par `fixtures_gen.rs`, vérifié par
  `crates/fyp-core/tests/ops.rs`.

Navigation : signets (ISO 32000-2, 12.3.3), liens (12.5.6.5), destinations
nommées (12.3.2.3, 7.9.6). Lus par `crates/fyp-core/tests/navigation.rs`,
qui attend la liste exacte des signets de chacun, et des liens de
`links.pdf`, `outline.pdf`, `link-disguised-uri.pdf` et `minimal.pdf`, et
par `crates/fyp-cli/tests/navigation.rs` (`fyp outline`, `fyp links`) :

- `outline.pdf` — trois pages et des signets sur trois niveaux : titres en
  PDFDocEncoding (dont la puce `0x80`) et en UTF-16BE (« Été ✓ ») ; cibles
  par destination explicite (`/Fit`, `/XYZ`), par un nom du `/Dests` du
  catalogue (PDF 1.1, `/FitR`), par une chaîne de l'arbre de noms `/Names
  /Dests` (`/FitH`), par une action `/URI`, et un signet sans cible.
- `links.pdf` — deux pages ; la première porte cinq liens (destination
  explicite, `/GoTo`, `/URI` en `https:`, `/Launch`, `/URI` en
  `javascript:`), dont un aux coins donnés à l'envers, et une annotation
  de texte qui n'est pas un lien. La seconde n'a aucun lien.
- `outline-next-loop.pdf` — deux signets dont les `/Next` mènent l'un à
  l'autre : chacun est lu une fois.
- `outline-first-self.pdf` — un signet dont `/First` est lui-même, suivi
  d'un frère sain : lus une fois chacun.
- `dest-missing-page.pdf` — signets vers un objet absent, vers un objet qui
  n'est pas une page, vers le numéro de page 5 d'un document d'une page, et
  vers le numéro 0 (toléré : lu comme la première page). Les trois premiers
  sont gardés, cible non suivie. Les opérations de pages ne savent pas
  donner un résultat sans destinations mortes à partir de ce fichier ;
  `crates/fyp-core/tests/ops.rs` l'écarte pour cette raison.
- `names-cycle.pdf` — arbre de noms `/Dests` dont les nœuds se citent
  (5 → 6 → 5, et 6 → 6) à côté de la feuille qui tient le seul nom : le nom
  est trouvé, un nom absent donne une cible non suivie.
- `link-disguised-uri.pdf` — une page, deux liens `/URI` qui ne sont pas
  de l'ASCII 7 bits (12.6.4.8) : l'un contient les octets UTF-8 de U+202E
  (inversion du sens d'écriture), qui feraient lire
  `https://exaexample.org` à l'écran ; l'autre finit par l'octet `0xFF`,
  qui n'est pas de l'UTF-8. Les deux sont rendus encodés en `%XX`
  (session v0.6.0-A2).
- `rotate-odd.pdf` — trois pages de CropBox `[100 100 400 500]` tournées
  par `/Rotate 90.0`, `-45` et `-135`, que la norme veut multiple de 90
  (ISO 32000-2, 7.7.3.3), chacune avec un lien sur le coin haut gauche de
  sa boîte. La fenêtre place ses liens comme PDFium tourne la page : un
  quart, aucun, trois quarts. Produit et lu par `app/src/links.rs`
  (`generate_rotate_odd`, ignoré, puis
  `a_link_lies_where_pdfium_turns_an_odd_rotation`).
- `links-trapped.pdf` — une page et six liens `/URI` : deux `mailto:` qui
  demandent une pièce jointe (`attach=`, `%41ttachment=`), deux adresses
  web sans site (`http:///C:/…`, `https://:443/`), puis un `mailto:` et une
  adresse `https:` ordinaires. La fenêtre ne suit que les deux derniers.
  Produit et lu par `app/src/links.rs` (`generate_links_trapped`, ignoré,
  puis `the_trapped_links_of_a_file_are_not_followed`), et ouvert par
  `tools/ui_smoke/navigation.py`.
- `leftovers.pdf` — trois pages, et tout ce qu'un PDF peut ranger hors de
  ses pages : formulaire (un champ par page, un champ dont les deux cases
  sont sur les pages 1 et 2, un champ sans case, `/CO`, `/XFA`), structure
  balisée (un élément par page, un élément à cheval sur les pages 1 et 2,
  `/ParentTree`, `/IDTree`), signets (un par page, dont un par destination
  nommée et un titre de chapitre), pièce jointe du document et pièce jointe
  posée sur la page 2, script d'ouverture, `/PieceInfo`, `/Names /Pages`,
  métadonnées XMP. Chaque donnée porte un marqueur qui dit à quelle page
  elle tient : `MARK-P2-FIELD` à la page 2, `MARK-P1P2-…` aux pages 1 et
  2, `MARK-DOC-…` au document entier, `MARK-ANY-…` à ce que toute copie
  garde. Une copie de quelques pages a les marqueurs de ses pages et aucun
  autre. Produit et lu par `crates/fyp-core/tests/partial.rs`
  (`generate_leftovers`, ignoré, puis les tests qui lisent la fixture), lu aussi
  par `crates/fyp-cli/tests/write.rs`.
- `leftovers-loose.pdf` — deux pages, et les mêmes arbres écrits comme
  des fichiers réels ou hostiles les écrivent : formulaire qui ne liste
  qu'une partie de ses champs, champ écrit sur place, signature qui nomme
  le catalogue, note qui répond à une note de l'autre page, destinations
  nommées dans un arbre à `/Limits` et à feuille indirecte, structure à
  références sans `/Type`, élément écrit sur place, cellule vide, élément
  que seul `/ParentTree` nomme, signet à script, signet hors de la chaîne,
  `/OpenAction` suivi d'un script. `KEEP-…` tient à la page 1, `LEAK-…` à
  la page 2 ou au document. Produit et lu par
  `crates/fyp-core/tests/partial.rs` (`generate_leftovers_loose`, ignoré,
  puis `the_loose_fixture_keeps_its_first_page_and_nothing_of_the_other`) ;
  les autres formes du même fichier de tests sont fabriquées en mémoire.
- `signed.pdf` — deux pages, un champ de signature rempli sur la première,
  `/ByteRange` exact mais signature inventée : aucun outil ne la dira bonne.
- `signature-empty.pdf` — le même champ sans `/V` : à signer, pas signé.
- `fields-loop.pdf` — arbre de champs dont un enfant cite son parent, sans
  signature. Les trois sont produits et lus par
  `crates/fyp-core/tests/signature.rs` (générateur ignoré), et lus par les
  tests de `fyp-cli`, de l'application et par `tools/ui_smoke/signed.py`.
- `shared-resources.pdf` — trois pages sous une seule liste de ressources,
  héritée du nœud `/Pages` : une image, une police et un formulaire XObject
  qui porte un texte pour chaque page, marqués `MARK-P1-IMAGE`,
  `MARK-P2-FORM`, etc. Le formulaire de la page 3 nomme la liste commune
  comme la sienne. Une copie de quelques pages n'a que les marqueurs des
  siennes. Produit et lu par `crates/fyp-core/tests/partial.rs`
  (`generate_shared_resources`, ignoré, puis
  `a_form_xobject_only_another_page_draws_does_not_stay`), lu aussi par
  `crates/fyp-cli/tests/write.rs`.

Table de cas, pas un PDF :

- `page-ranges.tsv` — des listes de pages telles qu'on les tape (`1,3,5-8`,
  `8-5` pour l'ordre inverse), avec le nombre de pages du document et ce que
  la lecture doit donner : les pages, ou le refus mot pour mot. Deux lecteurs
  la parcourent et doivent s'accorder cas par cas : celui de la ligne de
  commande (`parse_pages`, test
  `page_lists_are_read_as_the_shared_cases_say` de
  `crates/fyp-cli/src/main.rs`) et celui de la fenêtre
  (`app/ui/src/pagerange.ts`, `app/ui/tests/pagerange.test.ts`). Écrite à la
  main ; son en-tête décrit le format.
- `page-ranges-once.tsv` — même format, pour une opération qui prend
  chaque page une fois (extraire, supprimer, tourner) : une page tapée deux
  fois est refusée (« la page 3 est demandée deux fois »). Lue par
  `parse_pages_once` de la ligne de commande (test
  `page_lists_taken_once_are_read_as_the_shared_cases_say`) ; la fenêtre
  (`readPages`) la lira à la session v0.5.1-C2.

`xrefstream.pdf`, `objstm.pdf`, `hybrid.pdf`, `inuse-offset-zero.pdf`,
`object-zero.pdf`, `root-direct.pdf`, `encrypted-rc4.pdf`,
`encrypted-aes256.pdf`, `encrypted-user-password.pdf`, `mixed12.pdf` et les
sept fichiers de navigation sont produits par les tests `#[ignore]` de
`crates/fyp-core/tests/fixtures_gen.rs`, qui calculent les offsets et
écrivent des fichiers identiques à chaque exécution :

```
cargo test -p fyp-core --test fixtures_gen -- --ignored
```

À ajouter au fil du développement : `/Length` indirect, LZWDecode.

`signed-modules/` — des modules signés, pour les tests de `fyp-host` :

- `throwaway-test-key.key` et `.pub` : une **clé de test jetable**, sans mot
  de passe, publiée exprès. Elle ne protège rien et le logiciel ne
  l'accepte pas : seuls les tests unitaires de `fyp-host` lui font
  confiance. Ce n'est pas la clé du projet, dont la moitié secrète n'est
  jamais dans le dépôt.
- `merge/` : le manifeste de `plugins/merge` avec un code minuscule qui
  répond « signed fixture » ; `second/` : le même sous un autre identifiant.
  Tous deux signés par la clé de test.
- `merge-by-other-key.minisig` : `merge/` signé par une autre clé, détruite
  depuis. `merge-legacy.minisig` : `merge/` signé par la clé de test dans
  l'ancien format de minisign, sans préhachage (`minisign -S -l`).

Pour les refaire (minisign installé) :

```
cargo test -p fyp-host --test sandbox -- --ignored write_signed_module_fixtures
python tools/sign_modules.py --secret-key tests/fixtures/signed-modules/throwaway-test-key.key tests/fixtures/signed-modules/merge tests/fixtures/signed-modules/second
```
