# Compte rendu du testeur : securite-bombes-2

**Résumé.** 34 cas, plus 28 fautes injectées dans des copies. 1 défaut bloquant, 4 à corriger, 1 à trancher, 2 pour le backlog.
- **Bloquant** : un fichier de 130 Ko fait encore avorter `fyp outline` et `fyp links`, parce que le nom d'une action n'est pas compté.
- **Vérifications** : tout est vert dans un dossier de compilation neuf. Dans le dépôt, `cargo test -p fyp-core -p fyp-cli` rejoue un binaire périmé (D5).
- **Ordre de copie** : 45 fusions de vrais documents (43 de 40 ou 50 fichiers) donnent des documents équivalents avant et après.

Mes scripts, cités par leur nom, sont dans `/home/user/4youpdf/target/agents/securite-bombes-2/testeur/`. `git status` et `git diff` ont la même empreinte avant et après mon passage.

## 1. Vérifications de base

| Commande | Résultat |
|---|---|
| `cargo test -p fyp-core -p fyp-cli`, dans le dépôt | Vert, mais **faux** : 101 tests unitaires de `fyp-core` au lieu de 131. Aucun test de cette session ne tourne (D5). |
| Même commande, `CARGO_TARGET_DIR` neuf | Vert : 131 tests unitaires, corpus en 133 s, `document` 21, `encryption` 8, `navigation` 15, `ops` 17, `roundtrip` 5 ; `fyp-cli` 20+3+6+2+4 |
| `cargo clippy -p fyp-core`, puis `-p fyp-cli`, `--all-targets -- -D warnings`, dossier neuf | Vert |
| `cargo build -p fyp-core --target wasm32-wasip1`, dossier neuf | Vert |
| `cargo fmt -p fyp-core -p fyp-cli -- --check` | Rien à changer |
| `tools/build_ui.py`, `tools/ui_smoke/` | Non lancés : `app/` ne change pas |

## 2. Cas essayés

`run.py` et `essais.py` plafonnent l'espace d'adressage à 5,5 Gio, sauf mention contraire. La mémoire indiquée est le pic résident.

