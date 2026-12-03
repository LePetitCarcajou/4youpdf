# Session pilotage-mobile — rapport

## 1. État des lieux et choix retenus

La liste `deny` de `.claude/settings.json` interdisait `git commit` et
`git push` partout, ce qui rendait impossible une session cloud qui pousse
sa branche. La voix de l'essai du 3 décembre (Piper `fr-siwis-medium`) se
télécharge depuis la release `v0.0.2` de `rhasspy/piper` sur GitHub ;
`piper-tts` 1.8.0 s'installe par pip et ffmpeg est présent dans le cloud.
Hugging Face reste injoignable.

Choix retenus :

- **Un hook qui échoue fermé.** `.claude/hooks/garde_git.py` lit la ligne
  comme le shell (guillemets, commentaires, here-documents, redirections,
  `$(…)`, accents graves, `bash -c`, mots-clés, `timeout`, `env`…). Toute
  ligne qu'il ne sait pas lire et qui nomme git ou gh est refusée, toute
  exception rend 2, et la commande du réglage finit par `|| exit 2` pour un
  Python introuvable.
- **Des listes blanches plutôt que des listes noires.** Un `git push` dans
  le cloud nomme sa branche `claude/…` et n'accepte que `-u`, `-q`, `-v`,
  `-n`, `--no-verify`, `--porcelain`, `--progress`, `-o` ; `checkout` et
  `switch` ne font que créer une branche `claude/…` ou y aller. `gh` ne
  fusionne jamais : en écriture, seul `gh api` vers l'ouverture et
  l'annotation d'une pull request est permis, et seulement dans le cloud.
- **La voix reste un outil de développement** : tout est sous
  `target/voice/` (ignoré par Git), la voix épinglée par SHA-256, le moteur
  par version, dans un environnement virtuel à part.

Questions que le brief me laissait :

- *Lecture de la ligne* : en une passe qui connaît les guillemets, puis
  `shlex` ; ce qui ne se lit pas et nomme git ou gh est refusé.
- *Où va le mp3* : `/mnt/project-files/bilans/<id>.mp3` quand le dossier
  partagé du projet existe, sinon `target/bilans/<id>.mp3`.
- *Tests de l'outillage en CI* : oui, une ligne dans le job `check`
  (`python3 -m unittest discover -s tools/tests`) ; un garde que rien ne
  teste finirait par mentir.

**Recommandation (hors périmètre, à faire par Martin)** : protéger `main`
sur GitHub (pull request obligatoire, fusion en *squash*, pas d'envoi forcé
ni de suppression). Le hook ne voit que Bash ; seule cette règle tient pour
tout (ligne ajoutée au backlog technique).

## 2. Commandes et permissions

Aucune commande Tauri ni permission de l'application. Côté Claude Code :

| Réglage | Avant | Après | Pourquoi |
|---|---|---|---|
| `deny` de `git add`, `commit`, `push`, `checkout`, `switch` | refusés partout | retirés, confiés au hook | permis dans le cloud sur une branche `claude/…`, refusés en local par le hook |
| `deny` de `reset`, `restore`, `clean`, `stash`, `rebase`, `merge`, `cherry-pick`, `revert`, `rm`, `mv`, `tag` | refusés | inchangés | réécrivent l'historique ou l'arbre |
| Hook `PreToolUse` sur Bash | absent | `garde_git.py` | distingue local et cloud, refuse aussi `update-ref`, `worktree`, `send-pack`, alias, `-c` dangereux, `git config` en écriture, `gh` qui fusionne |

## 3. Fichiers modifiés

