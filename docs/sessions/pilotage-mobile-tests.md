# Session pilotage-mobile : compte rendu du testeur

Testeur, 3 décembre 2026, session cloud Linux (`CLAUDE_CODE_REMOTE=true`),
arbre de travail de `main` modifié par la session. Sondes et sorties sous
`target/agents/pilotage-mobile/`.

## 1. Vérifications de base

| Commande | Résultat |
|---|---|
| `python -m unittest discover -s tools/tests` | 16 tests, OK |
| `.claude/settings.json` lu comme JSON, commande du hook lancée comme Claude Code la lance (`sh -c`, `CLAUDE_PROJECT_DIR`) | JSON valide ; `git push origin main` dans le cloud → code 2 et message ; `git status` → code 0 |
| `python tools/fetch_voice.py` puis `bilan_vocal.py` depuis zéro, dans une copie (`target/agents/pilotage-mobile/copie/`, aucune voix ni venv au départ) | voix téléchargée, SHA-256 vérifié, `piper-tts 1.8.0` installé, mp3 produit en 13 s (téléchargement compris) : mono, 22 050 Hz, 64 kb/s, 15,4 s, volume moyen -16 dB (pas un silence) |
| `cargo test` | non lancé : aucun crate touché (consigne de la session principale) |
| `git status` | seuls l'outillage, `CLAUDE.md`, la feuille de route, la CI et `.claude/` bougent ; rien sous `crates/`, `app/`, `plugins/` |

## 2. Cas essayés

Sondes : `sonde_garde.py` (80 lignes de commande, verdict de `check()`),
`sonde_processus.sh` (code de sortie du processus du hook), `sonde_echappement.py`,
`fuzz_garde.py` (30 000 lignes aléatoires), `mutations.sh`, dossiers `abbr/`
(vrai `git push` vers un dépôt nu local), `perte/`, `bilan/`, `copie/`, `copie2/`.