| Cas | Script | Attendu | Obtenu | Verdict |
|---|---|---|---|---|
| Les 14 essais de la session (titres, adresses, noms, champs, numéros fantômes, découpage, 20 pages lourdes, 14 caches avec et sans `--pages`, page reprise 3000 fois) | `../essais.py` | erreur ou borne | aucun arrêt brutal, pic 2 338 Mio | conforme |
| 2 000 signets, une action `/S /xxx…` de 7 Mio | `gen1.py` | erreur | **SIGABRT**, 5,6 Gio | **D1** |
| 2 000 liens, même action | `gen1.py` | erreur | **SIGABRT**, 5,6 Gio | **D1** |
| Fusion sain + catalogue compressé portant `/Names /Dests` | `gen1.py` | erreur | **SIGABRT** | **D2** |
| Signets : catalogue lourd et signet lourd | `gen3.py` | erreur ou borne | **SIGABRT** | **D2** |
| Signets : même arbre de noms dans le catalogue | `gen1.py` | erreur | erreur, 3 381 Mio | conforme |
| Fusion sain + `/Names` lourd en objet à part | `gen3.py` | erreur | erreur, 4 504 Mio | conforme |
| Fusion sain + formulaire lourd | `gen1.py` | erreur | erreur, 3 646 Mio (avant : acceptée, 4 538 Mio) | conforme |
| Un seul signet à destination lourde | `gen1.py` | borne | lu, 4 504 Mio | conforme, marge mince |
| `/Dests` PDF 1.1 lourd, signets puis liens (2 cas) | `gen2.py` | borne | lu, 4 504 et 4 538 Mio | conforme, marge mince |
| `links` sans lien, catalogue lourd | `gen3.py` | aucun lien | aucun lien, 1 135 Mio | conforme |
| Fusion de 14 fichiers dont l'ouverture remplit le cache : sans `--pages`, avec, puis sans xref (3 cas) | `gen1.py` | borne | 768 Mio (avant : 5 621) | conforme |
| Fusion de 14 fichiers, caches remplis par le formulaire | `gen2.py` | environ 1 Gio | 1 217 Mio | D7 |
| Fusion de 100 formulaires à clé de 7 Mio | `gen3.py` | erreur | erreur, 376 Mio | conforme |
| Fusion de 20 fichiers « signets-action » | `gen3.py` | borne | écrite, 656 Mio | conforme |
| Découpage, chaîne partagée de 2,05 puis 4,05 Mio (2 cas) | `gen1.py` | erreur | erreur (avant : SIGABRT) | conforme |
| Découpage 4,05 Mio, fichier lesté de 5 Mo | `gen2.py` | erreur | **SIGABRT** à 2 858 Mio résidents | **D3** |
| Découpage 7 Mio, même lest | `gen2.py` | erreur | erreur | conforme |
| Découpage d'un document sain, 500 pages, 8 Mo de ressources communes (plafond de 12 Gio) | `gen2.py` | comme avant | **refusé** ; avant : 500 fichiers, 4 024 Mio | **D6** |
| 34 fusions de 40 fichiers du corpus, tirés au hasard | `equiv.py` | documents équivalents | mêmes graphes d'objets, mêmes sorties `outline` et `links` | conforme |
| 10 fusions de 50 fichiers avec `--pages` (`all`, `1`, `1,1`) | `sel.py` | équivalents | équivalents ; un contrôle négatif est bien détecté | conforme |
| `issue6961.pdf`, seul écart de `cmp.log` | `equiv.py` | s'expliquer | même graphe de 1 855 objets : seuls les numéros changent, d'où 49 Ko de plus | conforme |
| Budget consommé par 4 632 fichiers du corpus | `ratio.py` | moins de 128 fois la taille | aucun au-dessus ; maximum 115 fois (`bug1978317.pdf`), le suivant à 42 | conforme |
| `bug1978317.pdf` fusionné 20 fois | `run.py` | écrit | écrit, 5 190 Mio, comme avant | conforme |
| Le même, 26 fois | `run.py` | erreur ou borne | **SIGABRT**, comme avant | D8 |

**Fautes injectées** (`mut.py`, `mut2.py`) : 22 simples et 6 combinées, contre les tests de `fyp-core` (unitaires, `ops`, `navigation`) ou de `fyp-cli`. 7 sont détectées, 21 survivent (D4).

## 3. Défauts

### D1. Bloquant : le nom d'une action n'est pas compté
- **Où** : `navigation.rs`, `Targets::action`, branche `Target::Unsupported(format!("/{}", …))`. Seul `Target::Uri` débite le budget.
- **Reproduction** : objet compressé 91 = `<< /S /xxxx…(7 Mio) >>`, 2 000 signets `<< /Title (a) /A 91 0 R /Next … >>`, puis `fyp outline`. Le fichier pèse 130 Ko (185 Ko pour les liens). Même arrêt avant la session, mais il contredit l'objectif et la phrase ajoutée à `SECURITY.md`.
- **Test** : `document.rs`, `bookmarks_and_links_sharing_a_long_action_name_stop_at_the_expansion_cap`. Appeler `twenty_sharing` avec `/A 5 0 R` et l'objet `<< /S /{x × 1 Mio} >>`, puis `assert_fits_then_capped`, pour `outline` et `links`. Essayé pour `outline` dans une copie : il échoue sur le code actuel.

