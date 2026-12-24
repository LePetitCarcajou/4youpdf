# Relecture securite-bombes-fenetre

Vérifications lancées :
- `cargo test -p fyp-app` passe (47 + 51 + 14 tests, dont les deux nouveaux `a_cut_too_heavy_writes_nothing_and_one_held_in_part_writes_the_same_files` et `the_cap_of_a_cut_is_that_of_fyp_split`).
- `cargo clippy -p fyp-app --all-targets -- -D warnings` passe.
- `cargo fmt -p fyp-app --check` passe.
- `app/ui/` n'a pas changé, donc je n'ai pas lancé `build_ui.py`.
- Je n'ai pas pu lancer `tools/ui_smoke/extract_split.py` ni `merge_pages.py`, qui ont besoin de la fenêtre en marche. Ce point du critère de fin reste donc non vérifié par moi.
- `docs/sessions/securite-bombes-fenetre-tests.md` n'existe pas encore : le testeur n'est pas passé, ou son compte rendu n'est pas enregistré.

## Bloquant

Rien.

Le point posé au relecteur tient : un découpage refusé n'écrit toujours rien, y compris quand des parties doivent être reconstruites.
- Dans `app/src/session.rs`, `split_within` fait d'abord trois choses pour chaque partie, avant la boucle d'écriture : il construit la partie, l'ajoute au total qu'il compare à `most` (l. 410-416), puis la relit avec `unsound` (l. 417-421).
- Un refus à ce stade (poids, partie malsaine, erreur du noyau) sort avant toute écriture. Le test le montre : `names_in(&dir) == ["three.pdf"]`.
- La réouverture du document (l. 434-440) se fait aussi avant la première écriture.

## À corriger

1. **La documentation dit encore que seul le disque peut arrêter un découpage au milieu. C'est devenu faux.**
   - Une partie reconstruite que le noyau refuse au moment de l'écrire passe maintenant par `halted` (`app/src/session.rs` l. 448-452). Elle arrête le découpage après des parties déjà écrites.
   - Phrases à mettre à jour :
     - le commentaire de `Session::split`, l. 330-331 : « Only the disk, or such a file, can then stop a cut half way » ;
     - `app/README.md` l. 904-906 : « Un découpage arrêté au milieu ne peut plus l'être que par le disque […] ou par un fichier apparu ».
   - Ce chemin ne devrait jamais servir, puisque la reconstruction est déterministe. Mais il existe, et son message est rédigé.

2. **Une partie reconstruite n'est pas revérifiée avant d'être écrite.**
   - Dans la CLI, chaque partie, reconstruite ou non, passe par `write_result`, donc de nouveau par `check_result` (`crates/fyp-cli/src/main.rs` l. 862).
   - Dans la fenêtre, une partie reconstruite est écrite telle quelle (l. 444-455), sans `unsound` ni comparaison avec ce qui a été vérifié.
   - Si une reconstruction pouvait donner un autre résultat, la fenêtre écrirait un fichier que personne n'a relu. Ce n'est pas le cas aujourd'hui : `ops::extract_pages` est déterministe et le test le montre sur un petit document.
   - Correctif peu coûteux : garder la taille de chaque partie non conservée (un `usize`) et refuser par `halted` si la partie reconstruite n'a pas la même taille. Ou bien rappeler `unsound`, comme la CLI.

3. **Le chemin « partie reconstruite refusée » n'a aucun test.**
   - Exemple de test : un `build` de test qui réussit la première fois et échoue la deuxième, en comptant ses appels avec un `static AtomicUsize`. On l'appelle avec `keep = 0` sur deux parties.
   - Il devrait vérifier le message « aucun fichier n'a été écrit », puis, avec une première partie conservée, « découpage arrêté : 1 partie sur 2 ».

4. **Le nouveau refus n'apparaît pas dans `app/README.md`.**
   - Le message « les fichiers du découpage pèseraient plus de N Mio au total […] ; rien n'a été écrit » manque dans deux listes :
     - la liste des refus du bandeau, l. 911-914 ;
     - la liste des découpages refusés sans rien écrire, l. 1204-1206.
   - Le brief n'exige que `SECURITY.md` et `docs/architecture.md`, mais `app/README.md` décrit le comportement de chaque fonction et devient incomplet.

5. **L'entrée de backlog sur le remplissage du disque n'existe pas.**
   - Le brief classe « le remplissage du disque par un découpage page à page » en « Hors périmètre … : backlog ».
   - Aucune entrée de `docs/backlog-technique.md` n'en parle. Il n'est cité que dans `docs/architecture.md` l. 165-166 et dans les comptes rendus de securite-bombes-2 (testeur T2-4).
   - Le risque touche maintenant aussi la fenêtre, qui écrit jusqu'à 8 fois la source par partie, plus 2 Gio. Il faut ajouter l'entrée (texte prêt plus bas).

