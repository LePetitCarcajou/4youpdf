# Rapport — session securite-bombes-fenetre : le découpage et la fusion de la fenêtre ont leur plafond de mémoire

Session menée sur le PC de Martin le 24 décembre 2026, sur la branche
`claude/securite-bombes-fenetre`. Seul `app/src/session.rs` change dans le
code ; le noyau et la CLI ne bougent pas.

## 1. État des lieux et choix retenus

Le brief correspondait au code : `Session::split_with` gardait toutes les
parties en mémoire sans plafond commun, et `merge_with` gardait les flux
décodés de chaque fichier compté. Aucun arrêt.

- **Découpage** : la logique de `Parts` (CLI) est reprise dans
  `Session::split_within`, sans structure à part : plafond total
  `most_split_bytes` (8 fois le fichier par partie, plus 2 Gio), refus avant
  toute écriture, seules les premières parties tenant dans `KEPT_PARTS`
  (1 Gio) gardées, document rouvert pour reconstruire les autres.
- **Une partie reconstruite est relue comme la première fois** (`rebuilt`),
  comme la CLI le fait par `check_result` ; si elle ne se relit plus, le
  découpage s'arrête là et le message compte les parties écrites. Ajouté au
  premier tour de correction (testeur B1, relecteur 2).
- **Fusion** : `release_decoded` après le comptage de chaque fichier
  (`open_source`) et après l'ouverture du document, comme
  `fyp merge --pages`.

Question laissée par le brief : les plafonds sont réglables dans les tests
par une fonction privée, `split_within(…, keep, most)` ; `Session::split`
et `split_with` gardent leur signature.

## 2. Commandes et permissions

Aucune commande ni permission nouvelle ou modifiée.

## 3. Fichiers modifiés

| Fichier | Ce qui change |
|---|---|
| `app/src/session.rs` | `split_within`, `rebuilt`, `halted`, `KEPT_PARTS`, `most_split_bytes` ; `release_decoded` dans la fusion ; trois tests. |
| `app/README.md` | Le refus des parties trop lourdes, la reconstruction, la cause nouvelle d'un arrêt au milieu. |
| `SECURITY.md` | La fenêtre n'a plus de chemin sans plafond pour la fusion et le découpage. |
| `docs/architecture.md` | La fenêtre suit la CLI ; paragraphe recoupé. |
| `docs/backlog-technique.md` | Une entrée fermée, une ajoutée. |
| `docs/sessions/securite-bombes-fenetre*.md` | Brief, tests, relecture, rapport, bilan. |

Hors de mon fait : rien.

## 4. Découpage en commits proposé

1. `fix(app): cap the memory of a cut and of a merge in the window` :
   `app/src/session.rs`, `app/README.md`, `SECURITY.md`,
   `docs/architecture.md`, `docs/backlog-technique.md`. Pourquoi : un
   fichier piégé de quelques kilo-octets faisait monter la fenêtre à 8 Gio.
2. `docs: record session securite-bombes-fenetre` : les fichiers de
   `docs/sessions/`.

## 5. Lignes ajoutées aux backlogs

Fermée : « Dans la fenêtre, un découpage et une fusion d'un fichier piégé
peuvent encore épuiser la mémoire ».

Ajoutée : « Un petit fichier piégé peut remplir le disque par un découpage
page à page » (relecteur, testeur B3).

## 6. Testeur et relecteur

Un tour chacun. **Ni l'un ni l'autre n'a relu les corrections** : elles ne
sont vérifiées que par les tests et les scripts du § 7.

| Défaut | Correction | Test ajouté |
|---|---|---|
| Testeur B1, relecteur 2 et 3 : partie reconstruite non relue, chemin non testé | `rebuilt` relit la partie | `a_part_built_again_is_checked_like_the_first_time` |
| Testeur B2 : borne exacte et unité du message non testées (M3, M6) | tests seuls | `a_cut_too_heavy_…` vérifie la borne exacte et « 0 Mio » |
| Relecteur 1 et 4 : documentation (« seul le disque », refus absent du README) | commentaire et `app/README.md` | sans objet |
| Relecteur 5, testeur B3 : remplissage du disque sans entrée | backlog | sans objet |
| Relecteur 6, testeur B3 : lignes trop longues | recoupées | sans objet |
| Relecteur 7 : phrase ambiguë de `SECURITY.md` | reformulée | sans objet |

Reste ouvert : M4 et M5 (les `release_decoded` et la réouverture) ne se
voient pas hors du noyau ; la mesure du testeur en tient lieu (fusion :
2,9 Gio avant, 295 Mio après). Remarque du relecteur : l'entrée « `app/README.md`
dit que la ligne de commande découpe par `ops::split` » reste au backlog,
hors du brief.

## 7. Ce qu'un script a déjà prouvé

- `cargo test -p fyp-app` (47 + 52 + 14), `cargo clippy -p fyp-app
  --all-targets -- -D warnings`, `cargo fmt -p fyp-app`, `python
  tools/build_ui.py` : verts.
- `tools/ui_smoke/extract_split.py` : 31/31 ; `merge_pages.py` : 41/41
  (une fois sur trois, l'échec connu du clic droit synthétique, déjà au
  backlog).
- Testeur, dans la vraie fenêtre : découpage page à page d'un fichier de
  23 Ko à 2 000 pages refusé sans rien écrire (pic 1,07 Gio, contre 8 Gio
  et 4 Go écrits avant) ; 300 parties dont 44 reconstruites, identiques
  octet pour octet à `fyp split` ; fusion ×14 d'un fichier dense à 295 Mio
  au lieu de 2,9 Gio.

## 8. Checklist manuelle

Aucune.