### D2. À corriger : plusieurs copies d'un même objet lourd vivent ensemble
Un objet compressé de 8 Mio (`<<//>>` répété) pèse environ 1,1 Gio une fois lu. Le budget ne voit que ce qui est gardé, pas ces copies de travail.
- **Fusion** : `merge_named_destinations` et `name_tree_pairs` tiennent ensemble le catalogue, `/Names`, la racine clonée, le nœud résolu et le tableau. Reproduction : `fyp merge sain.pdf cat-noms.pdf`, second fichier de 12 Ko. Pic mesuré sans plafond serré : 5 661 Mio, juste au-dessus des 5 632 du brief.
- **Signets** : `outline` garde le catalogue pendant qu'il lit un signet dont `/A << /S /GoTo /D << /D […] >> >>` est lourd. Pic 5 669 Mio (`cat+signet.pdf`).
- **Gravité** : le dépassement est mince et existait avant. Il porte pourtant sur un cas nommé par le brief, et contredit « quelques gigaoctets au pire ».
- **Piste** : n'extraire du catalogue que l'entrée utile puis le libérer ; déplacer au lieu de cloner.
- **Test** : difficile sans compter la mémoire. Débiter les copies de travail pendant qu'elles vivent le rendrait testable avec `assert_capped`.

### D3. À corriger : le plafond du découpage compte la longueur, pas la mémoire réservée
- **Où** : `split_within` débite `part.len()`, mais garde un `Vec` dont la capacité peut valoir le double. Mesuré : 2 097 152 octets réservés pour 1 101 462 écrits.
- **Reproduction** : `split-4.05-lest5.pdf` (5 Mo), `fyp split --every 1`. Arrêt à 2 858 Mio résidents sous 5,5 Gio d'adressage. Sous Linux, la part inutilisée ne coûte que de l'adressage ; Windows la compterait en mémoire engagée (non vérifié).
- **Correction** : `part.shrink_to_fit()`, ou débiter `part.capacity()`.
- **Test** : `ops.rs`, `the_parts_of_a_split_keep_no_spare_room`, une page portant une chaîne d'un peu plus de 1 Mio, capacité proche de la longueur. Il échoue sur le code actuel.

### D4. À corriger : la famille « champs » n'a pas de test qui la protège
Le critère de fin demande un test par famille, qui aurait échoué avant. `heavy_form_fields_stop_a_merge_at_the_expansion_cap` passe encore quand les deux débits de `merge_form_fields` sont retirés : le premier document copie aussi son formulaire par le catalogue, et c'est cette copie qui atteint le plafond. La moitié « fusion » de `a_name_tree_of_heavy_values…` a le même défaut.

Tests à ajouter dans `document.rs`, essayés dans une copie : verts sur le code actuel, rouges sans les débits.
- `heavy_form_fields_of_a_later_document_stop_a_merge` : premier document sain, second avec `/AcroForm 5 0 R` lourd.
- `heavy_names_of_a_later_document_stop_a_merge` : même montage, avec `/Names << /Dests 5 0 R >>`.

Autres fautes que rien ne détecte, par ordre d'intérêt :
- `NUMBER_SIZE` non débité, seul ou avec l'écriture sans plafond (décision 2, « numéros attribués ») ;
- `split` appelé avec un plafond infini : le test ne couvre que `split_within` ;
- `release_decoded` retiré de `fyp merge --pages` (décision 4) ;
- caches rendus seulement en fin de `drain` ;
- `/Dests` 1.1, `/Kids` (fusion et navigation), catalogue, `Link` ;
- budget de `walk` par document, et écriture sans plafond.

Plusieurs de ces débits se recouvrent : une survie isolée n'est pas toujours un trou.

### D5. À corriger avant de croire les tests locaux : `target/` contient un binaire périmé
- **Constat** : `cargo test -p fyp-core -p fyp-cli` lance `fyp_core-1e9e982c3147d7fb`, compilé à 05:30, et cargo l'annonce « Fresh ».
- **Cause** : son empreinte pointe vers `target/agents/securite-bombes/preuve/c1/crates/…`, une copie de la session précédente compilée dans le même dossier cible.
- **Portée** : `cargo test -p fyp-core --lib` seul lance bien les 131 tests. Le code et la CI ne sont pas en cause.
- **Remède** : `cargo clean`, ou un `CARGO_TARGET_DIR` neuf, puis relancer. À l'avenir, donner à chaque copie son propre dossier cible. Une ligne de backlog suffit.

