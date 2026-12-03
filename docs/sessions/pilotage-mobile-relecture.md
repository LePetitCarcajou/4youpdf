# Relecture pilotage-mobile

Ce que j'ai fait : brief, compte rendu du testeur (trois passages), diff complet et fichiers non suivis lus. `python -m unittest discover -s tools/tests` passe (28 tests, OK). Aucun crate n'est touché, donc ni `cargo test`, ni `clippy`, ni `fmt`. `git status --short` est identique avant et après ma relecture. Rien n'a bougé sous `crates/`, `app/` ni `plugins/` : seuls `CLAUDE.md`, la feuille de route, le backlog, la CI, `.gitignore`, `.claude/` et `tools/` changent.

Le local garde ses interdictions. `reset`, `restore`, `clean`, `stash`, `rebase`, `merge`, `cherry-pick`, `revert`, `rm`, `mv` et `tag` restent dans `deny`. `commit`, `push`, `add`, `checkout` et `switch` passent au hook, qui les refuse en local. Le hook ajoute aussi des refus locaux nouveaux (`gh api` en écriture, `git config` en écriture, `worktree`, `update-ref`…), sans gêner l'étape 7 locale (`clone --shared`, `read-tree`, `apply --cached`).

Pour mettre à l'épreuve les corrections de D17 et D18, que le testeur n'a pas revues, j'ai lancé des sondes en mémoire (`check()` sur des dépôts jetables sous `/tmp`). J'ai comparé leurs verdicts à ce que bash exécute vraiment, avec des fonctions `git` et `gh` factices qui n'écrivent rien. Hors du dépôt, j'ai écrit un relevé `git status` dans le dossier de travail de la session et laissé ces dépôts jetables sous `/tmp`.

## Bloquant

Rien.

## À corriger

1. **La chaîne `<<<` est relue comme un here-document** (`.claude/hooks/garde_git.py:123-131`). Sur `<<<`, la branche ne fait rien. Le `<` est ensuite ajouté un caractère à la fois, et à la position suivante `<<MOT` est pris pour un here-document. Deux conséquences, vérifiées avec bash :
   - **Une commande passe alors qu'elle devrait être refusée.** `cat <<<EOF` + `\ngit push origin main\nEOF` passe en local comme dans le cloud, et bash lance bien le push. Avec `git commit` à la place, le commit part en local. C'est la famille D15 (le garde laisse passer quand il lit mal), introduite par la réécriture en une passe.
   - **Une forme courante est refusée à tort.** `git commit -F - <<< "fix: message"` est refusé comme « ligne illisible », dans le cloud comme ailleurs.
   - **Correction** : sur `<<<`, ajouter les trois caractères et avancer de 3.
   - **Tests** : refus de `"cat <<<EOF\ngit commit -m x\nEOF"` dans `ShellReadingTest.test_git_hidden_in_a_compound_line_is_found` ; autorisation de `git commit -F - <<< "fix: x"` dans `CloudSessionTest.test_a_cloud_session_commits_and_pushes_its_own_branch`.

2. **Une option globale de `gh` avant la sous-commande laisse passer une fusion** (`garde_git.py:395-406`, qui ne regarde que `args[0]`).
   - `gh -R o/r pr merge 1` et `gh --repo o/r pr merge 1` passent, en local comme dans le cloud. `gh` 2.89 résout bien `gh --repo o/r pr merge` vers la sous-commande `merge` (vérifié avec `--help`).
   - `gh ext install x/y` et `gh extensions install x/y` passent aussi : ce sont les alias officiels de `gh extension`, que la ligne 397 refuse sous son seul nom complet. D18 demandait ce refus.
   - **Correction** : sauter `-R/--repo VALEUR` (ou refuser une option en tête) et refuser `ext` et `extensions`.
   - **Tests** : ajouter ces quatre lignes à `test_the_session_never_merges_its_pull_request`.

3. **Les options de `gh api` qui prennent une valeur ne sont pas lues** (`garde_git.py:409-437`). D18 demandait de connaître `-H -q -t --jq --template --hostname --cache`. Seul `-p/--preview` a été traité, ce qui donne deux défauts :
   - **Refus à tort de la forme documentée par GitHub pour ouvrir une pull request**, l'étape cloud même de la session : `gh api --method POST -H "Accept: application/vnd.github+json" -H "X-GitHub-Api-Version: 2022-11-28" /repos/o/r/pulls -f title=x -f head=claude/work -f base=main` est refusé avec « `gh api -X POST Accept: application/vnd.github+json` : seule l'ouverture… ». Même effet avec `-q .html_url` placé avant l'adresse.
   - **Une fusion passe** : `gh api -q repos/o/r/pulls repos/o/r/merges -f base=main -f head=claude/work` et la même ligne avec `--template` sont permises dans le cloud. Le hook prend la valeur de `-q` pour l'adresse. `gh`, lui, envoie le `POST …/merges` et n'applique le filtre `--jq`/`--template` qu'à la réponse. Ce dernier point vient de ma lecture de `gh`, je ne l'ai pas mesuré ici.
   - **Correction** : sauter la valeur de ces options (formes séparée, `=` et collée).
   - **Tests** : la ligne documentée doit être permise ; les deux lignes `-q` et `--template` doivent être refusées.

