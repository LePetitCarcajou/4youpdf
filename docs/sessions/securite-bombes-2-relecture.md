# Relecture securite-bombes-2

**Vérifications passées**
- Dans un dossier cible neuf (`/tmp/relecteur-target`, à cause de D5), `cargo test -p fyp-core -p fyp-cli` est vert : 134 tests unitaires de `fyp-core`, 21 de `fyp-cli`, corpus et tests d'intégration compris.
- `clippy -D warnings` sur les deux crates, `cargo fmt --check` et la compilation `wasm32-wasip1` sont verts.
- `git status` et `git diff` ont la même empreinte avant et après mon passage. `app/` n'est pas touché, donc `build_ui.py` n'a pas été lancé.
- `cmp2.log` (4 711 fichiers, 1 écart déjà expliqué) est postérieur aux dernières sources. Je l'ai lu, pas relancé. `cmp.py` ne compare que `outline`, `links`, `split`, `extract` et `merge` : `rewrite`, `rotate`, `delete` et `info` n'y sont pas, alors que la décision 6 dit « commande par commande ».

## Bloquant

**1. Une limite atteinte dans les signets donne une liste vide en silence, ce que la décision 1 interdit.**
- **Où** : `/home/user/4youpdf/crates/fyp-core/src/navigation.rs`, `node_dict` (l. 352-366, `_ => None`). Même effet dans les `doc.resolve` de `outline`, `links`, `Targets::new`, `action`, `destination`, `explicit_or_d`, `named` et `read_name_tree`, et dans `ops::pages(doc).unwrap_or_default()`.
- **Cause** : le nouveau plafond de `get_compressed` (`document.rs`, « an object stored in an object stream, once read ») rend `LimitExceeded`. `navigation` l'avale comme un objet cassé. Le signet disparaît avec tous ceux qui le suivent par `/Next`.
- **Constaté** : `fyp outline target/agents/securite-bombes-2/testeur/p/signet-lourd.pdf` affiche « aucun signet », code 0. Le binaire d'avant la session affichait le signet (`a → non suivi (page introuvable)`).
- **Texte contredit** : la décision 1 dit « Au-delà, c'est une erreur, pas une liste tronquée en silence », et l'objectif demande une erreur qui nomme la limite. L'en-tête du module annonce pourtant « A single object too large to be read is skipped like a broken one ».
- **Incohérence** : le même objet lourd placé dans le catalogue donne bien une erreur (`cat+signet.pdf`).
- **Correction** : laisser passer `Error::LimitExceeded` à ces endroits, comme le fait déjà `Builder::drain`, et n'ignorer que les autres erreurs. Corriger la phrase de l'en-tête, puis relancer la comparaison du corpus.
- **Test** : `twenty_sharing` avec un signet compressé trop lourd sous `keeping(8 * MIB)`, `outline` devant rendre `LimitExceeded`. Même test pour `links` et pour une feuille de l'arbre de noms.

## À corriger

1. **Un découpage peut s'arrêter à mi-écriture sans panne de disque.** (Lu dans le code, non reproduit.)
   - `/home/user/4youpdf/crates/fyp-cli/src/main.rs` : le commentaire « only a failure of the disk can stop a split half way » n'est plus vrai. `Parts::take` reconstruit les parties non gardées pendant l'écriture.
   - Cette reconstruction débite encore `reloads_left`, qui vaut pour tout le document. Un fichier dont les flux d'objets ne tiennent pas ensemble dans le cache peut donc passer la vérification, puis échouer après les premières parties écrites.
   - Le message final reste juste (« découpage arrêté : N parties… »). Corriger au moins le commentaire et `docs/architecture.md`.

2. **`/home/user/4youpdf/app/README.md`, l. 883-884, est devenu faux.** Il dit que `ops::split` est « ce que la ligne de commande utilise ». `fyp split` passe maintenant par `Parts` et `ops::extract_pages`, et `ops::split` n'a plus d'appelant hors des tests. Si `app/` reste intouché, en faire une ligne de backlog.

3. **Des corrections et décisions n'ont pas de test qui les protège.**
   - D7 (`source_alone` réduit tous les autres documents) : `the_documents_of_a_merge_share_one_cache` n'a ni formulaire ni signets, donc il passerait aussi avec l'ancien code. Le testeur donne le test à ajouter.
   - `NUMBER_SIZE` (décision 2, « numéros attribués ») : aucun test ne le vise. Le retirer passait inaperçu chez le testeur, et rien n'a été ajouté depuis.
   - `release_decoded` dans `fyp merge --pages` (décision 4) : l'appel de la CLI n'est pas testé, seule la méthode l'est.