### D6. À trancher : un document sain peut maintenant être refusé au découpage
Pour S octets de ressources communes à toutes les pages, `--every 1` est refusé au-delà d'environ 128 + 2 304 Mio / S pages : vers 416 pages pour 8 Mo, 243 pour 20 Mo. Mon fichier de 500 pages et 8 Mo passait avant, avec 4 Gio résidents et un plafond de 12 Gio. Un `/Resources` unique hérité par toutes les pages suffit à créer ce cas. La valeur est laissée à la session, mais la phrase « rien ne change pour un fichier lu aujourd'hui » n'est pas tenue ici. Choix possibles : l'écrire dans le rapport, ou faire écrire les parties une à une par `fyp split`.

### D7. Backlog : le dernier document garde son cache plein
`source_alone(i)` ne réduit que le document `i - 1`. Après `merge_form_fields`, le dernier garde jusqu'à `max_retained` pendant la copie des premiers. La décision 3 peut donc être dépassée d'un cache. Lu dans le code ; la mesure (1 217 Mio pour 14 fichiers) est compatible mais ne l'isole pas. **Test** : prolonger `the_documents_of_a_merge_share_one_cache` avec un formulaire compressé, en relevant la somme des caches pendant `drain`.

### D8. Backlog : un vrai fichier fusionné 26 fois avorte sous 5,5 Gio
`bug1978317.pdf` (1,5 Mo) consomme 115 fois sa taille. À 26 exemplaires (40 Mo), le plafond autorisé atteint 5,1 Gio par ensemble compté, donc aucune erreur ne se déclenche. C'est conforme à la règle « multiple borné de la taille », et identique avant la session.

## 4. Ce que je n'ai pas pu vérifier

- **Windows et la fenêtre** : machine Linux, `app/` hors périmètre. L'effet de D3 sur la mémoire engagée de Windows reste une déduction.
- **La comparaison du corpus entier, commande par commande** : je n'ai pas relancé `cmp.py`, j'ai lu `cmp.log` (4 711 fichiers, 1 écart). Ce script ignore un écart de taille de fusion inférieur à 1 % + 200 octets ; mes comparaisons de graphes couvrent ce point sur un échantillon seulement.
- **Pannes en cours d'écriture, dossier en lecture seule, processus tué** : non essayés, la session ne touche pas à l'écriture sur disque.
- **Vrais gros documents** : le corpus en contient peu. Le cas D6 est un fichier fabriqué, je ne sais pas à quelle fréquence il se présente.

## Tour 2

**Résumé.** 62 cas et 24 fautes injectées. Aucun défaut bloquant, 1 à corriger (T2-1), 3 pour le backlog.
- **Premier tour** : D1, D3, D5, D6 et D7 sont corrigés. D2 l'est pour les petits fichiers seulement (T2-2), D4 presque entièrement (T2-3).
- **Relecture** : le bloquant (liste de signets vide en silence) est corrigé. L'arrêt d'un découpage à mi-écriture reste possible, avec un fichier fabriqué (T2-1).

`fyp-apres` date de 14:51:29, `ops.rs` de 14:52:10. J'ai donc jugé un binaire release recompilé depuis les sources actuelles : `/home/user/4youpdf/target/agents/securite-bombes-2/testeur/t2/bin/fyp-t2`. Sauf mention contraire, les scripts cités sont dans `/home/user/4youpdf/target/agents/securite-bombes-2/testeur/`. `git status` et `git diff` ont la même empreinte avant et après mon passage.

### Vérifications de base (dossier cible neuf)

| Commande | Résultat |
|---|---|
| `cargo test -p fyp-core -p fyp-cli` | Vert : 137 tests unitaires de `fyp-core`, 21 de `fyp-cli`, corpus et intégration compris |
| `cargo clippy … --all-targets -- -D warnings`, `cargo fmt -- --check`, compilation `wasm32-wasip1` | Verts |

