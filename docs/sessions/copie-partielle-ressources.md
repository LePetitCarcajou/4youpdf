# Session copie-partielle-ressources — une page extraite n'emporte ni les images ni le texte des autres

**Type** : session de sécurité issue de l'audit du 27 décembre 2026, suite
de v0.6.1-E ; palier v0.6.2, session 3 sur 3 (voir « Jalon ») ·
**Lancement** : `/brief copie-partielle-ressources` · **Arrêt en phase
1** : oui, la session mesure d'abord et Martin valide les décisions
ci-dessous, qui ne sont que proposées · **Crates autorisés** : `fyp-core`
(le noyau bouge, c'est l'objet de la session), `fyp-cli` (messages),
`fuzz/`. Aucune dépendance nouvelle. Rien dans `app/` : la session peut
tourner dans le cloud.

Brief écrit le 27 décembre 2026 à la demande du coordinateur, après le
« oui » de Martin à une session à part. Aucun code n'est commencé : la
v0.6.1 passe d'abord.

## À lire d'abord

- `docs/sessions/v0.6.1-E-rapport.md`, § 1 (choix 1) et § 6 (D13).
- `docs/architecture.md`, « Copie partielle », et
  `crates/fyp-core/src/ops/partial.rs` : ce que la copie partielle fait
  déjà, ses bornes (`Budget`, `NODE_SIZE`), `Leftovers`.
- `crates/fyp-core/src/ops.rs`, `Builder::build` : les attributs hérités
  (`/Resources`) sont résolus dans chaque page avant la copie.
- `crates/fyp-core/src/lexer.rs` et `filters.rs` : ce que le noyau sait
  déjà lire (jetons, `FlateDecode`, `ASCIIHex`, `ASCII85`, `RunLength` ;
  pas `LZWDecode`).
- `docs/backlog-technique.md`, « Une copie partielle garde ce qu'une page
  gardée partage avec une page laissée ».
- `SECURITY.md`, la limite annoncée.
- ISO 32000-2, 7.8 (flux de contenu et ressources), 8.10 (formulaires
  XObject), 8.9.7 (images en ligne), 9.6.4 (polices de type 3), 8.7.3
  (motifs).

## Objectif

Quand l'utilisateur extrait la page 1 d'un document, le fichier ne
contient plus l'image, la police ou le dessin que seule une autre page
employait, même si les deux pages se partageaient une même réserve de
ressources. Un dessin peut porter du texte : un formulaire XObject rangé
dans la réserve commune peut contenir tout le texte d'une page laissée
(constaté par le testeur de la clôture v0.6.1,
`docs/sessions/v0.6.1-cloture-tests.md`, D1). Ce n'est donc pas une
affaire de documents scannés seulement. C'est la dernière limite sérieuse de « j'extrais la page 1,
j'envoie la page 1 » : des scanners et des imprimantes PDF écrivent une
réserve commune à toutes les pages.

## Ce que le noyau doit apprendre à lire

Aujourd'hui le noyau copie les flux de contenu sans les lire. Pour savoir
de quoi une page se sert, il lui faut :

1. **Un lecteur de flux de contenu** : la suite d'opérandes et
   d'opérateurs d'une page (7.8.2), flux décodé, `/Contents` en tableau lu
   comme un seul flux (un jeton peut être coupé entre deux morceaux).
   Lecture seule : rien n'est réécrit dans le contenu.
2. **Les opérateurs qui nomment une ressource**, et la sous-réserve de
   chacun :

   | Opérateur | Sous-réserve de `/Resources` |
   |---|---|
   | `Do` | `/XObject` |
   | `Tf` | `/Font` |
   | `gs` | `/ExtGState` |
   | `cs`, `CS`, et l'opérande nom de `scn`, `SCN` | `/ColorSpace`, `/Pattern` |
   | `sh` | `/Shading` |
   | `BDC`, `DP` (opérande nom) | `/Properties` |
   | image en ligne `BI … ID … EI`, clé `/CS` | `/ColorSpace` |

3. **Les contenus imbriqués**, chacun avec sa propre réserve : formulaire
   XObject (et celle de la page s'il n'en a pas, forme ancienne), motif
   pavé, glyphes d'une police de type 3 (`/CharProcs`), masque d'un état
   graphique (`/SMask /G`), apparences des annotations gardées (`/AP`).

## Décisions proposées (à valider par Martin en phase 1)

1. **Seule la copie partielle change.** Une copie complète (rotation,
   fusion entière) reste identique octet pour octet.
2. **Chaque page gardée reçoit sa propre réserve, réduite aux noms que son
   contenu emploie.** L'objet partagé de la source n'est jamais modifié :
   deux pages gardées qui le partageaient reçoivent chacune la leur.
3. **Dans le doute, on garde.** Si un contenu ne peut pas être lu (filtre
   que le noyau ne décode pas, flux abîmé, limite atteinte), la réserve de
   cette page reste entière et l'utilisateur est prévenu. Retirer à tort
   une image abîmerait la page ; la garder à tort est la limite
   d'aujourd'hui, annoncée.
4. **L'utilisateur est prévenu dans les deux sens** : `Leftovers` et `fyp`
   disent combien de ressources n'ont pas été reprises, et nomment les
   pages dont la réserve n'a pas pu être réduite.
   Tant qu'une réserve reste entière, `fyp` le dit : aujourd'hui il ne
   dit rien (même compte rendu, D3).