4. **Le brief a été modifié pendant la session.** La décision 5 (« précisé après le premier passage du testeur, D6 ») et la ligne « Crates autorisés » ont été élargies pour couvrir l'écriture des parties. Martin n'a pas validé ces décisions une à une : le rapport doit dire ce qui a été ajouté après coup, et pourquoi.

5. **À écrire dans le rapport : l'écart d'`issue6961.pdf`.** Sa fusion change de numérotation et pèse 49 Ko de plus. La décision 6 (« Aucun fichier du corpus ne change de résultat ») n'est donc tenue qu'à la numérotation près.

6. **Forme et précision.**
   - `docs/architecture.md`, « Object streams » : une ligne n'est pas repliée (« l'écriture, et reconstruit les autres (`Parts`). Un appelant… »), et « Le writer » est coupé trop tôt.
   - `ops.rs`, commentaire de `MAX_PARTS` : « on top of 128 times the size of the source » oublie la moitié de `max_retained`, que `expansion_cap` ajoute.

**Points demandés par le brief, sans défaut trouvé**
- **Plafonds** : dans `ops.rs`, ce qui est gardé est débité (pages, objets, numéros, champs, noms, fichier écrit). `clean_dead_destinations` clone toute la sortie sans la débiter. C'est un facteur 2 borné, antérieur à la session.
- **Copie document par document** : le code garde liens, signets, destinations et champs. Les 44 comparaisons de graphes du testeur vont dans ce sens.
- **D1 et D2** : corrigés, et constatés sur `signets-action`, `liens-action` et `cat+signet`, qui avortaient et donnent maintenant une erreur sous 1,2 Gio. D3 est corrigé avec son test. D4 l'est pour les champs et les noms.
- **`SECURITY.md`** : je n'y ai rien trouvé de faux. Les deux exceptions de la fenêtre correspondent à `Session::split_with` et `session::merge_with`. « Refusé par une erreur » ne sera exact pour les signets qu'une fois le bloquant corrigé.
- **Backlog** : les cinq entrées retirées le sont à raison. Les deux nouvelles sont datées et sans doublon.

## Pour le backlog

Dans `docs/backlog-technique.md` :

- [ ] **Compiler une copie du dépôt dans le même dossier cible laisse un binaire de test périmé** (consigné le 24 décembre 2026, session securite-bombes-2, testeur D5). `cargo test -p fyp-core -p fyp-cli` rejouait 101 tests au lieu de 131, annoncés « Fresh », à partir d'une copie de la session précédente. Remède : donner à chaque copie son propre `CARGO_TARGET_DIR`, et l'écrire dans la consigne du testeur.
- [ ] **`fyp split` peut s'arrêter à mi-écriture sur une limite de mémoire** (consigné le 24 décembre 2026, session securite-bombes-2, relecteur). Au-delà de 1 Gio de parties, `Parts::take` les reconstruit pendant l'écriture et débite encore `StreamCache::reloads_left`. Lu dans le code, aucun fichier construit. Remède : rouvrir le document avant la seconde passe, ou écrire les parties vérifiées dans des fichiers temporaires.

La seconde ligne est inutile si le point 1 de « À corriger » est réglé dans le code.

## Verdict

À ne pas committer en l'état : les arrêts brutaux que j'ai rejoués ont disparu et tout est vert, mais `fyp outline` répond « aucun signet » là où la décision 1 exige une erreur, ce qui se corrige en peu de lignes avec un test.

## Tour 2

**Vérifications passées** (dossier cible à moi, `/tmp/relecteur-target`)
- `cargo test -p fyp-core -p fyp-cli` est vert : 137 tests unitaires de `fyp-core`, 21 de `fyp-cli`, corpus et tests d'intégration compris.
- `clippy -D warnings` sur les deux crates, `cargo fmt --check` et la compilation `wasm32-wasip1` sont verts.
- J'ai comparé `info`, `outline` et `links` sur les 4 711 fichiers du corpus, entre le binaire d'avant la session et un binaire compilé des sources actuelles : 0 écart.
- `git status` et `git diff` ont la même empreinte avant et après mon passage.

