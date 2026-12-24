# Rapport — session securite-bombes-2 : signets, liens, fusion et découpage ont leur plafond de mémoire

Session menée dans le cloud le 24 décembre 2026, sur la branche
`claude/project-thread-lep9jw`. Martin a demandé la session (« oui vas y »)
sans valider les décisions du brief une à une : elles prolongent celles de
`securite-bombes`, et il les relit dans la pull request. `app/`, `fyp-host`
et `fyp-plugin-api` n'ont aucun changement.

## 1. État des lieux et choix retenus

Les cinq entrées du backlog se reproduisent : un fichier de quelques Ko
faisait avorter `fyp outline`, `fyp links`, `fyp merge` et `fyp split` sous
5,5 Gio. Ce qui les ferme :

- **Un seul budget par opération.** Signets, liens et fusion débitent ce
  qu'ils gardent (titres, adresses, noms d'action, destinations, champs,
  pages, numéros attribués) sur `Document::expansion_cap`. Au-delà, une
  erreur nomme la limite.
- **Une fusion copie ses documents l'un après l'autre**, et les caches de
  ceux qui attendent tiennent ensemble dans 512 Mio.
- **Un objet compressé ne pèse pas plus de 256 Mio une fois lu.** Les
  opérations en tiennent plusieurs copies, que le budget ne voit pas.

| Question laissée par le brief | Réponse |
|---|---|
| Plafond des parties d'un découpage | Dans `ops::split`, qui rend tout en mémoire : 2 Gio de plus que `expansion_cap`. `fyp split` ne s'en sert plus : il garde 1 Gio de parties au plus, reconstruit les autres au moment de les écrire, et refuse d'avance un total de plus de 8 fois la source par partie, plus 2 Gio. |
| Ce que `fyp-core` ne ferme pas dans la fenêtre | Le découpage en très nombreuses parties et la fusion d'un grand nombre de fichiers : au backlog, pour une session sur le PC. `SECURITY.md` le dit. |

**Ajouté au brief en cours de route** : la décision 5 et les crates
autorisés couvrent maintenant l'écriture des parties par `fyp-cli`. Le
testeur a montré qu'un document sain de 500 pages partageant 8 Mo de
ressources, découpé avant la session, était refusé par mon premier plafond
(D6). Il passe de nouveau, avec 1 Gio au lieu de 4.

**Changements de comportement** :

- Une fusion de plusieurs documents numérote ses objets dans un autre ordre.
  Le document est équivalent. Un seul fichier du corpus change de taille :
  la fusion d'`issue6961.pdf` pèse 49 Ko de plus (4,34 Mo), pour les mêmes
  1 855 objets. La décision 6 est donc tenue à la numérotation près.
- Une limite atteinte en lisant un signet ou un lien est une erreur. Avant,
  l'élément disparaissait de la liste.
- Un objet compressé de plus de 256 Mio une fois lu est refusé partout, y
  compris par `rewrite`. Aucun fichier du corpus n'en a.
- `Document::release_decoded` est une fonction publique nouvelle.

**Ce qui reste possible** : un fichier de quelques Mo fait pour cela peut
remplir le disque par `fyp split --every 1` (environ 11 Go pour 5 Mo,
testeur T2-4). Un plafond plus bas refuserait des documents sains.
`docs/architecture.md` le dit.

## 2. Commandes et permissions

Aucune nouvelle ni modifiée.

## 3. Fichiers modifiés

| Fichier | Ce qui change |
|---|---|
| `crates/fyp-core/src/navigation.rs` | Budget commun ; une limite est une erreur, plus un élément perdu. |
| `crates/fyp-core/src/ops.rs` | Budget de la fusion, copie document par document, parties d'un découpage plafonnées ; tests. |
| `crates/fyp-core/src/document.rs` | `expansion_cap` de plusieurs documents, `release_decoded`, poids d'un objet compressé ; tests. |
| `crates/fyp-core/src/writer.rs` | L'écriture d'une fusion suit le plafond de la fusion. |
| `crates/fyp-cli/src/main.rs` | `merge --pages` rend les flux décodés ; `split` écrit ses parties une à une ; deux tests. |
| `SECURITY.md`, `docs/architecture.md` | Ce qui est garanti, les plafonds. |
| `docs/backlog-technique.md`, `docs/feuille-de-route.md` | Voir § 5 ; ligne de la session. |
| `docs/sessions/securite-bombes-2*.md` | Brief, tests, relecture, rapport, bilan. |

Hors de mon fait : rien. `CHANGELOG.md` n'est pas touché : la section 0.5.1
de `main` décrit déjà les plafonds de la pull request 17, et les lignes de
celle-ci s'y ajouteront à la version qui la contiendra.

## 4. Découpage en commits

1. `fix(core): cap the memory of bookmarks, links, merges and splits` —
   `crates/fyp-core`, `crates/fyp-cli`, `SECURITY.md`,
   `docs/architecture.md`.
   Pourquoi : un fichier de quelques Ko arrêtait encore le programme par ces
   chemins. Ils partagent le même budget, d'où un seul commit.