5. **Un nom employé mais absent de la réserve** est laissé tel quel (le
   fichier était déjà ainsi).
6. **Les bornes de la copie partielle valent ici** : lecture sans
   récursion non bornée, formulaires qui se nomment en boucle lus une
   fois, mémoire débitée du budget de l'opération, aucune panique.
7. **`/ProcSet` reste** (obsolète, sans donnée).

## Questions laissées à la session

- Où ranger le lecteur (`fyp-core::content`, module public ou privé) et
  quelle API minimale ; il resservira au texte (bloc A de la feuille de
  route) : le dire dans le rapport, sans l'élargir pour autant.
- Réduire aussi la réserve propre d'un formulaire XObject gardé, ou
  seulement celle des pages.
- Le libellé de `fyp`.
- Faut-il lire `LZWDecode` : seulement si la mesure de phase 1 montre que
  des fichiers réels en dépendent ; sinon ligne de backlog.

## Hors périmètre

- Le contenu invisible d'une page gardée (calque masqué, texte hors
  cadre, objet recouvert) : `docs/backlog-ui.md`.
- `/PageLabels`, `/OCProperties`, métadonnées : backlog.
- Toute réécriture d'un flux de contenu, toute extraction de texte.
- La fenêtre : elle profite du noyau sans changer.

## Critère de fin

- Fixture `tests/fixtures/shared-resources.pdf` (trois pages, une réserve
  héritée du nœud `/Pages`, une image, une police et un formulaire par
  page, marqués, le formulaire de chaque page portant un texte) ; test
  `a_form_xobject_only_another_page_draws_does_not_stay` dans
  `crates/fyp-core/tests/partial.rs` : une copie de chaque sous-ensemble de pages ne contient
  que les marqueurs de ses pages, et chaque page gardée se dessine avec
  tout ce qu'elle emploie.
- Un test par forme du tableau ci-dessus et par contenu imbriqué ; un
  test du repli (décision 3) ; un test de borne sur des formulaires en
  boucle et sur un contenu très long.
- Mesure de phase 1, sur le PC ou le corpus : combien de fichiers
  partagent une réserve entre pages, combien ont un contenu que le noyau
  ne sait pas décoder.
- `cargo test`, `cargo clippy` sur les crates touchés, compilation
  `wasm32-wasip1`, cible de fuzz du lecteur de contenu ajoutée.
- `SECURITY.md`, `CHANGELOG.md`, `docs/architecture.md` à jour ; entrée du
  backlog fermée ou réduite à ce qui reste.

## Pour le testeur

Les pièges d'un lecteur de contenu, chacun dans les deux sens (une donnée
d'une page laissée qui reste, une ressource d'une page gardée perdue) :

- une image en ligne dont les octets contiennent `Do`, `EI` ou un nom ;
  `EI` sans espace avant ; image en ligne tronquée ;
- un opérateur écrit dans une chaîne, un commentaire ou une section
  `BX … EX` ;
- un nom écrit avec un échappement (`/F#31` est `/F1`) ; deux noms qui ne
  diffèrent que par là ;
- `/Contents` en tableau qui coupe un jeton, un nom ou une chaîne entre
  deux flux ; un morceau du tableau illisible ;
- une réserve indirecte partagée, des sous-réserves indirectes partagées
  (`/XObject 9 0 R` commun), une réserve héritée de deux niveaux ;
- deux pages gardées qui partagent la réserve et n'emploient pas les mêmes
  noms ; une page prise deux fois dans une fusion ;
- un formulaire sans `/Resources`, un formulaire qui se dessine lui-même,
  deux formulaires qui se dessinent l'un l'autre, mille niveaux ;
- une ressource employée seulement par un motif, un glyphe de type 3, un
  masque, l'apparence d'une annotation gardée ;
- un contenu `LZWDecode`, chiffré, de plusieurs dizaines de mégaoctets
  décodés, ou vide ;
- `scn` avec et sans nom de motif ; `BDC` avec un dictionnaire en ligne au
  lieu d'un nom ;
- comparer la page rendue avant et après (PDFium ou autre lecteur, sur le
  PC) : aucune différence visible.

## Pour le relecteur

- Le repli de la décision 3 est-il pris dans tous les cas d'échec, et
  jamais une ressource retirée sur une lecture incomplète ?
- L'objet partagé de la source est-il intact ; une copie complète
  est-elle inchangée octet pour octet ?
- Bornes, absence de panique, compilation wasm, aucune dépendance.
- La documentation promet-elle exactement ce que fait le code ? Le dépôt
  est public : décrire la correction, pas une recette.

## Jalon

**v0.6.2, troisième session, dans le cloud** (placée par le coordinateur
le 27 décembre 2026, à confirmer par Martin) : juste après la v0.6.1,
avec la signature des modules et l'avertissement sur les PDF signés. Le
palier garde ses trois sessions, et la limite est fermée plus tôt qu'en
v0.7.1. La session ne touche pas la fenêtre. Pas avant la publication de
la v0.6.1.

## Après la session (Martin)

1. Valider les décisions en phase 1, sur la mesure.
2. Relire et fusionner la pull request ; checklist manuelle du rapport
   (comparaison du rendu sur le PC).