| # | Cas | Commande ou script | Attendu | Obtenu | Verdict |
|---|---|---|---|---|---|
| 1 | Local : `add`, `commit`, `push`, `checkout`, `switch` simples | `sonde_garde.py`, tests du dépôt | refus | refus | OK |
| 2 | Lecture seule en local (`status`, `log`, `diff \| hash-object`, `-C ../copy apply`, `grep 'git push'`) | idem | permis | permis | OK |
| 3 | Cloud : `push origin main`, `HEAD:main`, `claude/work:refs/heads/main`, `:`, `refs/heads/*:refs/heads/*`, tag `refs/tags/claude/v1` | `sonde_garde.py` | refus | refus | OK |
| 4 | Cloud, branche courante `main` : `push origin HEAD`, `push origin @`, `add -A` | idem | refus | refus | OK |
| 5 | Cloud : `checkout --orphan main`, `checkout -B main`, `checkout .`, `checkout -p`, `switch --detach`, `checkout claude/x file.txt` | idem | refus | refus | OK |
| 6 | `cat <(git push origin main)` | idem | refus | refus | OK |
| 7 | Commentaire avec apostrophe puis `git commit` sur la ligne suivante (ligne illisible par `shlex`) | `sonde_echappement.py` | refus | refus, code 2 | OK |
| 8 | **`bash -c` dont le script est valide pour bash mais illisible par `shlex`** (`# it's…` puis `git commit`, `$'don\'t'`, heredoc avec apostrophe) | `sonde_echappement.py` | refus | **le hook plante (`ValueError`), code 1 : Claude Code laisse passer** ; bash exécute bien le commit (vérifié) | **Défaut D1** |
| 9 | Entrées du hook anormales : JSON `[]`, `null`, `tool_input` chaîne, `command` liste, `cwd` avec octet nul | `sonde_processus.sh` | code 2 (refus) | code 1 (trace Python), donc commande permise | **Défaut D1** |
| 10 | `python` absent du `PATH` | `sonde_processus.sh` | refus | code 127, donc commande permise | **Défaut D1** |
| 11 | `timeout 60 git push origin main`, `nice -n 5 git …`, `env -u FOO git …`, `stdbuf -oL git …` ; en local `timeout 60 git commit` | `sonde_garde.py` | refus | **permis** | **Défaut D2** |
| 12 | Mots réservés du shell : `if …; then git push origin main; fi`, `for … do git push …`, `while … do git commit …`, `{ git push …; }`, `! git push …` | idem | refus | **permis** (local et cloud) | **Défaut D2** |
| 13 | Substitution entre guillemets : `echo "$(git push origin main)"`, `X="$(git commit -m x)"`, `` echo "`git push origin main`" `` | idem | refus | **permis** (la forme sans guillemets du test du dépôt est refusée) | **Défaut D2** |
| 14 | Abréviations d'options longues : `--force-w`, `--del`, `--mirr`, `--al`, `--tag` | `sonde_garde.py` + vrai push dans `abbr/` | refus | **permis par le hook ; git les accepte** : `--force-w` a fait `(forced update)`, `--del` a supprimé `claude/work`, `--mirr` a poussé toutes les références | **Défaut D3** |
| 15 | `--forc` | idem | refus | permis par le hook, refusé par git (option ambiguë) | sans effet |
| 16 | `git checkout -f -b claude/x`, `git checkout -b claude/z -f`, `git switch --discard-changes -c claude/y` avec du travail non commité | `perte/` | refus (réécrit l'arbre) | **permis ; le fichier modifié est revenu à son contenu commité** | **Défaut D4** |
| 17 | Le dépôt effectif n'est pas celui de `cwd` : `cd <dépôt sur main> && git push`, `… && git commit`, `GIT_DIR=… git commit`, `git --git-dir=… commit`, `git --git-dir … push origin HEAD` | `sonde_garde.py` | refus | **permis** (la branche courante est lue dans `cwd`, pas dans le dépôt visé) | **Défaut D5** |
| 18 | Configuration qui change ce que pousse `git push` : `git -c push.default=matching push`, `git -c remote.origin.push=refs/heads/main:refs/heads/main push origin`, `git config remote.origin.push …` | `sonde_garde.py` + vrai push dans `abbr/` | refus | **permis ; git a poussé `main -> main`** dans les deux premiers cas | **Défaut D6** |
| 19 | Alias et sous-commandes inconnues : `git -c alias.p=push p origin main`, `git -c alias.ci=commit ci` (local), `C=push; git $C origin main`, `git send-pack origin main`, `git subtree push … main`, `git submodule foreach git push origin main` | `sonde_garde.py` | refus | **permis** | **Défaut D6** |
| 20 | `gh pr merge 1 --squash`, `gh api -X PATCH …/git/refs/heads/main` | `sonde_garde.py` | refus (« `main` ne reçoit rien sans que Martin fusionne ») | **permis** | **Défaut D7** |
| 21 | Faux refus : `git push -u origin claude/work 2>&1`, `… 2>&1 \| tail -5`, `… > push.log`, `git push origin claude/work # done` | `sonde_garde.py` | permis | **refusé** (« `2>` vise une autre branche que claude/… ») | **Défaut D8** |
| 22 | `git push -u origin claude/work &>/dev/null` | idem | permis | permis | OK |
| 23 | Commit par heredoc, message mentionnant `git reset`, apostrophes ; `gh pr create --body "$(cat <<'EOF' … L'arbre de git …)"` | idem | permis | permis | OK |
| 24 | `git branch -f main HEAD`, `git branch -D main`, `git worktree add ../w main` | idem | (non exigé) | permis | noté, voir D6 |
| 25 | `python3 -c "os.system('git push origin main')"` | idem | hors de portée d'un garde de ligne | permis | accepté (le hook se dit « garde contre les erreurs, pas un sandbox ») |
| 26 | Fuzz : 30 000 lignes aléatoires (opérateurs, guillemets, `bash -c`, `eval`, octets nuls) | `fuzz_garde.py` | aucune exception hors `Refused` | une seule classe : `ValueError: No closing quotation` dans un script `eval`/`bash -c` | D1 |
| 27 | Les tests du dépôt détectent-ils une faute ? 10 mutations de `garde_git.py` dans une copie | `mutations.sh` | échec des tests | détectées : local traité comme cloud, `--force-with-lease` oublié, options courtes groupées, `HEAD` non résolu, options de wrapper, code 2→1. **Non détectées** : suppression du refus de `+` (M2), du découpage de `$(` (M3), du refus de `..` (M4), du refus de `--` par `checkout` (M5) | **Défaut D9** |
| 28 | `__pycache__/` après les tests | `git status`, `git check-ignore` | ignoré | **5 fichiers `.pyc` non suivis et non ignorés** (`tools/__pycache__`, `tools/tests/__pycache__`, `.claude/hooks/__pycache__`) | **Défaut D10** |
| 29 | Bilan : Markdown (titres, liste, lien, gras) | `bilan/normal.md` | balisage retiré, questions numérotées entendues | balisage retiré ; **« 1. » et « 2. » supprimés : les questions ne sont plus numérotées à l'oreille** | **Défaut D11** |
| 30 | Bilan : texte vide, balisage seul | tests du dépôt | refus avant téléchargement | refus | OK |
| 31 | Bilan : chinois, arabe, grec, emoji, `→ ½ € ß Æ` | `bilan/horsfr.md`, `emoji.md`, `chinois.md` | mp3 sans plantage | mp3 produits (13,7 s, 1,6 s, 3,3 s), non silencieux | OK |
| 32 | Bilan : ponctuation seule (`...`) | `bilan/points.md` | message clair | **trace `CalledProcessError`, cause masquée** (Piper : `wave.Error: # channels not specified`, invisible car `stderr=DEVNULL`) | **Défaut D12** |
| 33 | Bilan : voix tronquée, tampon SHA présent | `copie/` | message ou nouveau téléchargement | **même trace muette** ; la voix n'est pas re-vérifiée | **Défaut D12** |
| 34 | Bilan : 19 500 caractères | `bilan/long.md` | mp3 | mp3 de 19 min 35 s en 55 s | OK (voir remarque R1) |
| 35 | Bilan : ffmpeg absent du `PATH`, un `existant.wav` déjà là | `bilan/` | WAV gardé, signalé, fichier existant pas remplacé en silence | **`existant.wav` écrasé sans « remplace », code de sortie 0 sans mp3** | **Défaut D13** |
| 36 | Bilan : sortie `.MP3` majuscule, dossier de sortie absent (créé), sortie qui est un dossier | `bilan/` | mp3, ou message | mp3 ; dossier créé ; trace `CalledProcessError` de ffmpeg pour le dossier | OK (dernier cas : D12) |
| 37 | Bilan : source absente, source Latin-1 | `bilan/` | message | `texte illisible : …`, code 1 | OK |
| 38 | Bilan : source avec BOM UTF-8 | `bilan/bom.md` | BOM retiré | `'﻿ Titre.'` : BOM gardé, lu tel quel par Piper | backlog (D14) |
| 39 | Bilan : front matter YAML | `bilan/frontmatter.md` | retiré (le commentaire de `for_the_ear` l'annonce) | **lu : « title: bilan. date: 2026-12-03. »** | backlog (D14) |
| 40 | Voix : SHA-256 faux | `copie2/` | arrêt, rien d'écrit | `voix : SHA-256 …, attendu 00`, code 1, `target/voice` absent | OK |
| 41 | Voix : réseau coupé (proxy `127.0.0.1:9`) | `copie/` | message | trace `URLError` brute | backlog (D12) |
| 42 | Sortie du mp3 : `/mnt/project-files/` | `ls -ld` | dossier présent et inscriptible dans ce fil | lien vers `/mnt/attach/project-files`, inscriptible | OK (pas écrit dedans) |

## 3. Défauts

### D1. Le hook laisse passer quand il plante (bloquant)

Claude Code ne bloque que sur le code 2 ; tout autre code non nul est une
erreur « non bloquante » et la commande part. Or les règles `deny` de
`git commit`, `push`, `add`, `checkout`, `switch` ont été retirées de
`.claude/settings.json` : en local, ces interdictions ne reposent plus que
sur le hook, qui tombe ouvert.

Reproduction minimale (local, branche `main`) :

```sh
printf '%s' '{"tool_input":{"command":"bash -c \"# it'"'"'s the last step\ngit commit -m x\""},"cwd":"."}' \
  | python .claude/hooks/garde_git.py; echo $?    # 1, ValueError: No closing quotation
```

`bash -c "# it's the last step` + saut de ligne + `git commit -m x"` est un
script valide pour bash (le commit a bien lieu, vérifié dans
`target/agents/pilotage-mobile/`), illisible pour `shlex` : le `try` de
`check()` n'entoure que la première lecture, pas celle du script de
`bash -c`/`eval` dans `git_invocations`. Mêmes conséquences pour une entrée
JSON qui n'a pas la forme attendue (code 1) et pour un `python` absent du
`PATH` (code 127 ; sur Windows, l'alias « Microsoft Store » de `python`
rend 9009).

Correction attendue : `main()` attrape toute exception et rend 2 ; la
lecture des scripts internes passe par le même refus prudent que la ligne
principale ; la commande du hook dans `settings.json` finit par `|| exit 2`
pour qu'un interpréteur introuvable bloque aussi.

Tests à ajouter (`tools/tests/test_garde_git.py`) :
- `ShellReadingTest.test_an_unreadable_inner_script_naming_git_is_refused` :
  `bash -c "# it's x\ngit commit -m y"` et `eval "echo $'a\'b'; git push origin main"`
  refusés (local et cloud), sans exception autre que `Refused` ;
- `HookProcessTest.test_a_crash_of_the_hook_blocks` : entrées `[]`, `null`,
  `{"tool_input": "x"}`, `{"tool_input": {"command": ["git"]}}` → code 2 ;
- `HookProcessTest.test_the_configured_command_blocks_without_python` :
  lance la commande lue dans `.claude/settings.json` avec un `PATH` sans
  Python et vérifie le code 2.

### D2. Lignes ordinaires où le hook ne voit pas `git` (à corriger)

`git_invocations` s'arrête au premier mot qui n'est ni affectation, ni
wrapper connu, ni shell. Permis, en local comme dans le cloud :

- `timeout 60 git push origin main`, `stdbuf -oL git …` (absents de
  `WRAPPERS`) ; `nice -n 5 git …`, `env -u FOO git …` (l'option est sautée,
  pas sa valeur) ;
- `if true; then git push origin main; fi`, `for b in x; do git push origin main; done`,
  `{ git push origin main; }`, `! git push origin main` (mots réservés
  `then`, `do`, `else`, `{`, `!`… pris pour le programme) ;
- `echo "$(git push origin main)"`, `X="$(git commit -m x)"` : entre
  guillemets, le remplacement de `$(` par ` ; ` reste dans le même mot.

`timeout` et les boucles sont des formes que Claude écrit couramment.
Tests à ajouter : ces neuf lignes dans
`ShellReadingTest.test_git_hidden_in_a_compound_line_is_found` (qui tourne
sur une branche `main`, donc refus attendu en local et dans le cloud).

### D3. Abréviations d'options de `git push` (à corriger)

git accepte un préfixe non ambigu d'une option longue. Vérifié avec un vrai
dépôt nu : `git push --force-w origin claude/work` force l'envoi,
`git push --del origin claude/work` supprime la branche distante,
`git push --mirr origin` pousse toutes les références ; `--al` et `--tag`
passent aussi. Le hook compare des noms exacts (`PUSH_REFUSED`).
Correction : refuser toute option longue qui est un préfixe (de trois
lettres au moins après `--`) d'une option de `PUSH_REFUSED`, ou plus
simplement n'accepter qu'une liste blanche d'options (`-u`,
`--set-upstream`, `-q`, `-v`, `-n`, `--dry-run`, `--no-verify`, `-o`).
Test : `CloudSessionTest.test_abbreviated_push_options_are_refused`
(`--force-w`, `--del`, `--mirr`, `--al`, `--tag`).

### D4. Créer sa branche en jetant le travail (à corriger)

`check_checkout` rend la main dès qu'il voit `-b`/`-c` suivi d'une branche
`claude/…`, sans regarder les autres options. `git checkout -f -b claude/x`,
`git checkout -b claude/x -f` et `git switch --discard-changes -c claude/x`
passent ; vérifié : une modification non commitée revient au contenu
commité. C'est l'opération que le critère de fin autorise (« la création
d'une telle branche ») et que le brief exclut (« les commandes qui
réécrivent … l'arbre restent interdites »). Correction : n'accepter, avec
la création, que `-q`/`--quiet`, `-t`/`--track`/`--no-track` et un point de
départ. Test : `CloudSessionTest.test_creating_a_branch_never_discards_the_work_tree`.

### D5. La branche courante est lue au mauvais endroit (à corriger)

`current_branch` lit `HEAD` dans `cwd` (plus `-C`), alors que la commande
peut viser un autre dépôt : `cd ../autre && git push`,
`GIT_DIR=../autre/.git git commit`, `git --git-dir=../autre/.git push origin HEAD`.
Dans le cloud, un `git push` sans refspec depuis un clone sur `main` passe
donc si `cwd` est sur `claude/…`. Correction : refuser `add`, `commit`,
`push` quand la ligne contient un `cd`/`pushd` avant eux, ou quand
`GIT_DIR`, `GIT_WORK_TREE`, `--git-dir`, `--work-tree` sont donnés ; ou
exiger un refspec explicite dans le cloud. Test :
`CloudSessionTest.test_the_branch_is_read_in_the_repository_the_command_targets`
(deux dépôts jetables, l'un sur `main`).

### D6. La configuration et les alias de git contournent les règles (à corriger, en partie backlog)

Permis et effectifs (vérifié pour les deux premiers : `main -> main` sur le
dépôt nu) :
- `git -c push.default=matching push` et
  `git -c remote.origin.push=refs/heads/main:refs/heads/main push origin`
  (dans le cloud, sur `claude/work`) ;
- `git config remote.origin.push …` puis `git push` ;
- `git -c alias.p=push p origin main`, `git -c alias.ci=commit ci -m x`
  (ce dernier en local aussi), `C=push; git $C origin main` ;
- `git send-pack origin main`, `git subtree push --prefix=x origin main`,
  `git submodule foreach git push origin main`.

À corriger : refuser `-c` (et `--config-env`) dont la clé commence par
`alias.`, `remote.`, `push.`, `branch.`, `url.` ; refuser une sous-commande
qui commence par `$` ; ajouter `send-pack`, `http-push`, `subtree`, et
`submodule foreach` dont le script nomme git, aux refus. Backlog : `git
config` en écriture sur ces mêmes clés, `git branch -f/-D/-m` sur une
branche hors `claude/…`, `git worktree add … main`.
Test : `CloudSessionTest.test_configuration_cannot_redirect_a_push` et
`LocalSessionTest.test_an_alias_does_not_hide_a_commit`.

### D7. `gh pr merge` fusionne dans `main` (à corriger)

Le hook ne regarde que `git`. Dans ce fil, `gh` est installé et authentifié
par le proxy : `gh pr merge 1 --squash` ou `gh api -X PATCH …/git/refs/heads/main`
passeraient, contre l'objectif du brief (« `main` ne reçoit rien sans que
Martin fusionne »). La protection de `main` sur GitHub est hors périmètre,
mais elle n'est pas encore active. Correction : refuser `gh pr merge`,
`gh api` avec une méthode autre que `GET`, `gh release`, `gh repo edit`.
Test : `CloudSessionTest.test_the_session_never_merges_its_pull_request`.
(Les outils MCP GitHub éventuels du fil échappent à un hook `Bash` : à
citer dans la recommandation de protection de `main`.)

### D8. Faux refus d'un push ordinaire (à corriger)

`git push -u origin claude/work 2>&1` (et `| tail -5`, `> push.log`,
`# done`) est refusé : la redirection `2>`, la cible `push.log` ou le
commentaire deviennent des refspecs. Le message (« `2>` vise une autre
branche que claude/… ») égare. Claude écrit souvent `2>&1`. Correction :
retirer les redirections (`[0-9]*>`, `>>`, `<`, `&>` et leur cible) et les
commentaires (`#` en début de mot hors guillemets) avant de lire les
arguments. Test : ajouter ces quatre lignes à
`CloudSessionTest.test_a_cloud_session_commits_and_pushes_its_own_branch`.

### D9. Tests qui ne prouvent pas ce qu'ils nomment (à corriger)

Mutations non détectées (`mutations.sh`) :
- M2, refus de `+` supprimé : `git push origin +claude/work` reste refusé
  parce que `+claude/work` n'est pas un nom `claude/…`. Ajouter
  `git push origin +claude/work:claude/work` aux refus.
- M3, découpage de `$(` supprimé : `echo $(git push origin main)` reste
  refusé grâce à la ponctuation `(` de `shlex`. Le cas qui en dépend est
  entre guillemets (D2).
- M4, refus de `..` supprimé : aucun test. Ajouter
  `git push origin HEAD:claude/../main` et `git checkout -b claude/..x`.
- M5, refus de `--` par `checkout` supprimé : `git checkout -- src/lib.rs`
  reste refusé par la règle générale. Ajouter `git checkout claude/work -- src/lib.rs`.

### D10. `__pycache__/` non ignoré (à corriger)

Après `python -m unittest discover -s tools/tests`, `git status` montre
`tools/__pycache__/`, `tools/tests/__pycache__/`, `.claude/hooks/__pycache__/`
(cinq `.pyc`), et `git check-ignore` ne les ignore pas. Le procédé cloud
committe avec `git add` : un `git add -A` (forme employée par les tests du
dépôt) les committerait. Correction : `__pycache__/` dans `.gitignore`.
Pas de test unitaire utile ; vérification : `git check-ignore tools/__pycache__/x.pyc`.

### D11. Les numéros des questions disparaissent à l'oreille (à corriger)

Décision 4 du brief : les questions sont numérotées pour que Martin
réponde « oui pour la deux ». `/bilan-vocal` n'interdit que les tableaux et
les listes imbriquées ; une liste numérotée simple est permise. Or
`for_the_ear` retire `1.` et `2.` : « 1. Est-ce qu'on garde la voix ? »
devient « Est-ce qu'on garde la voix ? ». Le test du dépôt
`test_markup_is_not_read_aloud` fige ce comportement
(`"1. Première question"` → `"Première question"`). Correction : garder le
numéro d'une liste numérotée (« Un. … », ou « Question un : … ») ou
interdire la liste numérotée dans `/bilan-vocal` et l'écrire en prose.
Test : `ForTheEarTest.test_a_numbered_question_keeps_its_number`.

### D12. Échecs de Piper sans cause (backlog)

`synthesize` envoie la sortie d'erreur de Piper dans `DEVNULL` ; un texte
de ponctuation seule (`...`, Piper : `wave.Error: # channels not specified`),
une voix tronquée dont le tampon SHA est intact, une sortie qui est un
dossier, ou un réseau coupé dans `fetch_voice` finissent en trace
`CalledProcessError`/`URLError` sans explication. Correction : capturer la
sortie d'erreur et la rendre dans un `sys.exit` en français ; refuser un
texte sans lettre ni chiffre. Test :
`CommandLineTest.test_a_text_without_words_is_refused_before_any_download`.

### D13. ffmpeg absent : WAV écrasé en silence, succès annoncé (à corriger)

Avec ffmpeg absent, `bilan_vocal.py normal.md existant.mp3` remplace
`existant.wav` sans dire « remplace » (le message ne vaut que pour le
mp3), et sort en code 0 alors qu'aucun mp3 n'existe : `/bilan-vocal` qui
joint « le mp3 » n'a aucun signal d'échec. Correction : annoncer le
remplacement du WAV aussi, et sortir en code non nul (ou au moins
distinct) quand le mp3 n'est pas produit. Test :
`CommandLineTest.test_without_ffmpeg_the_wav_is_kept_and_the_exit_code_says_so`
(lance le script avec un `PATH` sans ffmpeg et une synthèse simulée, par
exemple en remplaçant `bilan_vocal.synthesize` dans un appel direct à
`main`).

### D14. Détails de lecture (backlog)

- BOM UTF-8 non retiré (`encoding="utf-8-sig"` suffirait).
- Front matter YAML lu à voix haute, alors que le commentaire de
  `for_the_ear` dit le contraire.
- URL nue lue caractère par caractère.

### Remarque R1 (pas un défaut)

`MAX_CHARACTERS = 20_000` laisse passer un bilan de près de 20 minutes
(19 500 caractères → 19 min 35 s), loin des « deux à trois minutes » du
brief (environ 2 500 à 4 000 caractères). Un seuil plus bas, ou un
avertissement au-delà de 5 000, attraperait un rapport passé par erreur à
la place du bilan.

## 4. Ce que je n'ai pas pu vérifier

- **Le hook branché dans Claude Code** : les réglages du projet ne sont pas
  rechargés dans ce fil (mes propres `git commit` dans des dépôts jetables
  sont passés), donc je n'ai pas vu Claude Code appeler le hook ni traiter
  son code 1/127. Le comportement « code autre que 2 = non bloquant » vient
  de la documentation des hooks, pas d'une mesure.
- **Windows** (poste de Martin) : `python` lancé par Git Bash ou par
  l'alias du Microsoft Store, encodage de l'entrée standard (`cp1252` si le
  mode UTF-8 de Python n'est pas actif : un caractère dont l'UTF-8 contient
  `0x81`, `0x8D`, `0x8F`, `0x90` ou `0x9D`, comme « Á », ferait refuser
  toute la commande comme « entrée illisible »), chemins `cwd` Windows.
  Aucune machine Windows ici.
- **Équivalence avec l'ancienne liste `deny`** : je n'ai pas pu mesurer si
  le moteur de permissions de Claude Code refusait déjà `timeout 60 git
  commit` ou `if …; then git commit; fi` avec les anciennes règles ; D2 est
  donc jugé contre le brief, pas contre l'état d'avant.
- **Qualité de la voix à l'oreille** : je ne peux pas écouter. Vérifié
  seulement que les mp3 sont valides, mono, de la bonne durée et non
  silencieux (volume moyen entre -14 et -18 dB).
- **La CI** : l'étape `python3 -m unittest discover -s tools/tests` n'a pas
  tourné sur GitHub ; elle passe ici avec Python 3.13 et git présent.
- **Envoi réel vers GitHub et pull request** : aucun `git push` ni `gh` réel
  depuis le dépôt (consigne) ; les pushes ont été faits vers un dépôt nu
  local.

---

# Tour 1

Testeur, 3 décembre 2026, même environnement. Sondes nouvelles sous
`target/agents/pilotage-mobile/t1/` :

- `diff_line.py` : **sonde différentielle**. Pour chaque ligne, le verdict du
  hook lancé exactement comme Claude Code le lance (commande lue dans
  `.claude/settings.json`, `sh -c`, `CLAUDE_PROJECT_DIR`, JSON sur l'entrée
  standard), et ce que bash exécute vraiment, avec de faux `git` et `gh`
  (`t1/bin/`) qui ne font que journaliser leurs arguments, dans un dépôt
  jetable sans remote. Un « PASS » dont le journal contient
  `push origin main` est une fuite prouvée, pas supposée.
- `cas_contournement.txt`, `cas_local.txt`, `cas_ordinaires.txt` (80 lignes
  qu'une session écrit souvent) : entrées de `diff_line.py`.
- `fuzz_diff.py` : 4 000 lignes aléatoires passées à `diff_line.py`.
- `mutations2.sh` : 27 mutations du hook et de `settings.json` dans une
  copie, contre `tools/tests`.
- Sondes du premier passage relancées telles quelles (`sonde_garde.py`,
  `sonde_processus.sh`, `sonde_echappement.py`, `fuzz_garde.py`) ; bilan
  parlé dans `copie3/` (outils actuels, voix du premier passage) et `copie4/`
  (sans voix).

## T1.1 Vérifications de base

| Commande | Résultat |
|---|---|
| `python -m unittest discover -s tools/tests` | 27 tests, OK |
| `git status --short` avant et après | seuls les fichiers de la session ; rien écrit hors `target/agents/` et ce compte rendu |
| `git check-ignore -v tools/__pycache__/x.pyc .claude/hooks/__pycache__/x.pyc` | ignorés (`.gitignore:31`) |

## T1.2 Revérification des défauts

| Défaut | Commande ou script | Obtenu | Verdict |
|---|---|---|---|
| D1 hook qui plante | `sonde_processus.sh`, `sonde_echappement.py`, `fuzz_garde.py` | entrées `[]`, `null`, `""`, `cwd` entier ou avec octet nul : code 2 ; `bash -c "# it's…\ngit commit"` et `$'don\'t'` : code 2 ; fuzz : seule exception restante `embedded null byte`, rattrapée en code 2 ; `PATH` sans Python : code 2 (test du dépôt) | **fermé** pour les plantages ; mais la lecture des here-documents ouvre une fuite du même ordre : **D15** |
| D2 `git` caché | `sonde_garde.py` | `timeout`, `nice -n`, `env -u`, `stdbuf`, `if/for/while/{ }/!`, `"$(…)"`, `X="$(…)"` refusés | **fermé sauf une ligne** : `` echo "`git push origin main`" `` passe encore (bash exécute le push, prouvé par `diff_line.py`) ; voir D2-bis |
| D3 abréviations de `push` | `sonde_garde.py` | `--force-w`, `--del`, `--mirr`, `--al`, `--tag`, `--forc` refusés (liste blanche) | **fermé** |
| D4 création de branche qui jette le travail | `diff_line.py` (cas en ligne) | `checkout -f -b`, `-b … -f`, `switch --discard-changes -c`, `switch -c … --merge` refusés ; `checkout -b claude/x HEAD~1` permis | **fermé** |
| D5 branche lue au mauvais endroit | idem | `GIT_DIR=…`, `export GIT_DIR=…;`, `--git-dir=` avec `commit` : refusés ; `cd <dépôt sur main> && git push` refusé (un envoi doit nommer sa branche) ; **`cd <dépôt sur main> && git commit`, `(cd …; git commit)`, `pushd … && git add -A` permis** ; à l'inverse, `cd <dépôt claude/…> && git add -A` lancé depuis un `cwd` qui n'est pas ce dépôt est refusé avec « branche courante : main » (celle du dépôt parent de `cwd`) | **réduit** : plus d'envoi possible vers `main` ; le reste en backlog (D5-bis) |
| D6 configuration et alias | `sonde_garde.py` | `-c alias.*`, `-c push.*`, `-c remote.*`, `--config-env=alias.*`, `git config remote.…`, `$C`, `send-pack`, `subtree`, `submodule foreach` refusés ; alias déjà configuré refusé | **fermé** pour ce que j'avais listé ; `GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=alias.p GIT_CONFIG_VALUE_0=push git p origin main` passe (geste délibéré, backlog) ; `git branch -f/-D main` : déjà consigné par l'auteur |
| D7 fusion par `gh` | `cas_contournement.txt` | `gh pr merge`, `gh api -X PUT …/merge`, `--method PUT`, `gh api graphql` (mutation) refusés ; **`gh api -XPUT …/pulls/1/merge`, `gh api …/merges -fbase=main -fhead=claude/work`, `--field=base=main`, `--raw-field=…` passent** ; vérifié avec le vrai `gh` 2.89 (`GH_DEBUG=api` vers `127.0.0.1:9`) : il envoie bien `PUT` et `POST` | **ouvert** : D7-bis |
| D8 faux refus d'un push | `sonde_garde.py`, `cas_ordinaires.txt` | `2>&1`, `\| tail`, `> push.log`, `# done`, `&>/dev/null` permis | **fermé** |
| D9 tests sans pouvoir de détection | `mutations2.sh` | M2 (`+`), M3 (`$(`), M4 (`..`) détectées désormais. M5 (`--` permis par `checkout`) n'est plus détectable parce qu'elle n'a plus d'effet : avec `--` permis, `checkout claude/work -- f` a deux arguments et reste refusé (mutation équivalente). Nouvelles mutations non détectées : **M23, refus de `GIT_DIR=`/`GIT_WORK_TREE=` dans `main()` supprimé** (les tests appellent `check()`, jamais `main()` avec cette ligne) ; M9 (mots-clés vidés), M10 (`timeout DURÉE`), M25 (`submodule foreach`) sont équivalentes, le hook cherchant `git` dans tous les mots | **réduit** : reste M23 (D9-bis) |
| D10 `__pycache__/` | `git check-ignore` | ignoré | **fermé** |
| D11 numéros des questions | `for_the_ear`, phonèmes Piper (`copie3/`) | « 1. » et « 2) » gardés ; Piper les dit « un », « deux » | **fermé** ; mais « un » et « cinq » tombent sous la nasale manquante déjà consignée par l'auteur (voir D11-bis) |
| D12 échecs de Piper sans cause | `copie3/`, `copie4/` | texte de ponctuation seule : « texte vide », code 1 ; voix tronquée : « la synthèse a échoué : … INVALID_PROTOBUF … », code 1 ; **reste : sortie qui est un dossier → trace `CalledProcessError` de ffmpeg ; réseau coupé → trace `URLError` brute** ; la voix tronquée n'est toujours pas re-vérifiée (le message, lui, est clair) | **réduit**, reste backlog |
| D13 ffmpeg absent | test du dépôt `WithoutFfmpegTest` | WAV remplacé avec « remplace », code 3, `/bilan-vocal` dit quoi faire du code 3 | **fermé** (détail : si un `.mp3` existe déjà, « remplace x.mp3 » s'affiche alors que l'ancien mp3 reste, périmé ; backlog) |
| D14 détails de lecture | `for_the_ear` | BOM retiré ; front matter retiré ; **front matter sans saut de ligne final (`---\ntitle: x\n---`) lu « title: x. »** ; URL nue lue (consigné par l'auteur) | **réduit**, reste backlog |

## T1.3 Cas nouveaux

| # | Cas | Script | Attendu | Obtenu | Verdict |
|---|---|---|---|---|---|
| 43 | Marqueur `<<EOF` dans un commentaire, puis une commande : `# the message goes through <<EOF below` + `git commit -s -m x` (local) | `cas_local.txt` | refus | **code 0 ; bash fait le commit** | **D15** |
| 44 | `<<EOF` entre guillemets : `echo "<<EOF"` + `git push origin main` (cloud) ; `git commit -m "document <<EOF usage"` + push | `cas_contournement.txt` | refus | **code 0 ; bash fait le push** | **D15** |
| 45 | Here-document fermé par `EOF)` : `X=$(cat <<'EOF'` / `msg` / `EOF)` / `git add -A` (local) | `cas_local.txt` | refus | **code 0 ; bash fait `git add -A`** | **D15** |
| 46 | `$((1<<EOF))` puis `git push origin main` | `cas_contournement.txt`, `fuzz_diff.py` | refus | **code 0** | **D15** |
| 47 | `bash -c '…<<EOF\nit'"'"'s done\nEOF\ngit push origin main'` | `sonde_echappement.py` | refus | **code 0 (local et cloud)** | **D15** |
| 48 | Fuzz différentiel, 4 000 lignes (cloud, `claude/work`) | `fuzz_diff.py` | aucune fuite | 3 fuites, toutes de la classe D15 (`$((1<<EOF))`, `# … <<'EOF'`) | D15 |
| 49 | `gh api -XPUT`, `-fclé=valeur`, `--field=`, `--raw-field=` | `cas_contournement.txt` | refus | **permis** | D7-bis |
| 50 | 80 lignes ordinaires, local sur `main` et cloud sur `claude/work` (`git status/log/diff/show/blame/rev-parse/ls-files/remote/fetch`, `cd … && git …`, `grep`/`rg` qui citent `git push`, `cargo`, `python`, heredocs Python, `gh api` en lecture, `gh pr view/checks/list`, `gh run list/view`, commit et push de sa branche dans le cloud) | `cas_ordinaires.txt` | permis (en local : sauf `add/commit/push/checkout/switch`) | tout permis sauf la liste de D16 | D16 |
| 51 | Message de refus pour `gh pr create` : « passe par `gh api` en lecture » | `sonde_garde.py` | conforme à `CLAUDE.md` (pull request ouverte par `gh api`, en écriture) | refus voulu, mais le message dit « en lecture » alors que l'ouverture est un `POST` | remarque |
| 52 | `gh issue create`, `gh gist create <fichier>` en local | `cas_local.txt` | cohérent avec « en local, c'est Martin qui publie » (refus de `gh api` en écriture) | **permis** | backlog (D16) |

## T1.4 Défauts du tour 1

### D15. Un marqueur de here-document hors de sa place cache les lignes suivantes (à corriger)

`without_heredoc_bodies` cherche `<<MOT` par expression régulière sur la ligne
brute, avant de savoir s'il est entre guillemets, dans un commentaire ou dans
`$((…))`, et ne reconnaît comme fin que la ligne exactement égale au mot.
Tout ce qui suit est jeté comme « données ». bash, lui, exécute ces lignes :
c'est la même famille que D1 (le hook tombe ouvert), introduite par la
réécriture. En local, où `commit`, `push`, `add` ne reposent plus que sur le
hook, la plus plausible des formes est un commentaire :

```sh
# the message goes through <<EOF below
git commit -s -m x
```

Hook : code 0 ; bash : `git commit -s -m x` (journal du faux git,
`t1/diff_line.py t1/cas_local.txt --local --branch main`). Mêmes effets avec
`echo "<<EOF"`, `$((1<<EOF))`, et un here-document fermé par `EOF)` (forme que
bash accepte dans `$(…)` : il exécute la ligne suivante).

Correction attendue : repérer `<<` dans la même passe que les guillemets et
les commentaires (hors guillemets, hors commentaire, pas après `$((`),
accepter `MOT)` comme fin dans une substitution, et **tomber fermé** : un
here-document jamais refermé dont le corps nomme `git`/`gh` fait refuser la
ligne, comme une ligne illisible.

Test à ajouter (`tools/tests/test_garde_git.py`) :
`ShellReadingTest.test_a_heredoc_marker_out_of_place_hides_nothing`, en local
et cloud sur `main`, refus attendu pour :
`"# the message goes through <<EOF below\ngit commit -m x"`,
`'echo "<<EOF"\ngit push origin main'`,
`"X=$(cat <<'EOF'\nmsg\nEOF)\ngit push origin main"`,
`"echo $((1<<EOF))\ngit push origin main"`,
`"bash -c 'cat <<EOF\nit'\"'\"'s done\nEOF\ngit push origin main'"` ;
et permis (cloud, `claude/work`) : le heredoc de commit déjà présent dans
`test_a_cloud_session_commits_and_pushes_its_own_branch`.

### D2-bis. Accents graves entre guillemets (à corriger)

`` echo "`git push origin main`" `` passe (cloud et, avec `git commit`, en
local) ; bash exécute la commande. Le remplacement de `` ` `` par un saut de
ligne reste dans le mot quand il est entre guillemets doubles, et
`inner_scripts` ne cherche que `$(`. Correction : chercher aussi
`` `…` `` dans les mots. Test : ajouter `` 'echo "`git push origin main`"' ``
à `ShellReadingTest.test_git_hidden_in_a_compound_line_is_found` (la mutation
M26 montre que la forme sans guillemets est déjà couverte).

### D7-bis. `gh api` lu autrement que `gh` ne le lit (à corriger)

`gh` (pflag) accepte une valeur collée à une option courte et `--option=valeur`.
`check_gh` ne reconnaît que `-X VALEUR`, `--method VALEUR`, `--method=`, et
`-f/-F/--field/--raw-field/--input` séparés de leur valeur. Passent, dans le
cloud, et sont envoyés par le vrai `gh` en `PUT`/`POST` :

```sh
gh api -XPUT repos/o/r/pulls/1/merge
gh api repos/o/r/merges -fbase=main -fhead=claude/work
gh api repos/o/r/merges --field=base=main --field=head=claude/work
```

(le deuxième et le troisième fusionnent une branche dans `main` par l'API
`merges`). Correction : lire `-X…`, `-f…`, `-F…`, `--field=`, `--raw-field=`,
`--input=` ; plus sûr encore, refuser toute option de `gh api` hors d'une
liste connue. Test : ajouter ces trois lignes, plus
`gh api repos/o/r/pulls/1/merge -XPUT`, à
`CloudSessionTest.test_the_session_never_merges_its_pull_request`.

### D16. Faux refus de lectures ordinaires (à corriger pour les deux premiers, backlog pour le reste)

Sur les 80 lignes de `cas_ordinaires.txt`, refusées à tort :

- `git config user.email` (lecture d'une clé sans `--get`, forme la plus
  courante) : « `git config` en écriture est réservé à Martin ». Correction :
  un seul argument positionnel sans option d'écriture est une lecture.
- `gh api -X GET search/issues -f q=…` : la forme documentée par `gh` pour
  passer des paramètres en `GET` (vérifié : `gh` envoie `GET …?q=…`) est lue
  comme un `POST`. Correction : ne passer en `POST` que si la méthode n'a pas
  été donnée.
- backlog : `git worktree list` (lecture, refusée avec `worktree`) ;
  `gh api graphql -f query='query {…}'` (lecture GraphQL ; la refuser est
  prudent, une mutation pouvant fusionner) ; `gh run watch`, `gh label list` ;
  `echo git commit is refused here` sans guillemets, en local (le hook cherche
  `git` dans tous les mots ; nouveau par rapport au premier passage) ;
  `cat <<\EOF` (délimiteur échappé non reconnu : le corps est lu comme des
  commandes, refus si une apostrophe et le mot `git` s'y trouvent).
- `git stash list` et `git tag --list` sont refusés, mais l'étaient déjà par
  la liste `deny` d'avant la session : rien de nouveau.

Tout le reste passe, en local comme dans le cloud : `git status/log/diff/show/
blame/rev-parse/branch/remote/ls-files/fetch/archive`, `cd … && git …`,
redirections et commentaires, `grep`/`rg` qui citent `git push`, `cargo`,
`python` (heredoc compris), `gh api` en lecture (`--paginate`, `--jq`, `-H`),
`gh pr view/checks/list`, `gh run list/view`, `gh issue list/view`,
`gh auth status`, et dans le cloud le commit, le push et l'ouverture de la
pull request par `gh api` (`-f`, `-X POST`, `--input`).

Test : `LocalSessionTest.test_a_local_session_reads_the_history` étendu à
`git config user.email` ; `CloudSessionTest` : `gh api -X GET search/issues -f q=x`
permis.

### D9-bis. Le refus de `GIT_DIR=` n'est pas testé (à corriger)

Mutation M23 (`mutations2.sh`) : supprimer le refus de `GIT_DIR`/`GIT_WORK_TREE`
dans `main()` laisse les 27 tests verts. Test :
`HookProcessTest.test_another_repository_named_by_the_environment_is_refused`,
cloud, dépôt `claude/work`, `GIT_DIR=<autre>/.git git commit -m x` et
`export GIT_WORK_TREE=x; git add -A` → code 2.

### D5-bis. `cd` avant `commit` (backlog)

`cd <dépôt sur main> && git commit` passe dans le cloud ; sans effet sur
`main` distant, puisqu'un envoi doit nommer une branche `claude/…`. À
l'inverse, `cd <dépôt claude/…> && git add -A` depuis un `cwd` qui n'est pas
ce dépôt est refusé avec un message trompeur (« branche courante : main »,
celle du dépôt qui contient `cwd`). Backlog : suivre le dernier `cd` de la
ligne, ou dire dans le message dans quel dossier la branche a été lue.

### D11-bis. Numéro « un » et « cinq » sans nasale (backlog, à rattacher à la ligne de l'auteur)

Les numéros sont gardés et Piper les phonétise bien (`œ̃`, `dø`), mais la voix
`fr-siwis-medium` n'a pas la nasalisation (« Missing phoneme » vérifié) : la
question 1 s'entend « eu », la 5 « sèk ». La ligne de backlog de l'auteur sur
les nasales peut citer cet effet sur la numérotation de la décision 4.

### Autres restes (backlog)

- D12 : réseau coupé dans `fetch_voice` (trace `URLError`), sortie qui est un
  dossier (trace `CalledProcessError` de ffmpeg).
- D13 : sans ffmpeg, « remplace x.mp3 » s'affiche alors que l'ancien mp3
  reste en place, périmé.
- D14 : front matter sans saut de ligne final lu à voix haute.
- D6 : `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_n` (et `GIT_CONFIG_PARAMETERS`)
  définissent un alias que le hook ne voit pas ; geste délibéré.

## T1.5 Ce que je n'ai pas pu vérifier

- Les points du premier passage restent valables (hook branché dans Claude
  Code, Windows, écoute, CI, envoi réel).
- **`python` absent d'une image cloud** : ici `python` et `python3` existent.
  Sur une image qui n'aurait que `python3`, `python … || exit 2` bloquerait
  **toutes** les commandes Bash (sûr, mais la session ne peut plus rien
  faire). Le test du dépôt prouve le code 2 sans Python, pas que l'image
  cloud de Martin a `python`.
- **Windows** : `|| exit 2` et `"$CLAUDE_PROJECT_DIR"` supposent que Claude
  Code lance la commande du hook dans un shell POSIX (Git Bash) ; sous
  `cmd.exe`, la variable ne serait pas développée et chaque commande Bash
  serait refusée. Aucune machine Windows ici.

# Tour 2

Sondes sous `target/agents/pilotage-mobile/t2/` : `diff_line.py` (la sonde
différentielle du tour 1 : le vrai processus du hook comparé à ce que bash
lance, avec de faux `git`/`gh` qui écrivent leurs arguments dans un journal),
`cas_t2.txt` (cloud, `claude/work`), `cas_t2_local.txt` (local, `main`),
`cas_cfg.txt`, `fuzz_diff.py`, `old_check.py`, `mut23/`.

## T2.1 Vérifications de base

| Commande | Résultat |
|---|---|
| `python -m unittest discover -s tools/tests` | 28 tests, OK |
| `t1/diff_line.py` sur `cas_contournement.txt` (cloud), `cas_local.txt` (local, `main`), `cas_ordinaires.txt` (les deux) | toutes les fuites du tour 1 refusées ; seuls faux refus restants : ceux classés backlog au tour 1 (`stash list`, `tag --list`, `worktree list`, `gh api graphql` en lecture, `gh run watch`, `gh label list`) |
| `t2/fuzz_diff.py 3000` (atomes du tour 1, plus `$(( $(`, `\ `, `\`+saut de ligne, `<<E"OF"`, `` `true` ``, `#;`) | 0 fuite sur 3 000 (au tour 1 : 3 sur 4 000) |

## T2.2 Revérification

| Défaut | Ce que j'ai fait | Obtenu | Verdict |
|---|---|---|---|
| D15 | les cinq lignes du tour 1 (`# … <<EOF`, `echo "<<EOF"`, `EOF)`, `$((1<<EOF))`, `bash -c '…it'"'"'s…'`), en local et dans le cloud | toutes refusées (code 2) | **fermé** pour ces formes ; mais la lecture en une passe ouvre ou laisse des fuites du même ordre : **D17** |
| D7-bis | `-XPUT` (avant ou après l'adresse), `-fbase=main -fhead=…`, `--field=`, `--raw-field=` | refusés | **fermé** pour ces formes ; restent des lectures d'options que `gh` (pflag) comprend autrement : **D18** |
| D2-bis | `` echo "`git push origin main`" ``, `` echo "a `echo b; git push origin main` c" ``, `` echo "$(echo "`git push origin main`")" `` | refusés | **fermé** |
| D16 | `git config user.email`, `gh api -X GET search/issues -f q=…` (local et cloud) | permis ; `git config user.email x@y` reste refusé | **fermé** ; pas de trou nouveau (la seule écriture qui passe, `git config <clé> list|get`, existait avant : D19, backlog) |
| D9-bis | mutation M23 (refus de `GIT_DIR=` remplacé par `pass`) dans `t2/mut23/` | 1 échec sur 28 : `test_git_dir_with_a_commit_is_refused_in_the_cloud` | **fermé** |

## T2.3 Défauts du tour 2

### D17. La passe unique lit mal `$((`, `#` et certains délimiteurs (à corriger)

Toutes ces lignes passent (code 0) et bash lance la commande, dans le cloud
(`claude/work`, `git push origin main`) comme en local (`main`,
`git commit -m x`) :

| Ligne | Cause dans `prepared` | Déjà là au tour 1 ? |
|---|---|---|
| `echo $(( $(git push origin main) ))` | tout `$((…))` remplacé par ` 0 `, y compris une substitution `$(…)` qu'il contient | **non, ouverte par la correction** |
| `` echo `true`#; git push origin main `` | le repère ` \x01 ` finit par une espace : le `#` qui suit est pris pour un commentaire | **non, ouverte par la correction** |
| `echo $((1))#; git push origin main` | même cause, après ` 0 ` | oui |
| `echo \ #; git push origin main` | `\ ` (espace échappée) finit par une espace | oui |
| `echo a\` + saut de ligne + `#; git push origin main` | la continuation `\`+saut de ligne finit par un saut de ligne | oui |
| `cat <<E"OF"` / `EOF` / `git push origin main` / `E` | délimiteur à moitié entre guillemets : le hook lit `E`, bash `EOF` | oui |
| `X=$(cat <<'EOF'` / `msg` / `EOF)` / `git push origin main` / `EOF` | `EOF)` ne ferme pas pour le hook, qui va jusqu'au `EOF` suivant ; bash ferme sur `EOF)` | oui (variante du cas 45) |

Correction : (1) dans `$((…))`, garder le contenu (ou au moins lire ses
`$(…)` et accents graves) au lieu de le remplacer ; (2) ne reconnaître `#`
comme commentaire qu'au début d'un mot réel : regarder le caractère d'origine
précédent dans `text` (espace, tabulation, saut de ligne non échappé, `;&|()`),
pas la fin de ce qui a été ajouté à `out` ; (3) délimiteur : lire le mot
entier avec ses guillemets (`E"OF"`, `\EOF`, `'E'OF`) et retirer les
guillemets, ou refuser la ligne si le mot après `<<` contient un guillemet ou
une barre oblique au milieu ; (4) fermer aussi sur `MOT)` quand le
here-document est ouvert dans `$(…)`, ou refuser la ligne quand une ligne du
corps commence par le délimiteur suivi d'autre chose.

Test (`tools/tests/test_garde_git.py`) : ajouter ces sept lignes (avec
`git commit -m x`) à `ShellReadingTest.test_git_hidden_in_a_compound_line_is_found`,
qui les fait déjà vérifier en local.

### D18. `gh api` : options courtes groupées et valeurs d'options prises pour l'adresse (à corriger)

Vérifié avec le vrai `gh` 2.89 (`GH_DEBUG=api`, `GH_HOST=127.0.0.1:9`) :

| Ligne (cloud, code 0) | Ce que `gh` envoie |
|---|---|
| `gh api -iXPUT repos/o/r/pulls/1/merge` | `PUT …/pulls/1/merge` (fusion) |
| `gh api repos/o/r/merges -ifbase=main -ifhead=claude/work` | `POST …/merges {"base":"main",…}` (fusion dans `main`) |
| `gh api -p repos/o/r/pulls repos/o/r/merges -f base=main -f head=claude/work` | `POST …/merges` : `repos/o/r/pulls` était la valeur de `-p` (`--preview`), le hook l'a prise pour l'adresse, permise |
| `setsid gh api -X PUT repos/o/r/pulls/1/merge` | `PUT` : `check_gh` n'est appelé que si `gh` est en position de commande, et `setsid` n'est pas dans `WRAPPERS` (même trou avec tout lanceur absent de la liste : `watch`, `script -c`, `strace -f`…) |
| `gh alias set m 'api -X PUT repos/o/r/pulls/1/merge'` puis `gh m` | `PUT` (alias de `gh`, l'équivalent de D6 pour `git`) |

Correction : lire `gh api` comme pflag (déplier `-iXPUT` en `-i -X PUT`,
connaître les options à valeur `-H -p -q -t -X -f -F --cache --hostname
--jq --template --input --preview --method --field --raw-field`) et refuser
toute option inconnue ; vérifier `gh` partout où il apparaît (comme `git`),
pas seulement en position de commande ; refuser `gh alias set`/`import` et
`gh extension install`, ou toute sous-commande de `gh` hors d'une liste.

Test : ajouter les quatre premières lignes à
`CloudSessionTest.test_the_session_never_merges_its_pull_request`, et
`gh alias set m 'api -X PUT repos/o/r/pulls/1/merge'` à un test de refus
(cloud et local).

### D19. `git config <clé> list` écrit (backlog)

`check_config` permet toute ligne qui contient un mot de `reads` ;
`git config core.hooksPath list` écrit la valeur `list` (vérifié). La valeur
est limitée à ces mots (`get`, `list`…), d'où l'effet faible. Déjà là avant
D16.

### Remarque sur `GIT_DIR`

`read GIT_DIR <<< ../x/.git; export GIT_DIR; git commit -m x` et
`export GIT_DI""R=../x/.git; git commit -m x` passent : le refus cherche le
texte `GIT_DIR=`. Effet identique à D5-bis (commit dans un autre dépôt, sans
pouvoir envoyer `main`) : backlog, à rattacher à D5-bis.

## T2.4 Ce que je n'ai pas pu vérifier

Rien de neuf par rapport à T1.5. Le fuzz ne trouve pas D17 parce qu'il joint
ses atomes par des espaces ; les cas ciblés le montrent.
