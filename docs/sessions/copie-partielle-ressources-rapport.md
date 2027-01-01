# Session copie-partielle-ressources — rapport

Une page extraite n'emporte plus les images, les polices ni les dessins que
seules les autres pages employaient. Menée dans le cloud le 28 décembre 2026,
sur la branche `claude/project-thread-wozdv1`, à partir de `main` après la
pull request #42 (avertissement PDF signé).

## 1. État des lieux et choix retenus

**L'arrêt en phase 1 n'a pas eu lieu.** Le brief demandait à Martin de
valider sept décisions après la mesure. La consigne transmise pour la nuit
était de continuer si tout pouvait se changer ensuite : c'est le cas, rien
n'était fusionné. Martin a validé la principale le 1er janvier 2027 : dans le
doute, on garde tout et on prévient. La pull request est le moment de revenir
sur les autres.

**Mesure de phase 1**, sur les 4 504 fichiers publics de pdf.js, qpdf et
veraPDF, dont 355 ont plusieurs pages et se lisent :

| Constat | Fichiers |
|---|---|
| L'extraction de la page 1 emportait une ressource inutile | 33 |
| Dont une image ou un dessin | 11 |
| Une page a un contenu en LZW | 0 |

Les sept décisions du brief sont suivies telles quelles. L'argument :

- **Lire, jamais réécrire.** Le noyau apprend à lire le contenu d'une page
  pour savoir ce qu'elle nomme. Le contenu lui-même ne change pas d'un octet.
- **Dans le doute, on garde et on le dit.** Un contenu non lu jusqu'au bout
  laisse entière la liste de la page, et `fyp` nomme la page.
- **Une copie complète reste identique**, octet pour octet : elle ne passe
  pas par ce code.

Les questions que le brief laissait, et celles rencontrées :

| Question | Choix |
|---|---|
| Où ranger le lecteur | `fyp_core::content`, module public avec une seule fonction, `uses`. Public pour la cible de fuzz ; il resservira au texte, sans avoir été élargi pour lui. |
| Réduire aussi la liste d'un dessin gardé | Oui : sinon il ramène la liste commune entière. De même pour les motifs, les polices de type 3 et les champs de formulaire. |
| Lire le LZW | Non, aucun fichier mesuré n'en dépend. Ligne au backlog. |
| Libellé de `fyp` | « non repris   6 ressources (images, polices, dessins) qu'aucune page gardée n'emploie » et « attention    la page 2 n'a pas pu être lue en entier : elle garde toutes les ressources… » |
| Un nom trouvé à plusieurs niveaux | On garde partout : les lecteurs PDF ne cherchent pas tous au même endroit. |
| Une liste qu'aucune page gardée ne dessine (note attachée à une autre, données privées d'un logiciel) | Elle est retirée, car elle ramènerait la liste commune. |
| Fusion d'une partie d'un fichier avec un fichier entier | Les pages du fichier entier sont réduites aussi : le résultat est une copie partielle. |

**Ce qui bouge dans `fyp-core`** : deux fichiers nouveaux, `content.rs` et
`ops/partial/resources.rs`, et des ajouts à `filters.rs`, `ops.rs` et
`ops/partial.rs`. Rien n'est retiré. `Leftovers` gagne deux champs publics,
`resources` et `unread` : un programme extérieur qui construirait cette
structure à la main devrait être adapté ; aucun crate du dépôt hors des tests
de `fyp-cli` ne le fait.

**Limite de la fenêtre** : elle profite de la correction, mais ne dit pas
encore quand une page n'a pas pu être lue. C'est au backlog de l'interface.

## 2. Commandes et permissions

Aucune commande ni permission nouvelle.

## 3. Fichiers modifiés

| Fichier | Quoi |
|---|---|
| `crates/fyp-core/src/content.rs` | Nouveau : quelles ressources un contenu nomme, et si la lecture est sûre. |
| `crates/fyp-core/src/ops/partial/resources.rs` | Nouveau : la réduction. |
| `crates/fyp-core/src/filters.rs` | Un décodage qui refuse des données coupées. |
| `crates/fyp-core/src/ops.rs`, `ops/partial.rs`, `lib.rs` | Appel de la réduction, compte rendu. |
| `crates/fyp-core/tests/partial_resources.rs` | Nouveau : 32 tests, une forme par test. |
| `crates/fyp-core/tests/partial.rs`, `ops.rs`, `common/mod.rs` | Fixture, critère de fin, outils communs. |
| `tests/fixtures/shared-resources.pdf`, `README.md` | Nouveau : trois pages, une liste commune. |
| `crates/fyp-cli/src/main.rs`, `tests/write.rs` | Les deux lignes dites à l'utilisateur. |
| `fuzz/`, `.github/workflows/fuzz.yml` | Cible `content`, lancée chaque nuit. |
| `SECURITY.md`, `CHANGELOG.md`, `docs/` | À jour. |

Hors de mon fait : rien.

## 4. Découpage en commits

1. `feat(core): read which resources a content stream names` : `content.rs`,
   `lib.rs`, la cible de fuzz. **Pourquoi** : le lecteur se relit et se teste
   seul, et il resservira au texte.
2. `fix(core): keep in a partial copy only the resources its pages use` : le
   reste du noyau, ses tests, la fixture, et `fyp`. **Pourquoi** : le compte
   rendu gagne deux champs, que les tests de `fyp` construisent ; séparés,
   l'un des deux commits ne compilerait pas ses tests.