### Cas essayés (adressage plafonné à 5,5 Gio pour les fichiers piégés)

| Cas | Script | Obtenu | Verdict |
|---|---|---|---|
| 18 fichiers piégés du premier tour | `run.py`, `run1.py` | Aucun arrêt brutal, pic 1 135 Mio. `signet-lourd` rend une erreur au lieu de « aucun signet ». `split-7-lest5` va au bout en 109 s avec `run1.py` ; `run.py` le tuait à 60 s de processeur. | conforme |
| 14 essais de la session | `../essais.py`, un essai à la fois | Aucun arrêt brutal, pic 1 049 Mio | conforme |
| Limite atteinte dans `/Annots`, `/Rect`, `/URI`, une vue, un objet de plus de 8 Mio, un flux de plus de 256 Mio (6 cas) | `gen4.py` | Six erreurs qui nomment la limite | conforme |
| Lien cassé à côté d'un lien sain | `gen4.py` | Le cassé est ignoré, le sain est lu | conforme |
| Objets lourds partout, fichiers de 15 Ko à 5 Mo (12 cas) | `gen4.py`, `gen6.py` | Erreur ou lecture ; pic 5 383 Mio à 4 Mo | conforme, marge mince |
| Les mêmes dans un fichier de 7,3 Mo (2 cas) | `gen4.py` | **SIGABRT**, comme avant la session | **T2-2** |
| Découpage sain, 500 pages, 8 Mo communs (D6) | `run.py` | 500 fichiers, 1 047 Mio (avant : 4 024) | conforme |
| Découpage dont le cache tourne (3 tailles) | `gen5.py` | Deux passent, **la troisième s'arrête après 76 parties sur 84** | **T2-1** |
| Un fichier apparaît pendant l'écriture | en ligne | Arrêt avec message, fichier apparu intact, 399 parties complètes | conforme |
| Processus tué pendant l'écriture | en ligne | Toutes les parties présentes sont entières ; un fichier `.fyp-tmp` reste | conforme |
| Disque plein (tmpfs de 60 Mo) | en ligne | Arrêt avec message, 7 parties complètes, rien de partiel | conforme |
| Découpage refusé | en ligne | « rien n'a été écrit » est exact : le dossier n'est pas créé | conforme |
| `split --every 1` sur 4 727 PDF, `fyp-avant` contre un binaire qui ne garde aucune partie (`KEPT_PARTS = 0`) | `splitcmp.py` | Mêmes fichiers à l'octet près, mêmes messages ; 346 documents à plusieurs parties | conforme |
| `outline`, `links`, `info` sur 4 741 PDF, avant contre maintenant | `nav.py` | 0 écart : les erreurs de limite ne touchent aucun vrai fichier du corpus | conforme |

### Défauts

**T2-1. À corriger : un découpage peut encore s'arrêter à mi-écriture sans panne de disque.**
- **Reproduction** : `python3 gen5.py 21 75 lru21`, puis `fyp split lru21.pdf --every 1`. Résultat : code 1, « object streams decoded again after leaving the cache », 76 parties écrites sur 84. Le message est juste et les parties sont complètes. Il faut un fichier fabriqué.
- **Cause** : `Parts::build` peut garder une petite partie après en avoir refusé une grosse. La seconde passe saute donc des lectures au milieu, le cache tourne autrement et recharge plus que la première. Rouvrir le document ne suffit pas.
- **Conséquence** : le commentaire « only a failure of the disk can stop a split half way » est faux.
- **Correction essayée dans une copie** : ne plus rien garder dès qu'une partie n'a pas été gardée, avec `&& parts.kept.iter().all(Option::is_some)` dans `fits`. La seconde passe relit alors une fin de la première. Le même fichier donne ses 84 parties.
- **Test** : `crates/fyp-cli/src/main.rs`, `the_parts_kept_are_the_first_ones`. Des plages de tailles inégales, un `keep` où la deuxième partie ne tient pas mais la troisième si ; vérifier que `kept` vaut `[Some, None, None]`. Test non écrit ni essayé.