**Suites données à la première relecture**

| Point | État |
|---|---|
| Bloquant 1, limite avalée dans les signets | **Corrigé.** `unless_limit`, `readable` et `entry` (`navigation.rs`, l. 347-367) laissent passer `LimitExceeded` partout, y compris depuis `ops::pages` ; il ne reste aucune erreur de lecture avalée dans ce fichier. Rejoués sous 5,5 Gio, `signet-lourd`, `cat+signet` (signets et liens), `signets-action`, `liens-action`, `cat-noms-outline`, `cat-dests-outline` et `cat-dests-lien` rendent une erreur qui nomme la limite, code 1. Le test `what_a_limit_keeps_from_being_read_is_not_left_out_of_a_list` couvre signet, titre, feuille de l'arbre de noms et lien ; il échouerait sur l'ancien code. L'en-tête du module est juste. |
| 1, découpage arrêté à mi-écriture | **Corrigé dans le code** : le document est rouvert avant la seconde passe (`main.rs`, l. 847-851), avec un compteur de relectures neuf. Voir « À corriger » 2 pour le test. |
| 2, `app/README.md` | **Consigné** au backlog, phrase exacte. |
| 3, tests manquants | **Deux sur trois.** `source_alone` et `NUMBER_SIZE` ont chacun un test qui échouerait sans la correction. `release_decoded` dans `fyp merge --pages` n'en a toujours pas. |
| 4 et 5, brief modifié et `issue6961.pdf` | **Attendus dans le rapport**, pas encore écrit. |
| 6, forme et précision | **Corrigé** (`docs/architecture.md`, commentaire de `MAX_PARTS`). |

## Bloquant

Rien.

## À corriger

1. **Le plafond sur disque de `fyp split` n'est écrit nulle part, et il peut refuser un document sain.** (Lu dans le code, non reproduit.)
   - **Où** : `most_split_bytes`, `/home/user/4youpdf/crates/fyp-cli/src/main.rs`. Le total des parties est limité à deux fois la source par partie, plus 2 Gio. `docs/architecture.md` ne cite que le 1 Gio gardé en mémoire.
   - **Cas sain visé** : chaque partie emporte tout le `/StructTreeRoot`, écrit sans compression alors que la source le garde dans des flux d'objets. Une partie peut donc dépasser deux fois la source. Par le calcul, une source de 3 Mo dont chaque partie pèse 15 Mo est refusée vers 240 pages avec `--every 1`. Avant la session, ce découpage passait si la mémoire suffisait.
   - **À faire** : décrire ce plafond dans `docs/architecture.md` et dire dans le rapport ce qu'il peut refuser, ou élargir le facteur 2. Le test actuel ne vérifie que le cas de 500 pages et 8 Mo, où une partie ne dépasse pas la source.

2. **Deux appels de la CLI ne sont protégés par aucun test.** À écrire dans le rapport, § 6, s'ils restent ainsi.
   - `doc.release_decoded()` dans `fyp merge --pages` (décision 4) : le retirer ne fait échouer aucun test.
   - `build_again_from` dans `fyp split` : le test unitaire reconstruit les parties depuis le même document, jamais depuis un document rouvert.

3. **La comparaison complète date d'avant la dernière modification d'`ops.rs`.**
   - `fyp-apres`, le binaire de `cmp3.log`, est de 14:51 ; `ops.rs` a été modifié à 14:52. Ma comparaison couvre `info`, `outline` et `links` sur les sources finales, pas `split`, `extract` ni `merge`.
   - Si cette modification ne touchait que des tests ou des commentaires, le dire suffit. Sinon, relancer `cmp.py`.
   - `cmp.py` ne compare toujours pas `rewrite`, `rotate` ni `delete`. La décision 6 dit « commande par commande » : les ajouter, ou écrire dans le rapport qu'ils n'ont pas été comparés.

## Pour le backlog

Rien de nouveau. Les quatre entrées ajoutées sont datées, exactes et sans doublon. La ligne que j'avais proposée sur l'arrêt de `fyp split` à mi-écriture n'est plus utile.

## Verdict

Le bloquant est levé et tout est vert : la session peut être committée une fois le plafond sur disque de `fyp split` documenté et les points 2 et 3 réglés ou écrits dans le rapport.