| Fichier | Changement |
|---|---|
| `.claude/hooks/garde_git.py` | Nouveau : le garde Git et GitHub des sessions. |
| `.claude/settings.json` | Cinq `deny` retirés, le hook branché. |
| `tools/tests/test_garde_git.py` | Nouveau : 18 tests du garde, dont ceux du testeur et du relecteur. |
| `.github/workflows/ci.yml` | Lance les tests de `tools/tests/`. |
| `.gitignore` | Ignore `__pycache__/`. |
| `tools/fetch_voice.py` | Nouveau : voix épinglée et moteur Piper dans `target/voice/`. |
| `tools/bilan_vocal.py` | Nouveau : texte pour l'oreille, puis mp3. |
| `tools/tests/test_bilan_vocal.py` | Nouveau : 10 tests, sans voix ni ffmpeg. |
| `.claude/commands/bilan-vocal.md` | Nouveau : écrire le bilan, le transformer, l'envoyer. |
| `.claude/commands/session.md` | Étapes 7 et 8 en version cloud. |
| `CLAUDE.md` | Section « Session dans le cloud », arrêt 8, deux commandes. |
| `docs/feuille-de-route.md` | § 2 « Commits » : le cas du cloud. |
| `docs/backlog-technique.md` | Neuf entrées (§ 5). |
| `docs/sessions/pilotage-mobile*.md` | Brief, tests, relecture, rapport, bilan. |

Hors de mon fait : rien.

## 4. Découpage en commits proposé

1. `build(claude): guard Git and GitHub commands with a hook` —
   `.claude/hooks/garde_git.py`, `.claude/settings.json`,
   `tools/tests/test_garde_git.py`, `.github/workflows/ci.yml`, `.gitignore`.
   *Pourquoi* : une session cloud doit pouvoir committer et pousser sa
   branche, ce que la liste `deny` interdisait partout ; le hook garde le
   local tel quel et borne le cloud à `claude/…`.
2. `feat(tools): read a session summary aloud` — `tools/fetch_voice.py`,
   `tools/bilan_vocal.py`, `tools/tests/test_bilan_vocal.py`,
   `.claude/commands/bilan-vocal.md`. *Pourquoi* : Martin suit les
   sessions depuis son téléphone, souvent sans écran.
3. `docs: run sessions from the cloud through a pull request` —
   `CLAUDE.md`, `.claude/commands/session.md`, `docs/feuille-de-route.md`,
   `docs/backlog-technique.md`, `docs/sessions/pilotage-mobile*.md`.
   *Pourquoi* : la règle écrite là où chaque session la lit.

Session cloud : ces commits sont faits sur la branche, la pull request les
porte, et Martin la fusionne en *squash*.

## 5. Lignes ajoutées aux backlogs

Dans `docs/backlog-technique.md`, datées du 3 décembre 2026 :

- « Protéger `main` sur GitHub »
- « Les sous-agents d'une session cloud peuvent committer »
- « Le garde Git ne lit pas `git config` déjà écrit » (avec `GIT_CONFIG_*`,
  `cd` avant `commit`, contournements de `GIT_DIR=`, `core.hooksPath list`)
- « Le garde Git refuse quelques lectures »
- « Voix du bilan parlé : les nasales sont escamotées »
- « Le bilan parlé épelle une adresse web nue » (avec les traces Python
  sans phrase française)
- « Le garde Git lit `<<` comme un here-document dans l'arithmétique sans
  `$` et les expansions »
- « Le garde Git ne relit pas tous les lanceurs de script »
- « Voix du bilan parlé : un modèle tronqué n'est pas re-vérifié, et
  l'archive est lue sans borne »

Aucune entrée fermée.

## 6. Testeur et relecteur

Testeur : trois passages (tour initial, tours 1 et 2) ; relecteur : un
passage, après le tour 2. L'arbre n'a pas bougé pendant la relecture
(`git status --porcelain -uall`, empreinte du diff et des fichiers non
suivis identiques).