3. `docs: record what a partial copy keeps of shared resources` :
   documentation, backlogs, comptes rendus. **Pourquoi** : ce que le dépôt
   promet doit suivre ce que fait le code.

## 5. Backlogs

Fermées dans `docs/backlog-technique.md` : « Une copie partielle garde ce
qu'une page gardée partage avec une page laissée » ; « `fyp` se tait quand des
ressources partagées restent ». Réduite : « Aucun test de copie partielle sur
un object stream ». Complétée : « `Leftovers` n'est pas `#[non_exhaustive]` ».

Ajoutées dans `docs/backlog-technique.md` :

- « Le noyau ne décode pas `LZWDecode` » ;
- « Copie partielle : ce que la réduction des ressources ne suit pas » ;
- « Copie partielle : une police de type 3 écrite en place est relue pour
  chaque page » ;
- « `fyp` dit qu'une page « garde toutes les ressources » quand seul un champ
  les garde ».

Ajoutée dans `docs/backlog-ui.md` : « Avertir dans la fenêtre qu'une page
extraite garde peut-être une image d'une autre ».

## 6. Testeur et relecteur

Deux tours de testeur, une relecture. Les numéros sont ceux de
`copie-partielle-ressources-tests.md` ; les défauts viennent de fichiers
fabriqués, aucun ne s'est vu sur le corpus.

| Défaut | Correction | Test |
|---|---|---|
| D1, bloquant : un dessin illisible faisait perdre des dessins à la page | On garde aussi les listes au-dessus | `an_unreadable_form_with_an_incomplete_list_keeps_the_one_above` |
| D2 : listes des champs et des glyphes oubliées | Réduites comme les autres | `the_resources_of_a_field_or_a_widget_do_not_bring_the_shared_list_back`, `a_glyph_keeps_what_it_draws_of_its_own_list` |
| D3 : temps quadratique, 17,8 s | 1,2 s | `a_form_drawn_by_many_pages_costs_its_size` |
| D4 et N4 : fin d'image en ligne mal devinée | Lecture dite incertaine | `what_cannot_be_followed_is_said` |
| D5 : type d'image donné par référence | Référence suivie | `colour_spaces_used_without_being_written_stay` |
| D6 : tests trop faibles | Tests ajoutés | plusieurs, dans `partial_resources.rs` |
| D7 : notes hors de la page | Leur liste est retirée | `what_no_page_draws_does_not_bring_the_shared_list_back` |
| N1, bloquant : nom présent à deux niveaux | Gardé aux deux | `a_name_missing_from_a_nested_form_stays_in_every_list_above` |
| N2 : ressource nommée `/DR` ou `/Resources` effacée | Reconnue | `a_resource_named_like_a_list_stays` |
| N3 : catégorie vidée | Reste, vide | `a_category_that_loses_all_its_entries_stays_empty` |
| N5 : liste d'un champ gardée sans le dire | La page est nommée | `the_list_of_a_field_that_stays_whole_is_said` |
| Relecture 1 : limite atteinte sans avertissement | Toutes les pages sont nommées | `a_limit_met_on_a_page_without_a_list_is_said` |
| Relecture 2 : découpage non vérifié | Une ligne « attention » | aucun : la branche demande une limite que `fyp` ne laisse pas régler |
| Relecture 3 : opérateurs collés | Lecture dite incertaine | `what_cannot_be_followed_is_said` |

Reste ouvert : N6, deux structures tordues où une police ou un dessin se perd
sans avertissement (backlog).

**Non relu par un autre** : les retouches qui suivent la relecture (points 1 à
7) n'ont pas été revues par un sous-agent, les deux tours étant faits.
Je les ai vérifiées par les tests et par la comparaison ci-dessous.

## 7. Ce qu'un script a déjà prouvé

Sur le code final, sauf mention contraire :

- Rendu PDFium de chaque page extraite avec `main` d'avant la session, puis
  avec cette version : 1 532 pages de vrais fichiers, 1 531 identiques, la
  dernière que PDFium ne dessine avec aucune des deux. 166 de ces pages
  pèsent moins, 13 sont nommées « attention », toutes de fichiers abîmés.
- Ressources inutiles sur la page 1 : 38 fichiers avant, 2 après. L'un est
  annoncé ; l'autre les garde à raison, des glyphes les emploient.
- 32 464 documents fabriqués au hasard : 4 rendus différents. Dans les
  quatre, donner à chaque dessin sa propre copie de la liste, sans rien en
  retirer, suffit à changer le rendu de PDFium. Ce n'est donc pas une perte.
- Huit fautes volontaires remises dans le code : toutes détectées.
- Tests de `fyp-core` et `fyp-cli`, `clippy`, `fmt`, compilation
  `wasm32-wasip1` et de la cible de fuzz ; chaque commit vérifié seul.
- `tools/check_version.py`. `Cargo.lock` n'a pas changé.

Non lancé ici : la cible de fuzz sous libFuzzer (elle tournera la nuit) et
`cargo test -p fyp-app`, dont le code n'a pas changé (la CI le lance).

## 8. Checklist manuelle

Aucune. La comparaison du rendu, que le brief prévoyait sur le PC, a été faite
dans le cloud avec PDFium, le moteur de la fenêtre.
