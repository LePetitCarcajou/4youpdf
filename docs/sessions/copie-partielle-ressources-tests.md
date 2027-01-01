# Compte rendu du testeur : copie-partielle-ressources

**Résumé.** 142 petits PDF fabriqués, 28 essais de charge ou de limite, 5 000 fichiers mutés, 19 mutants du code, et 4 504 fichiers du corpus passés à la comparaison de rendu avec `main`.
**1 défaut bloquant** : une page gardée perd un dessin, parfois sans avertissement (D1). **4 à corriger** (D2 à D5). **2 pour le backlog** (D6, D7).
Le critère de fin est tenu sur la fixture (les 6 sous-ensembles stricts de pages) et aucune perte n'apparaît sur le corpus. La décision 3 (« dans le doute, on garde ») est fausse dans les cas D1, D4 et D5.
L'arbre de travail est identique avant et après (statut et sha256 des fichiers modifiés et non suivis).

Tous les chemins relatifs ci-dessous partent de `/home/user/4youpdf/target/agents/copie-partielle-ressources/`.

## 1. Vérifications de base

| Commande | Résultat |
|---|---|
| `cargo test -p fyp-core` | vert (145 tests unitaires, et tous les fichiers d'intégration) |
| `cargo test -p fyp-cli`, `cargo test -p fyp-host` | verts |
| `cargo clippy -p fyp-core -p fyp-cli --all-targets -- -D warnings` | code 0 |
| `cargo build -p fyp-core --target wasm32-wasip1` | code 0 |
| `cargo fmt --check -p fyp-core -p fyp-cli` | propre |
| `cargo check --bin content` (cible de fuzz, dans une copie) | compile ; pas lancée avec libFuzzer |
| `Cargo.lock` | inchangé |

Je n'ai pas lancé `cargo test --workspace`. `app/ui/` n'a pas changé, donc ni `build_ui.py` ni `ui_smoke`.

## 2. Cas essayés

« Rendu » veut dire : page rendue par PDFium depuis la source, puis depuis l'extraction.

| Cas | Script | Attendu | Obtenu | Verdict |
|---|---|---|---|---|
| `shared-resources.pdf`, pages 1 ; 2 ; 3 ; 1,2 ; 1,3 ; 2,3 | en ligne de commande | marqueurs des seules pages gardées | exactement cela | ok |
| Chaînes, commentaires, `BX`, noms échappés (`/#4b`, `/F#31` contre `/F#2331`), octets hauts, `[`, `{` et `]` orphelins, NUL | `sondes/s1.py`, `s4.py`, `s12.py` | rendu égal, pas de fuite | idem | ok |
| Image en ligne : `Do` dans les octets, `EI` collé, tronquée, A85, `/L` | `s1.py` | égal, ou repli annoncé | idem | ok |
| Image en ligne : octets contenant ` EI %…` ou ` EI (…` | `s1.py`, `s2.py` | repli | ressource perdue sans avertissement | **D4** |
| `/Contents` en tableau : jeton, chaîne, image, commentaire ou échappement coupé, morceau LZW, illisible ou vide | `s2.py` | égal ou repli | idem | ok |
| Flate coupé, corrompu, sans Adler, avec des octets en trop ; `/Length` faux | `s2.py`, `s12.py` | égal ou repli | idem | ok |
| Formulaire sans `/Resources`, réserve vide, partielle ou partagée, contenu lisible, boucles | `s1.py`, `s12.py` | égal | idem | ok |
| Même formulaire, réserve vide ou partielle, contenu **illisible** (LZW, `EI` ambigu) | `s2.py`, `s3.py`, `s12.py` | repli sur la réserve de la page | dessin perdu | **D1** |
| Type 3 (sans réserve, partagée, vide, en ligne, par `gs`, par `/DA`), motifs, masques, `sh`, `scn` avec et sans nom, `BDC`, OCG | `s3.py` | égal, pas de fuite | idem, hors D1 | ok |
| Image dont `/Subtype` est une référence | `s4.py` | égal | espace de couleur perdu | **D5** |
| `/DR` sur un widget ou un champ, `/AP` d'un champ parent, `/Resources` d'un glyphe ou d'une image | `s5.py` | pas de fuite | réserve commune entière, sans avertissement | **D2** |
| `/IRT`, `/Popup` ou `/Hide` vers une annotation hors page, `/StmOwn` | `s3.py`, `s4.py` | pas de fuite | fuite sans avertissement | **D7** |
| Arbre de structure mêlant deux pages, `/Templates`, `/XFA`, `/AF`, `/SeparationInfo` | `s4.py` | pas de fuite | idem | ok |
| AES-256, object streams, xref absente, héritage à deux niveaux | `s4.py` | égal | idem | ok |
| Fusion : 1 + 2 ; page `1,1` ; un fichier entier + une partie ; pages illisibles de deux fichiers. Découpage | en ligne de commande, `s9.py` | réserve par page, bons numéros de page et de fichier | idem | ok |
| Copies complètes contre `main` : 333 `rewrite`, 331 rotations, 331 fusions | `s10.py` | octet pour octet | 0 différence | ok |
| Contenu de 60 Mo, bombes de 300 et 400 Mo, tableau de 500 fois le même flux, 100 Mo de `(` ou de `[`, 150 noms de 1 Mo | `s6.py` | borné | moins de 1 s, 310 Mo au plus | ok |
| Page bombe à côté d'une page saine ; bombe sur une page laissée | `s11.py` | seule la page bombe est nommée ; rien si elle est laissée | idem | ok |
| P pages dessinant un formulaire qui emploie A noms ; 1 500 formulaires croisés | `s8.py`, `s6.py` | coût borné | quadratique | **D3** |
| 5 000 mutations d'octets : panique, blocage, rendu contre `main` | `mut.py` | aucun | 0 panique, 0 blocage, 8 rendus différents, voir la note | ok |
| Lecteur seul : 30,9 millions de contenus aléatoires, puis 800 000 contenus valides dont les noms sont connus | `soup/src/main.rs` | pas de panique, pas de perte | 0 panique, 0 perte, invariant de la cible de fuzz tenu | ok |

**Corpus** (`sondes/corpus.py`, résultats dans `corpus1.tsv`). Les fichiers d'une page ont reçu une page blanche pour que la copie soit partielle.
- 4 397 fichiers rendus et comparés, environ 5 750 pages ; 391 copies plus petites qu'avec `main` ; 32 pages avec avertissement.
- 3 rendus différents au premier passage, tous dus à PDFium : les fichiers extraits sont identiques octet pour octet (polices non incorporées, rendu instable).
- 108 fichiers sans comparaison : illisibles par PDFium ou pikepdf, ou même échec avec les deux binaires.
- 3 fichiers font planter ou tourner PDFium sans fin (`jpx_numcomps`, `tiling-pattern-tiny-steps` et `-large`). Pour les deux derniers, les sorties des deux binaires ont la même empreinte.

**Note sur les 8 mutations.** Sept touchent le nom de la police ou son objet ; rendues dix fois, les deux versions ont un rendu commun. La huitième change `/SMask` en `/SMas-1k`, que PDFium semble encore lire comme un masque. Je ne les compte pas comme défauts.

## 3. Défauts

### D1. Un formulaire illisible qui a sa propre réserve fait perdre des dessins à la page. **Bloquant**

La page dessine `/F`. `/F` a `/Resources << >>` ou `<< /ProcSet [/PDF] >>`, et son contenu, en LZW, dessine `/K`, qui n'est que dans la réserve de la page. PDFium affiche `/K` dans la source ; il disparaît de l'extraction.

- Réserve vide, directe ou par référence : **aucun avertissement**.
- Réserve partielle : la page est dite « garder toutes les ressources », ce qui est faux.
- Même résultat sans LZW, avec un contenu clair dont la fin d'image est ambiguë (`ID ab EI \x01\x02x EI /K Do`), pour l'apparence d'une annotation et pour le groupe d'un masque.
- Reproduction : `out/lzw-form-res-vide.pdf`, `lzw-form-res-partielle.pdf`, `ii-ambigue-form-res-vide.pdf`, `gs-imbrique-lzw.pdf`, `annot-AP-res-partielle-lzw.pdf`.

Cause, dans `crates/fyp-core/src/ops/partial/resources.rs` :
- `Reading::answer`, branche `None` : `holder.pool.is_none()`, commentée « One that has its own resources needs no other ». La branche des noms connus, elle, cherche au-dessus dès qu'un nom manque.
- `pages_left_whole` ignore un contenu illisible dont la réserve est vide.

Tests à ajouter dans `crates/fyp-core/tests/partial_resources.rs`, fichiers fabriqués en mémoire :
- `an_unreadable_form_with_an_incomplete_list_keeps_the_one_above` : pour `/Resources` valant `<< >>`, `<< /ProcSet [/PDF] >>` et une référence vers `<< >>`, avec un contenu `/LZWDecode`, puis avec l'image ambiguë suivie de `/K Do`. `KEEP-1` reste et `unread == [(0, 0)]`.
- Le même contrôle pour une apparence d'annotation et un `/SMask /G`.

### D2. Des porteurs de réserve oubliés ramènent la liste commune sans avertissement. **À corriger**

| Porteur | Reproduction (`out/`) |
|---|---|
| `/DR` d'un widget, d'une annotation FreeText ou d'un champ parent | `widget-DR-partage.pdf`, `champ-parent-DR.pdf`, `widget-DR-sans-AcroForm.pdf` |
| `/Resources` d'un glyphe de type 3 | `glyphe-Resources-partage.pdf` |
| `/AP` d'un champ parent | `champ-parent-AP.pdf` |
| `/Resources` posé sur une image | `image-avec-Resources.pdf` |

Ces formes existent dans de vrais fichiers. J'ai ajouté un formulaire marqué à chaque réserve de 4 504 fichiers (`sondes/poison.py`, puis `chain.py`) : la marque survit sans avertissement dans 121, dont 107 par le `/DR` d'une annotation (formulaires de qpdf et pdf.js) et 5 par des glyphes. La marque est injectée : cela prouve que le chemin existe, pas que ces fichiers fuient aujourd'hui.

`SECURITY.md` n'annonce qu'une exception, la page illisible, et la nouvelle entrée du backlog ne cite pas ces porteurs.

Tests à ajouter dans `partial_resources.rs` :
- `the_resources_of_a_field_or_a_widget_do_not_bring_the_shared_list_back`
- `a_glyph_keeps_what_it_draws_of_its_own_list`, avec un glyphe qui porte `/Resources 5 0 R`.

### D3. Temps quadratique non débité. **À corriger**

`Reading::drawn_by` parcourt tout `asked` à chaque nouveau dessinateur, sans rien débiter de `work` ni de `budget`.

| Fichier | `main` | Cette session |
|---|---|---|
| 40 000 pages dessinant un formulaire qui emploie 200 000 noms (5,9 Mo) | 0,66 s | **17,8 s** |
| Le même en object streams (1,2 Mo) | non mesuré | **19,5 s** |
| 1 500 formulaires qui se dessinent tous (5 Mo) | 0,03 s, 27 Mo | **11,4 s, 1 Go**, puis repli |

- Doubler P ou A double le temps, et aucune limite n'a arrêté le premier cas.
- Le dernier cas dépasse nettement les 512 Mo de `DEFAULT_MAX_RETAINED` : le débit sous-estime la mémoire réelle.
- Reproduction : `python3 s8.py 40000x200000` et `python3 s6.py formes-croisees-res`.
- Piste : garder à part les seules demandes manquantes, et débiter ce parcours.

Test à ajouter : `a_form_drawn_by_many_pages_costs_its_size`, sur le modèle de `a_long_scan_is_cut_in_the_time_its_size_calls_for`.

### D4. Une fin d'image en ligne mal devinée est déclarée certaine. **À corriger**

`BI /W 40 /H 1 /BPC 8 /CS /G ID ab EI %ccccc…` (40 octets) ` EI /K Do`. Le lecteur s'arrête au premier `EI` ; le `%` ou la `(` qui suit masque la vraie fin et `/K Do`. `certain` vaut `true`, `/K` est retiré et rien n'est dit. PDFium, qui se sert de la taille de l'image, dessine bien `/K` dans la source.

- C'est un fichier fabriqué : 0 cas sur 600 000 contenus avec images aléatoires et 0 dans le corpus. Mais cela contredit la décision 3 et l'en-tête de `content.rs`.
- Reproduction : `out/ii-EI-puis-commentaire.pdf`, `ii-paren-refermee.pdf`, `ii-1octet-EI.pdf`, `ii-flate.pdf`.
- Piste : sans filtre, comparer la fin trouvée à la taille calculée. Sinon, dire « non certain » si un autre `EI` possible se trouve dans la chaîne ou le commentaire qui suit.

Test à ajouter dans `content.rs`, `what_cannot_be_followed_is_said` : les contenus `%` et `(…)` ci-dessus.

### D5. Une image dont `/Subtype` est une référence perd son espace de couleur. **À corriger, mineur**

`super::is_named` ne suit pas les références : l'image est lue comme un formulaire, et le `/ColorSpace /C` qu'elle nomme est retiré de la page. Rendu différent, sans avertissement (`out/image-indirect-subtype.pdf`).

Test : ajouter une image `/Subtype 11 0 R` à `colour_spaces_used_without_being_written_stay`.

### D6. Des tests qui ne détectent pas la faute. **Backlog, de préférence avec D1**

Mutants posés dans une copie (`sondes/mutants.py`, `mutants.log`, `mutants2.log`), lancés avec `--lib`, `partial` et `partial_resources` (plus `ops` pour les quatre premiers). 8 sont détectés, 11 survivent :

| Mutant qui survit | Test manquant |
|---|---|
| M5 : `/SMask /G` jamais lu | groupe sans `/Resources` qui dessine un nom de la page |
| M8 : `/ColorSpace` d'un `sh` | dégradé nommant un espace de la page |
| M9, M19 : `/Group /CS` | groupe d'une page et d'un formulaire |
| M10 : police posée par `gs` | police de type 3 par `/ExtGState /Font` |
| M11 : fin ambiguë acceptée | les cas de test actuels ont un second `EI` qui masque la faute ; voir D4 |
| M12 : apparence cherchée dans `/DR` | apparence sans `/Resources`, nom dans `/DR` seul |
| M13 : pages au-dessus non nommées | formulaire illisible ayant sa réserve : la page est dans `unread` |
| M14, M15, M17 | `/ExtGState` d'un motif, `/RO`, police de type 3 écrite en ligne |

M5 est confirmé : le binaire muté perd bien le dessin (`smask-res-sans`), alors que `patterns_glyphs_and_masks_keep_what_they_draw_with` reste vert.

### D7. Annotations hors de la page gardée. **Backlog**

Une annotation atteinte seulement par `/IRT`, `/Popup` ou une action `/Hide`, et dont l'apparence a la réserve commune, la ramène entière, sans avertissement (`out/irt-hors-Annots.pdf`, `popup-hors-Annots.pdf`, `action-Hide.pdf`). C'est proche de l'entrée existante sur `/Hide`. À ajouter à la nouvelle entrée « contenus que la réduction ne suit pas », avec `/Alternates` et `/PieceInfo`, que j'ai vérifiés comme annoncés.

## 4. Ce que je n'ai pas pu vérifier

- **La fenêtre, WebView2, Windows** : session Linux. Rien n'a changé dans `app/`, mais elle profite du noyau et peut donc subir D3.
- **Un autre lecteur que PDFium** (Acrobat, pdf.js, Aperçu). `pdftoppm` est installé, je ne l'ai pas utilisé.
- **La cible de fuzz sous libFuzzer** : `cargo-fuzz` n'est pas installé. Mon harnais reprend son invariant.
- **De vrais fichiers de scanner ou d'imprimante** à réserve commune : le corpus public en contient peu.

**Effet de bord hors du dépôt** : ma commande `cargo +nightly fuzz --version` a installé la chaîne Rust `nightly` dans `~/.rustup`. Je l'ai désinstallée ; seule `stable` reste, comme avant.

## Second tour

**Résumé.** D1 à D5 et D7 sont fermés dans leurs reproductions. Pour D4, une variante reste ouverte (N4). D6 est fermé à 10 mutants sur 11.
L'attaque du code des corrections donne **1 défaut bloquant** (N1), **4 à corriger** (N2 à N5) et **1 pour le backlog** (N6).
N1, N2 et N3 changent le dessin d'une page gardée **sans avertissement**, alors que `main` rend la page à l'identique.
Sur le corpus, aucune différence : 880 fichiers à annotations, formulaires, `/DR`, type 3 ou masques, 1 131 pages comparées, toutes identiques à `main`.
L'arbre de travail est inchangé (statut et sha256 avant et après).

Les chemins relatifs partent de `/home/user/4youpdf/target/agents/copie-partielle-ressources/`. Le binaire testé est à jour : aucun fichier de `crates/`, `Cargo.toml` ou `Cargo.lock` n'est plus récent. Dans une copie, `--lib`, `partial` et `partial_resources` sont verts (146, 45 et 26 tests).

### Défauts du premier tour

| Défaut | Rejeu | Verdict |
|---|---|---|
| D1 | `s1.py`, `s2.py`, `s3.py`, `s12.py` : rendu identique, page nommée | **fermé**, mais voir N1 (cause voisine) |
| D2 | `s5.py` : aucune fuite, rendu identique | **fermé**, mais la correction crée N2 et N5 |
| D3 | 40 000 pages × 200 000 noms : 1,23 s au lieu de 17,8 s (`main` : 0,75 s). 1 500 formulaires croisés : 1,0 s et 371 Mo au lieu de 11,4 s et 1 Go, avec repli annoncé | **fermé** |
| D4 | les 4 reproductions passent en repli annoncé | **fermé pour ces cas**, variante ouverte : N4 |
| D5 | `s4.py` : rendu identique | **fermé** |
| D6 | 10 mutants sur 11 détectés ; M13 survit | **presque fermé**, voir « Mutants » |
| D7 | `/IRT`, `/Popup`, `/Hide` : plus de fuite | **fermé** |

`/StmOwn`, `/MCR /Stm`, `/OBJR` et `/Alternates` gardent encore un formulaire qu'ils nomment **directement**, sans avertissement (`s3.py`, `s4.py`). Ce n'est plus la liste commune qui revient. Le diff du backlog ne les cite pas.

### Nouveaux défauts

Reproductions : `sondes/s13.py`, `s15.py`, `s16.py`. Fichiers dans `out/`. Tests à ajouter dans `crates/fyp-core/tests/partial_resources.rs`, sauf mention contraire.

#### N1. Un nom trouvé à un niveau intermédiaire fait retirer celui de la page. **Bloquant**

La page dessine `/F`. `/F` a sa liste, avec un `/K`. Il dessine `/G`, dont la liste est vide ou partielle et qui emploie `/K`. `Reading::answer` trouve `/K` dans la liste de `/F` et s'arrête. Or PDFium prend celui de la **page**, qui a été retiré : le dessin est perdu.

- Même perte pour le groupe d'un `/SMask` posé dans un formulaire, même **sans** `/Resources`. C'est la forme ancienne, pour laquelle la norme (de mémoire, 8.10) désigne la page.
- Fichiers : `B-forme-imbriquee-partielle.pdf`, `B-forme-imbriquee-vide.pdf`, `B-smask-dans-forme-{sans,vide,partielle}.pdf`.
- Je le classe comme D1 : perte silencieuse sur un fichier fabriqué, 0 cas dans le corpus.
- Piste, essayée dans `copie3` : continuer vers le haut quand le nom est trouvé ailleurs que chez le demandeur (`request.asked_by != at`). Les tests restent verts.
- Cette piste laisse un cas, 16 documents sur 3 110 : une image dont `/ColorSpace` est un nom, que PDFium cherche aussi dans la page. Il faut garder ce nom à tous les niveaux.
- Remonter **toujours** ne laisse aucune différence, mais garderait un homonyme venu d'une autre page.
- Test : `a_name_missing_from_a_nested_form_stays_in_every_list_above`, pour un formulaire et un `/SMask /G`, avec `/K` aux deux niveaux ; `KEEP` porté par celui de la page.

#### N2. Une ressource qui s'appelle `/DR` ou `/Resources` est effacée. **À corriger** (régression des corrections)

`<< /Shading << /DR 12 0 R >> >>` et le contenu `/DR sh` : le dégradé disparaît. Même chose pour un motif de type 2 et un état graphique avec `/Font`.

- Cause : `lift` et la boucle de retrait de `reduce` regardent la clé, puis `is_list`. Un dégradé a `/ColorSpace`, un motif a `/Shading`, un état a `/Font` : ils passent pour des listes. La sous-liste `/Shading` est prise pour un porteur, et l'entrée est retirée.
- Fichiers : `A-shading-nomme-DR.pdf`, `A-motif2-nomme-Resources.pdf`, `A-gs-nomme-DR.pdf` ; formes directes et indirectes touchées.
- Aucun fichier du corpus n'emploie ces noms dans `/Shading`, `/Pattern`, `/ExtGState` ou `/Font`.
- Piste : ne jamais traiter comme porteur une sous-liste d'une liste de ressources.
- Test : `a_resource_named_like_a_list_stays`, trois sortes × deux noms, direct et par référence.

#### N3. Une catégorie vidée fait apparaître un dessin absent de la source. **À corriger**

`/F` a `/Resources << /XObject << /Z 13 0 R >> >>` et écrit `/K Do`, que seule la page connaît. PDFium ne remonte à la page que si la liste propre n'a **pas** la catégorie : la source ne dessine rien. `reduced` retire `/XObject` devenu vide, et la copie dessine `/K`.

- Fichiers : `H-categorie-retiree.pdf`, `MIN6.pdf`, `MIN7.pdf`, `MIN1000000.pdf`, `MIN1000002.pdf`. Il faut un contenu qui nomme une ressource manquante, donc un fichier abîmé.
- Mesure : `s16.py` fabrique des documents au hasard à listes partielles. **1 761 sur 10 547 (17 %) ont un rendu différent de `main`, sans avertissement**, N1 et N3 confondus. La copie qui remonte toujours (N1) et garde la catégorie vide donne **0 différence sur 1 489**.
- Correction : écrire `/XObject << >>` au lieu d'ôter la clé (branche `if !stay.is_empty()`).
- Test : `a_category_that_loses_all_its_entries_stays_empty`.

#### N4. Variante de D4 : une fausse seconde image cache la vraie fin. **À corriger, mineur**

`BI /W 40 /H 1 /BPC 8 /CS /G ID ab EI BI /W 1 /F /A85 ID` (complété à 40 octets de données), puis ` EI /K Do ~> EI`. `/K` est perdu et `certain` vaut `true`. Même chose avec `/AHx` et `>`.

- Cause : `inline_image` remet `other_end` à `None` avant de sauter les données de la seconde image.
- Fichiers : `D-second-BI-A85.pdf`, `D-second-BI-AHx.pdf`.
- Piste : dire `Lost` si l'ancien `other_end` tombe dans les données sautées sans être la fin trouvée.
- Test : ces deux contenus dans `what_cannot_be_followed_is_said` (`content.rs`).

#### N5. Le `/DR` d'un champ peut rester entier sans que rien ne soit dit. **À corriger**

Un widget porte `/DR 5 0 R` (la liste commune) et un `/DA` abîmé, `(/H 9 Tf \()`. Sa liste reste entière, avec le dessin de la page 2, et `fyp` ne dit rien. La page elle-même est normale.

- Même silence quand l'apparence est illisible et que la page a `/Resources << >>`, avec `/DR` sur le widget ou sur son parent.
- Cause : dans `pages_left_whole`, ces porteurs n'ont pas de `above` ; seul le `/DR` d'AcroForm a une règle à part. Cela contredit la décision 4.
- Fichiers : `C4-DA-abimee-DR-widget.pdf`, `C2-DR-widget-look-ambigu.pdf`, `C3-DR-parent-look-ambigu.pdf`.
- Piste : dans `field`, noter la page dans le `above` de chaque liste `/DR`, sans y chercher de noms.
- Test : `the_list_of_a_field_that_stays_whole_is_said`, avec `unread == [(0, 0)]`.

#### N6. Structures tordues que PDFium lit et que la réduction ne suit pas. **Backlog**

- `/AcroForm` qui mène à une référence de référence : `own_object` rend `None`, le `/DR` est retiré, la police du champ est perdue (`E-acroform-ref-de-ref.pdf`).
- `/XObject` dont la valeur est un flux : `/K` perdu (`E-xobject-flux.pdf`).

Les deux rendent autrement que `main`, sans avertissement.

### Coût des nouveaux parcours

| Cas (`s14.py`) | `main` | Session |
|---|---|---|
| 200 000 annotations en place avec `/DR` | 1,56 s, 742 Mo | 2,98 s, 1 147 Mo |
| 1 500 champs empilés avec `/DR`, 200 widgets | 0,02 s | 0,28 s, repli annoncé |
| Police de type 3 en place, 4 000 pages × 1 000 glyphes | 0,04 s | 0,45 s, repli de **toutes** les pages |
| Formulaire à 1 000 noms manquants, 2 000 pages | 0,02 s | 0,09 s, repli de toutes les pages |
| 1 million d'images en ligne | 0,01 s | 0,32 s |

Rien de quadratique ne ressort. Une police de type 3 écrite en place est relue à chaque page, car elle n'a pas de numéro : la mettre à part comme les autres éviterait ce repli. C'est du backlog.

### Mutants (`sondes/mutants3.py`, `mut3.0.log`, `mut3.1.log`)

Détectés : M5, M8, M9, M10, M11, M12, M14, M15, M17, M19. **Survit : M13.** Il faudrait une page à liste vide, dont l'apparence illisible a sa propre liste non vide.

J'ai ajouté 16 mutants sur le code nouveau : 12 détectés, 4 survivent.

| Mutant qui survit | Test à ajouter |
|---|---|
| N7 : `drawn_by` ne transmet plus les noms manquants. **Le plus important** : la seconde page perdrait son dessin | deux pages gardées à listes différentes, dessinant le même formulaire sans `/Resources` |
| N6 : `/Resources` d'un glyphe ignoré | le test actuel donne au glyphe la liste de la page ; lui en donner une à lui, seule à avoir le nom |
| N15 : `/DR` d'AcroForm resté entier, pages non nommées | `/DA` d'AcroForm abîmé, `unread` contient toutes les pages |
| N13 : débit de `drawn_by` | facultatif, `ask` débite déjà |

(Les numéros N de ce tableau sont ceux du script, pas ceux des défauts.)

### Ce que je n'ai pas pu vérifier

- **`clippy`, `wasm32-wasip1`, `fyp-cli`, `fyp-host` et la cible de fuzz** : non relancés à ce tour.
- **Un autre lecteur que PDFium.** N1 et N3 reposent sur sa façon de chercher un nom ; d'autres lecteurs peuvent faire autrement.
- **La fenêtre et Windows** : session Linux.
- **La fréquence réelle de N1 à N5** : le corpus public n'en montre aucun effet visible, mais il contient peu de fichiers de scanner ou d'imprimante.
- **Très gros documents ordinaires** (300 000 annotations, 10 000 à 20 000 pages) : le premier essai a été coupé à 60 s pendant la fabrication du fichier par ma sonde, le second n'a pas été lancé. Aucun des deux n'a mesuré `fyp`.