**T2-2. Backlog, ou une ligne si tu préfères : D2 revient dès que le fichier pèse environ 7 Mo.**
- **Cause** : le plafond d'un objet lu est `expansion_cap`, qui grandit de 128 fois la taille du fichier. À partir d'environ 6,6 Mo, l'objet de 1,1 Gio passe de nouveau, et plusieurs copies vivent ensemble.
- **Reproduction** : `cs-lest7.pdf` avec `outline` (5 583 Mio, SIGABRT) et `noms-lest7.pdf` avec `merge` (5 619 Mio, SIGABRT), produits par `gen4.py`.
- **Portée** : identique avant la session. La règle « multiple borné de la taille » de `SECURITY.md` est tenue, comme pour D8.
- **Correction essayée dans une copie** : dans `get_compressed`, `let limit = self.expansion_cap().min(self.limits.max_retained / 2);`. Les deux fichiers rendent une erreur à 1 142 Mio, et `outline`, `links` et `info` ne changent sur aucun des 4 741 PDF. Je n'ai pas relancé `merge` ni `split` avec cette variante.
- **À prévoir** : deux tests échouent alors, `a_compressed_object_that_weighs_too_much…` et `what_a_limit_keeps…`. Ils attendent la valeur `expansion_cap()`, à remplacer par la nouvelle.

**T2-3. Backlog : des corrections restent sans test.** `mut3.py` : 12 fautes détectées sur 24. Sont désormais protégés D1, D3, D7, les champs, les noms, les numéros attribués, et l'erreur de limite pour un signet, un titre ou une feuille de noms. Survivent, par ordre d'intérêt :
- **`navigation.rs`** : la limite avalée dans `ops::pages`, `/Annots`, `/Rect`, l'action, `/URI`, la destination, la valeur nommée et `/Names` du catalogue. Le comportement est bon, mais un seul oubli rouvrirait le bloquant du relecteur sans bruit. Test : prolonger `what_a_limit_keeps_from_being_read_is_not_left_out_of_a_list` avec un objet 5 lourd placé à chacun de ces endroits. Les fichiers `l-*.pdf` de `gen4.py` en donnent quatre.
- **`fyp-cli`** : la réouverture avant la seconde passe, et `release_decoded` dans `merge --pages` (décision 4).
- **`ops.rs`** : l'appel de `source_alone` dans `drain`, et le plafond passé par `split`.

**T2-4. Backlog : un petit fichier peut remplir le disque au découpage.** La borne est de deux fois la source par partie, plus 2 Gio. `split-7-lest5.pdf` (5,4 Mo) écrit ainsi environ 11 Go en 1 500 parties, sans avertissement. Avant la session, 6 Go environ de parties en mémoire faisaient avorter le même genre de fichier. C'est le prix de D6. Une ligne dans `docs/architecture.md` suffirait.

### Ce que je n'ai pas pu vérifier

- **Windows et la fenêtre** : machine Linux, `app/` hors périmètre.
- **La réouverture seule** : je n'ai pas construit de fichier qui échoue sans elle et passe avec.
- **Un vrai document refusé par la borne du découpage** : aucun dans le corpus, où une partie ne dépasse deux fois la source que pour des fichiers d'une page. Le corpus a peu de longs documents balisés.
- **`rewrite`, `rotate` et `delete` sur le corpus, avant contre après** : non comparés. `cmp3.log` (fusion comprise) ne montre que l'écart connu d'`issue6961.pdf` ; je l'ai lu, pas relancé.

Les gros fichiers, la copie et le dossier cible sont effacés. Les générateurs restent, et suffisent à refaire chaque cas.