4. **Un test ne prouve pas ce qu'il nomme** (`tools/tests/test_garde_git.py:188`). La mutation qui supprime le refus de `-p/--preview` (lignes 425-426), faite en mémoire, laisse `gh api -p x repos/o/r/merges -f base=main` refusé : `x` est pris pour l'adresse et refusé pour cette raison. La même mutation laisse passer la ligne du testeur. Remplacer par `gh api -p repos/o/r/pulls repos/o/r/merges -f base=main -f head=claude/work`. Deux écarts mineurs avec ce que le testeur demandait :
   - la ligne D17 « `echo a\` + saut de ligne + `#; git push origin main` » manque (même mécanisme que la ligne 262) ;
   - le refus de `gh alias set` n'est testé que dans le cloud (ligne 190), alors que D18 demandait aussi le local.

5. **Message de refus trompeur** (`garde_git.py:404`) : « passe par `gh api` en lecture, ou demande à Martin ». Dans le cloud, ouvrir la pull request se fait par `gh api` en écriture (`POST …/pulls`), comme le dit `CLAUDE.md`. C'était la remarque 51 du testeur, non traitée. Dire « ouvre la pull request par `gh api -X POST repos/<o>/<r>/pulls` ».

6. **`CLAUDE.md` se contredit** (`CLAUDE.md:76`). « Elle s'arrête après l'état des lieux… » crée un arrêt qui manque à la liste close des arrêts (ligne 19 : « Tu ne t'arrêtes que sur l'un des **arrêts** ci-dessous »). Il faut l'ajouter à la liste (arrêt 8, session cloud qui change `app/`) ou y renvoyer.

7. **Référent ambigu** (`docs/feuille-de-route.md:57`) : dans « Martin la fusionne en *squash*, et l'écoute d'abord », « l' » désigne grammaticalement la pull request. Proposition : « … après avoir écouté le bilan parlé que la session produit en fin (`/bilan-vocal`) … ».

8. **Rapport, pas encore écrit.** Il doit :
   - recommander la protection de `main` (le brief le demande) ;
   - contenir deux cases de checklist manuelle, invérifiables ici :
     - (a) au premier fil cloud, Claude Code charge-t-il bien le hook ? `git push origin main` doit être refusé ; le testeur n'a pas pu le voir ;
     - (b) sur le PC Windows de Martin, en local, le hook lancé par Claude Code (Git Bash ou `cmd`, `python` dans le `PATH`) refuse-t-il `git commit` tout en permettant `git status` ? Les règles `deny` de `commit`, `push`, `add`, `checkout` et `switch` n'existent plus : en local, tout repose sur ce hook.

## Pour le backlog

Toutes ces lignes vont dans `docs/backlog-technique.md`.

- [ ] **Le garde Git lit `<<` comme un here-document dans l'arithmétique et les expansions** (consigné le 3 décembre 2026, session pilotage-mobile, relecteur). `((x=1<<EOF))`, `for ((i=0; i<<EOF; i++))` et `${x:-<<EOF }`, suivis d'une ligne qui lance git puis d'une ligne `EOF`, passent : le hook prend cette ligne pour le corps du here-document, alors que bash l'exécute. Traiter `((` comme `$((`, et ne pas chercher `<<` dans `${…}`.
- [ ] **Le garde Git ne lit pas les lanceurs à script entre guillemets** (consigné le 3 décembre 2026, session pilotage-mobile, relecteur). `script -c 'git commit -m x'`, comme `su -c` ou `ssh hôte '…'`, passe en local : seuls `bash`, `sh`, `eval` et `submodule foreach` sont relus. Même limite que `python -c`, admise par le hook (« garde contre les erreurs »).
- [ ] **Le garde Git ne lit pas les alias `gh` déjà définis** (consigné le 3 décembre 2026, session pilotage-mobile, relecteur). `gh alias set` est refusé, mais un alias présent dans la configuration de `gh` (`gh m`) passe, alors que pour git le hook interroge `git config --get alias.<x>`.
- [ ] **Le garde Git permet quelques publications locales par `gh`** (consigné le 3 décembre 2026, session pilotage-mobile, testeur). `gh issue create`, `gh gist create <fichier>` et `gh cache delete --all` passent en local, alors que `gh api` en écriture y est refusé (« en local, c'est Martin qui publie »). C'est le cas 52 du testeur, absent du backlog.
- [ ] **Bilan parlé : une voix tronquée n'est pas re-vérifiée** (consigné le 3 décembre 2026, session pilotage-mobile, testeur). `voice_present` (`tools/fetch_voice.py`) ne regarde que le tampon SHA-256 et la présence des fichiers. Un modèle tronqué reste en place, et chaque bilan échoue sur « la synthèse a échoué : … INVALID_PROTOBUF » au lieu de le retélécharger.
- [ ] **`tools/fetch_voice.py` lit l'archive de la voix sans borne** (consigné le 3 décembre 2026, session pilotage-mobile, relecteur). `urlopen(...).read()` charge toute la réponse en mémoire avant de vérifier le SHA-256. Borner la lecture (taille attendue plus une marge) avant d'allouer.
- [ ] **Garde Git sous Windows : entrée standard décodée en `cp1252`** (consigné le 3 décembre 2026, session pilotage-mobile, testeur). Sans le mode UTF-8 de Python, `json.load(sys.stdin)` échoue sur un caractère dont l'UTF-8 contient 0x81, 0x8D, 0x8F, 0x90 ou 0x9D (« Á », « Í », « Ï », « Ð », « Ý », « ‐ »…). Toute la commande Bash est alors refusée : le garde reste fermé, sans fuite. Lire `sys.stdin.buffer` et décoder en UTF-8.

**Verdict** : le travail est conforme au brief et ne touche rien hors de l'outillage ; avant tout commit, il faut fermer les trois défauts du hook trouvés après le tour 2 (lecture de `<<<`, options globales et alias de `gh`, options à valeur de `gh api`), chacun avec un test qui aurait échoué avant, et renforcer le test `-p`.