2. `docs: record session securite-bombes-2` — `docs/sessions`,
   `docs/backlog-technique.md`, `docs/feuille-de-route.md`.
   Pourquoi : garder les décisions, les essais et ce qui reste à faire.
3. `docs: add the spoken summary of session securite-bombes-2`.

## 5. Backlog technique

Fermées, cinq : adresse de lien qui triple en mémoire ; arbres de noms et
champs d'une fusion ; un cache par document fusionné ; titres de signets et
destinations nommées ; `ops::split`.

Ajoutées, quatre, datées du 24 décembre 2026 : « Dans la fenêtre, un
découpage et une fusion d'un fichier piégé peuvent encore épuiser la
mémoire » ; « Fusionner des dizaines de fois un même vrai fichier dense peut
encore épuiser la mémoire » ; « Compiler une copie du dépôt dans le même
dossier cible laisse un binaire de test périmé » ; « `app/README.md` dit que
la ligne de commande découpe par `ops::split` ».

## 6. Testeur et relecteur

Deux tours chacun, le maximum, textes enregistrés tels quels. **Ni l'un ni
l'autre n'a relu les corrections du second tour** (T2-1 à T2-3, facteur du
découpage) : elles ne sont vérifiées que par les tests et les scripts du § 7.

| Défaut | Correction | Test |
|---|---|---|
| D1 : le nom d'une action n'est pas compté | débité | `bookmarks_and_links_sharing_a_long_action_name_…` |
| D2, T2-2 : copies de travail d'un objet énorme | 256 Mio au plus, quelle que soit la taille du fichier | `a_compressed_object_that_weighs_too_much_once_read_is_an_error` |
| D3 : place libre des parties | rendue | `the_parts_of_a_split_keep_no_spare_room` |
| D4 : champs, noms et numéros sans test | tests seuls | `heavy_form_fields_of_a_later_document_…`, `a_name_tree_of_heavy_values_…`, `a_number_given_out_is_spent_once_…` |
| D5 : binaire de test périmé | dossier cible nettoyé ; backlog | sans objet |
| D6 : document sain refusé au découpage | parties écrites une à une | `a_split_is_the_same_whether_its_parts_are_kept_or_built_again` |
| D7 : cache du dernier document | tous les autres sont réduits | `a_source_read_alone_shrinks_the_caches_of_all_the_others` |
| Relecteur, bloquant : « aucun signet » au lieu d'une erreur ; T2-3 | la limite est rendue partout | `what_a_limit_keeps_from_being_read_is_not_left_out_of_a_list` (22 endroits) |
| Relecteur 1, T2-1 : découpage arrêté à mi-écriture | document rouvert, et seules les premières parties sont gardées | `the_parts_kept_are_the_first_ones` |
| Relecteur, tour 2 : plafond sur disque trop serré pour un PDF balisé, et non documenté | facteur 2 porté à 8, documenté | aucun |

Restent sans test : l'appel de `release_decoded` dans `merge --pages` et la
réouverture avant la seconde passe de `split` (vérifiés par les scripts du
§ 7, pas par `cargo test`), l'appel de `source_alone` dans `drain`, le
plafond passé par `split`. D8 est au backlog.

## 7. Ce qu'un script a déjà prouvé

**Le corpus, 4 711 fichiers**, binaire d'avant contre binaire final :
`info`, `outline`, `links`, `rewrite`, `split --every 7`, `pages extract`,
`rotate` et `delete` donnent les mêmes octets et les mêmes messages. `merge`
donne les mêmes signets et les mêmes liens ; seule la taille
d'`issue6961.pdf` change (§ 1). Le testeur a aussi comparé objet par objet
45 fusions de vrais documents, avant les corrections : équivalentes.

**Les fichiers piégés**, mémoire plafonnée à 5,5 Gio :

| Fichier | Avant | Après |
|---|---|---|
| 2 000 signets au même titre énorme | avorté | erreur, 298 Mio |
| 2 000 signets ou liens à la même adresse | tué à 60 s, 3,8 Gio | erreur, 235 Mio |
| 2 000 signets ou liens à la même action | avorté | erreur, 298 Mio |
| Arbre de noms énorme, signets | avorté | erreur, 874 Mio |
| Fusion de 20 fichiers à page lourde | avorté | erreur, 294 Mio |
| Fusion de 14 fichiers à cache plein | 5,5 Gio | écrit, 517 Mio |
| Une page reprise 3 000 fois | avorté | erreur, 581 Mio |
| Découpage, chaîne partagée par 2 000 pages | avorté | erreur, 1 Gio, rien d'écrit |
| Découpage dont le cache tourne (T2-1) | non mesuré | 84 parties écrites, 1,7 Gio |

Au vert aussi : tests et `clippy` de `fyp-core` et `fyp-cli`, compilation
pour `wasm32-wasip1`. `Cargo.lock` ne change pas. `fyp-app` n'est pas testé
ici : la CI s'en charge.

## 8. Checklist manuelle

Aucune.
