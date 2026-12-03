# Session pilotage-mobile — piloter les sessions depuis un téléphone

**Type** : outillage hors rampe et palier, session unique · **Lancement** :
dans un fil cloud du projet · **Arrêt en phase 1** : non · **Code de
production** : aucun changement (ni `crates/`, ni `app/`, ni `plugins/`).
Aucune dépendance nouvelle du produit ; deux outils de développement,
jamais distribués : le paquet Python `piper-tts` et la voix française
`fr-siwis-medium` de Piper (CC-BY 4.0), tous deux téléchargés à la demande.

## À lire d'abord

- `CLAUDE.md` : « Rôles et déroulé d'une session », « Règles strictes »
  (Git).
- `.claude/settings.json` (liste `deny` des commandes Git) et
  `.claude/hooks/garde_testeur.py` (modèle d'un hook).
- `.claude/commands/session.md`, étapes 7 et 8.
- `tools/fetch_pdfium.py` : modèle d'un téléchargement épinglé par SHA-256.
- `docs/feuille-de-route.md`, § 2 « Commits ».

## Objectif

Martin suit et dirige le développement depuis son iPhone, ordinateur
éteint. Une session lancée dans un fil cloud du projet committe sur sa
propre branche `claude/…`, pousse et ouvre une pull request ; `main` ne
reçoit rien sans que Martin fusionne. À la fin, elle produit un bilan
parlé en mp3 qu'il écoute, et il répond en dictant.

## Décisions déjà prises (Martin, 3 décembre 2026)

1. **Cloud = branche + pull request.** Dans une session cloud
   (`CLAUDE_CODE_REMOTE=true`), `git add`, `git commit` et `git push` sont
   permis sur une branche `claude/…` et nulle part ailleurs ; Martin
   relit la pull request et la fusionne en *squash* avec son
   `Signed-off-by`. En local, rien ne change : Martin committe, pousse et
   tague.
2. **Le garde-fou est un hook, pas une consigne.** La liste `deny` de
   `.claude/settings.json` interdit `git commit` et `git push` partout, y
   compris dans le cloud ; ces commandes passent à un hook `PreToolUse`
   qui distingue local et cloud. Les commandes qui réécrivent l'historique
   ou l'arbre (`reset`, `rebase`, `merge`, `tag`…) restent interdites
   partout.
3. **La voix est Piper `fr-siwis-medium`**, celle de l'essai du
   3 décembre, que Martin a trouvée « très très correcte ». Elle se
   télécharge depuis la release `v0.0.2` de `rhasspy/piper` sur GitHub
   (Hugging Face n'est pas joignable depuis le cloud), épinglée par
   SHA-256, dans `target/voice/`, ignoré par Git.
4. **Un bilan est écrit pour l'oreille** : deux à trois minutes, sans
   identifiant de code ni chemin, les décisions qui attendent Martin
   formulées comme des questions simples et numérotées, pour qu'il puisse
   répondre « oui pour la deux ». Sa version écrite est versionnée à côté
   du rapport (`docs/sessions/<id>-bilan.md`) ; le mp3 ne l'est pas.
5. **Une session touchant `app/` ne se vérifie pas sous Linux** : elle
   attend que le PC Windows de Martin soit allumé.

## Questions laissées à la session

- Comment le hook lit une ligne de commande Bash (opérateurs, `git -C`,
  options globales) ; ce qu'il fait d'une commande qu'il ne comprend pas.
- Où va le mp3 : dossier partagé du projet quand il existe, sinon
  `target/bilans/`.
- Si les outils Python du dépôt méritent un lancement de leurs tests en CI.

## Hors périmètre

- La protection de la branche `main` sur GitHub (réglage du dépôt, que
  Martin fait lui-même ; la session le recommande dans son rapport).
- Une meilleure voix (modèles sur Hugging Face) : backlog.
- L'enchaînement automatique de plusieurs sessions.

## Critère de fin

- Le hook refuse, en local, `git commit`, `git push`, `git add`,
  `git checkout` et `git switch` ; dans le cloud, il permet `add`,
  `commit`, `push` vers une branche `claude/…` et la création d'une telle
  branche, et refuse tout le reste ; des tests unitaires le prouvent.
- `python tools/fetch_voice.py` puis `python tools/bilan_vocal.py <texte>
  <sortie.mp3>` produisent un mp3 français audible dans le cloud.
- `/bilan-vocal <id>` et l'étape cloud de `/session` sont décrits ;
  `CLAUDE.md` et la feuille de route disent la règle.

## Pour le testeur

- Mettre en défaut le hook : commandes enchaînées (`&&`, `;`, `|`,
  sous-shell), `git -C`, `git -c`, variables d'environnement en tête,
  push vers `main` déguisé (`HEAD:main`, `+claude/x:main`, `--force`,
  `--delete`, `--all`, `--mirror`), branche courante détachée ou `main`.
- Mettre en défaut `bilan_vocal.py` : texte vide, très long, caractères
  hors du français, Markdown, ffmpeg absent, voix absente.

## Pour le relecteur

- Que rien hors de l'outillage n'a bougé, et que le local garde
  exactement ses interdictions.

## Après la session (Martin)

1. Écouter le bilan, relire et fusionner la pull request en *squash*.
2. Activer la protection de `main` sur GitHub (voir le rapport).