6. **`docs/architecture.md` l. 160-162 : trois lignes ne sont pas coupées comme le reste du paragraphe** (jusqu'à 121 caractères au lieu d'environ 78). Il faut les recouper.

7. **Phrase ambiguë dans `SECURITY.md` l. 27-29.**
   - Elle dit : « La lecture des signets et des liens, la fusion et le découpage, dans la ligne de commande comme dans la fenêtre, suivent la même règle. »
   - « dans la fenêtre » se rattache aussi aux signets et aux liens, que la fenêtre ne lit pas encore (prévu à la session v0.6.0-B).
   - Formulation proposée : « La lecture des signets et des liens, la fusion et le découpage suivent la même règle, dans la fenêtre comme dans la ligne de commande pour ces deux dernières. » Ou restreindre « dans la fenêtre » à la fusion et au découpage.

Remarques, sans correction demandée :
- **Décision 3 du brief.** Le brief parlait de recopier « la petite structure » `Parts`. La session a mis la même logique directement dans `split_within`, sans structure. Le comportement est le même :
  - même plafond `most_split_bytes` ;
  - même `KEPT_PARTS` ;
  - même règle « préfixe seulement » pour les parties gardées ;
  - même réouverture du document.

  La question laissée à la session (plafonds réglables dans les tests sans toucher l'interface publique) est tranchée par une fonction privée `split_within`. À dire dans le rapport.
- **Ordre de lecture des parties reconstruites.** Le commentaire l. 422-423 dit que les parties reconstruites lisent « ce qu'elles ont lu ici, dans le même ordre ». Comme les parties gardées forment un préfixe, une partie reconstruite lit en réalité un document qui a décodé moins de choses que pendant la vérification. Elle ne peut donc pas rencontrer de limite que la vérification n'avait pas rencontrée, si le budget du cache est cumulatif. Cela vaut aussi pour la CLI. C'est juste.
- **Fusion (décision 2), appliquée telle qu'écrite.**
  - `open_source` appelle `release_decoded` après le comptage (l. 763-765), pour chaque fichier ajouté et pour la bannière (`candidates`), où l'appel est sans effet mais sans danger.
  - Le document ouvert le fait juste après son ouverture (l. 868-869).

  Comme le dit le brief, l'effet n'est pas observable hors du noyau. Seul le testeur peut le mesurer.
- **Appel redondant.** `doc.release_decoded(); drop(doc);` (l. 435-436) : l'appel est inutile avant un `drop`, contrairement à la CLI où le document reste emprunté. Sans conséquence.
- **Brief déjà indexé.** `git status` montre `A docs/sessions/securite-bombes-fenetre.md` : le brief est dans l'index, alors qu'on m'avait dit « non commité ». À vérifier : `CLAUDE.md` interdit `git add` en local.
- **Hors brief.** L'entrée de backlog « `app/README.md` dit que la ligne de commande découpe par `ops::split` » (`docs/backlog-technique.md` l. 1011) demande de corriger la phrase « à la prochaine session `app/` ». Cette session-ci touche `app/`, mais le brief ne la prend pas. Je le signale seulement.

## Pour le backlog

`docs/backlog-technique.md` :

- [ ] **Un petit fichier piégé peut remplir le disque par un découpage page à page** (consigné le 24 décembre 2026, session securite-bombes-fenetre, relecteur ; trouvé par le testeur de securite-bombes-2, T2-4). Le plafond commun de `fyp split` et de `Session::split` (8 fois la source par partie, plus 2 Gio) arrête un fichier de quelques kilo-octets qui se déploie, pas un fichier de quelques mégaoctets découpé en milliers de parties : environ 11 Go pour 5,4 Mo en 1 500 parties, sans avertissement. Remède à décider : vérifier la place libre du disque avant d'écrire, ou plafonner plus bas.

(Seulement si le point 3 de « À corriger » n'est pas traité dans la session) :

- [ ] **Le refus d'une partie reconstruite au moment d'un découpage dans la fenêtre n'est pas testé** (consigné le 24 décembre 2026, session securite-bombes-fenetre, relecteur). `Session::split_within` passe alors par `halted` (`app/src/session.rs`), sans test qui couvre ce message, ni quand aucun fichier n'est écrit, ni quand une partie l'a déjà été.

**Verdict** : on peut committer après les points 1 à 5. Ce sont des corrections de documentation, plus une revérification et un test pour les parties reconstruites. La règle « un découpage refusé n'écrit rien » tient, et le code reprend fidèlement `fyp split` et `fyp merge --pages`.