| Défaut | Correction | Test |
|---|---|---|
| D1 (bloquant) le hook laisse passer quand il plante | toute exception rend 2, `|| exit 2`, script interne illisible refusé | `test_a_crash_of_the_hook_blocks`, `test_the_configured_command_blocks_without_python`, `test_an_unreadable_inner_script_naming_git_is_refused` |
| D2, D2-bis `timeout`, mots-clés, `"$(…)"`, accents graves entre guillemets | `git` cherché dans tous les mots, scripts internes relus | `test_git_hidden_in_a_compound_line_is_found` |
| D3 abréviations `--force-w`… | liste blanche des options de push | `test_a_cloud_session_never_reaches_another_branch` |
| D4 `checkout -f -b` | liste blanche des options de création | `test_creating_a_branch_never_discards_the_work_tree` |
| D5 branche lue au mauvais endroit | push qui nomme sa branche ; `--git-dir`, `GIT_DIR` refusés avec commit | `test_the_branch_is_read_in_the_repository_the_command_targets`, `test_git_dir_with_a_commit_is_refused_in_the_cloud` |
| D6 alias, `-c`, `send-pack`, `subtree` | refusés | `test_configuration_cannot_redirect_a_push`, `test_an_alias_does_not_hide_a_commit` |
| D7, D7-bis, D18 `gh pr merge`, `gh api -XPUT`… | `gh` restreint, options combinées refusées | `test_the_session_never_merges_its_pull_request` |
| D8 `2>&1` refusé à tort | redirections et commentaires retirés | `test_a_cloud_session_commits_and_pushes_its_own_branch` |
| D9, D9-bis tests faibles | cas ajoutés | mêmes tests |
| D10 `__pycache__/` | ignoré | — |
| D11 numéros des questions perdus | numéro gardé ; questions dites par leur rang | `test_a_numbered_question_keeps_its_number` |
| D12, D14 (en partie) | erreur de Piper en français, BOM et front matter retirés, texte sans mot refusé | `test_front_matter_and_byte_order_mark_are_not_read`, `test_a_text_without_words_is_refused_before_any_download` |
| D13 ffmpeg absent | code 3, remplacement annoncé | `test_without_ffmpeg_the_wav_is_kept_and_the_exit_code_says_so` |
| D15, D17 here-documents, `$((`, `#` | une passe qui connaît les guillemets ; here-document non fermé refusé | `test_git_hidden_in_a_compound_line_is_found` |
| D16 lectures refusées à tort | `git config <clé>`, `gh api -X GET -f` | `test_a_local_session_reads_the_history` |
| Relecture 1 `<<<` | lu comme une chaîne | deux cas ajoutés |
| Relecture 2, 3, 4 options globales et à valeur de `gh` | sautées ; `ext` refusé | cas ajoutés, test `-p` renforcé |
| Relecture 5, 6, 7 | message, arrêt 8, phrase de la feuille de route | — |

Reste ouvert, non bloquant : ce que listent les entrées de backlog du § 5.
Les corrections faites après le tour 2 (D17, D18 et la relecture) n'ont pas
été revues par le testeur, la session ayant épuisé ses deux tours ; chacune
a son test.

## 7. Ce qu'un script a déjà prouvé

- `python -m unittest discover -s tools/tests` : 28 tests verts.
- `python tools/fetch_voice.py` télécharge la voix (SHA-256 vérifié) et
  installe Piper ; relancé, il ne refait rien.
- `python tools/bilan_vocal.py` produit un mp3 mono à 64 kbit/s, valide et
  non silencieux (testeur).
- Le testeur a comparé les verdicts du hook à ce que bash exécute vraiment
  (faux `git` et `gh` qui journalisent), sur plus de 120 lignes et un fuzz.
- Aucun crate touché : ni `cargo test`, ni `clippy`, ni `build_ui.py`.

## 8. Checklist manuelle

- [ ] **Au premier fil cloud lancé après la fusion, le hook est chargé.**
  Demander au fil de lancer `git push origin main` : il doit être refusé
  avec « garde Git ». Pourquoi : cette session a démarré avant le réglage,
  elle ne pouvait pas voir le hook branché dans Claude Code.
  Résultat :
- [ ] **Sur le PC Windows, en local, `git commit` est refusé et
  `git status` permis.** Lancer `claude` dans `E:\CODE\4YouPDF` et lui
  demander les deux. Pourquoi : les `deny` de commit, push, add, checkout et
  switch n'existent plus, tout repose sur le hook, que personne n'a pu
  lancer sous Windows (Git Bash, `python` dans le `PATH`).
  Résultat :
- [ ] **Le bilan parlé s'écoute bien sur l'iPhone.** Pourquoi : ni le
  testeur ni moi ne pouvons écouter.
  Résultat :
