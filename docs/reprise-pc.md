# Reprendre sur le PC : ordre de passage et commandes prêtes à coller

Écrit le 10 décembre 2026, dans le cloud, pendant que le PC de Martin est
éteint. État de `main` à ce moment : pull requests #1 à #11 et #13
fusionnées (#12 fermée sans fusion, remplacée par #11). La version du
workspace est 0.5.0 ; rien n'est encore tagué au-delà de `v0.5.0`.

Le principe : **publier 0.5.1 puis 0.6.0 avant d'ouvrir quoi que ce soit
de nouveau**. Chaque étape ci-dessous se fait dans l'ordre ; on ne passe
à la suivante que quand la précédente est poussée et que le robot de la
CI (le programme qui revérifie tout sur GitHub) est vert.

Toutes les commandes se collent dans **PowerShell**, ouvert dans le
dossier du dépôt.

## Questions tranchées

Martin a répondu « oui à tout » le 10 décembre 2026 : chaque
recommandation ci-dessous est une décision, reportée dans son brief.

1. **La lecture des signets entre dans la version 0.5.1.** Le code de la
   session v0.6.0-A a été fusionné avant celui de C1 : on ne peut pas
   publier 0.5.1 sans lui. Recommandé : l'accepter et le dire dans le
   CHANGELOG (décision 9 de `docs/sessions/v0.5.1-cloture.md`).
2. **Ouvrir un lien web** : par le module officiel de Tauri, appelé
   seulement depuis Rust (recommandé, `docs/sessions/v0.6.0-B.md`), ou
   par un appel fait main.
3. **Le prochain palier, v0.6.1, solde la dette des modules** : compiler
   un module avec des plafonds, puis signer les modules
   (`docs/sessions/v0.6.1-A.md` et `v0.6.1-B.md`). Recommandé : oui, en
   admettant les deux petites bibliothèques que nomment ces briefs
   (`wasmparser`, déjà présente par Wasmtime, et `minisign-verify`, sans
   aucune dépendance).
4. **Ces deux sessions peuvent tourner dans le cloud dès maintenant**,
   mais leur pull request n'est fusionnée qu'après les tags v0.5.1 et
   v0.6.0, pour que chaque version ne contienne que ce qu'elle annonce.
   Recommandé : oui.
5. **Une seule clé de signature, la tienne**, gardée sur ton PC et sur
   une clé USB, jamais en ligne. Recommandé : oui.
6. **Le miroir Codeberg** : un robot de GitHub pousse une copie à chaque
   fusion (recommandé, `docs/sessions/miroir-codeberg.md`), ou tu
   pousses toi-même. Il te demande de créer un compte Codeberg et un
   jeton, faisables depuis le téléphone.

## Étape 0 — Remettre le PC à jour (une fois)

```powershell
Set-Location E:\CODE\4YouPDF
git status --short
```

Cette commande ne doit **rien** afficher. Si elle affiche des fichiers,
s'arrêter et demander à Claude avant d'aller plus loin. Sinon :

```powershell
git switch main
git pull --ff-only origin main
git log --oneline -1
rustup update stable
python tools\fetch_pdfium.py
python tools\fetch_ui_tools.py
python tools\fetch_corpus.py
python tools\build_modules.py
cargo deny --version
```

Si la dernière ligne répond « commande inconnue » :
`cargo install cargo-deny --locked` (environ cinq minutes).

## Étape 1 — Vérifier que tout est vert avant de toucher à quoi que ce soit

```powershell
cargo test -p fyp-core -p fyp-cli -p fyp-host
cargo test -p fyp-app
python tools\build_ui.py
cargo deny check
```

Ces quatre commandes doivent finir sans `FAILED` ni `error`. La première
règle au passage la checklist manuelle de la session C1 (le
comportement de `fyp` sous Windows) : si elle est verte, il n'y a rien à
faire de plus pour C1.

Puis la vérification à la main que C1 avait laissée, pour en être sûr
(facultatif) :

```powershell
cargo run -q -p fyp-cli -- merge tests\fixtures\minimal.pdf -o $env:TEMP\essai.pdf
cargo run -q -p fyp-cli -- merge tests\fixtures\minimal.pdf -o $env:TEMP\essai.pdf
cargo run -q -p fyp-cli -- merge tests\fixtures\mixed12.pdf -o $env:TEMP\essai.pdf --force
Get-ChildItem -Force $env:TEMP | Where-Object Name -like '.essai.pdf*'
Remove-Item $env:TEMP\essai.pdf
```

Attendu : la première écrit, la deuxième refuse (« existe déjà … --force »),
la troisième remplace, l'avant-dernière n'affiche rien.

## Étape 2 — Session v0.5.1-C2 : la fenêtre écrit sans rien perdre

Dans le dossier du dépôt, lancer Claude Code (`claude`), puis taper :

```
/session v0.5.1-C2
```

Quand elle a fini : faire la checklist manuelle de son rapport
(`docs\sessions\v0.5.1-C2-rapport.md`, cases « Résultat : »), puis :

```powershell
powershell -ExecutionPolicy Bypass -File ..\4YouPDF-patches\v0.5.1-C2\commits.ps1
git push
```

Attendre que la CI soit verte sur GitHub.

## Étape 3 — Clôture de v0.5.1, puis le tag

Dans Claude Code : `/clear`, puis

```
/session v0.5.1-cloture
```

Checklist manuelle, puis :

```powershell
powershell -ExecutionPolicy Bypass -File ..\4YouPDF-patches\v0.5.1-cloture\commits.ps1
git push
```

CI verte, puis le tag, qui déclenche la publication :

```powershell
git tag -a v0.5.1 -m "v0.5.1: isolated rendering, safe writes"
git push origin v0.5.1
```

Vérifier sur la page Releases de GitHub que les fichiers s'appellent
`4YouPDF_0.5.1_…`.

## Étape 4 — Session v0.6.0-B : les signets et les liens dans la fenêtre

Elle a besoin de la réponse à la question 2 ci-dessus. Dans Claude Code :
`/clear`, puis

```
/session v0.6.0-B
```

Checklist manuelle (ouvrir pour de vrai une adresse web), puis :

```powershell
powershell -ExecutionPolicy Bypass -File ..\4YouPDF-patches\v0.6.0-B\commits.ps1
git push
```

## Étape 5 — Clôture de v0.6.0, puis le tag

`/clear`, puis `/session v0.6.0-cloture`. Checklist, puis :

```powershell
powershell -ExecutionPolicy Bypass -File ..\4YouPDF-patches\v0.6.0-cloture\commits.ps1
git push
```

CI verte, puis :

```powershell
git tag -a v0.6.0 -m "v0.6.0: outline and links"
git push origin v0.6.0
```

## Étape 6 — Ensuite

- Fusionner les pull requests du palier v0.6.1 préparées dans le cloud
  (questions 3 et 4), s'il y en a.
- Créer la clé de signature du projet (question 5), une fois la session
  v0.6.1-B fusionnée. Télécharger `minisign-…-win64.zip` depuis la page
  officielle (<https://github.com/jedisct1/minisign/releases>), l'extraire
  et ouvrir PowerShell dans son dossier `x86_64`, où est `minisign.exe`, puis
  (version 2 ou plus récente ; `-E` demande une clé Ed25519, la seule que le
  logiciel lise) :

  ```powershell
  New-Item -ItemType Directory -Force $HOME\cles-4youpdf | Out-Null
  .\minisign.exe -G -E -p $HOME\cles-4youpdf\4youpdf.pub -s $HOME\cles-4youpdf\4youpdf.key
  Get-Content $HOME\cles-4youpdf\4youpdf.pub
  ```

  `minisign` demande deux fois un mot de passe : en choisir un long et le
  garder dans un gestionnaire de mots de passe. Perdu, il ne se retrouve
  pas, et la clé ne sert plus à rien.

  Copier le dossier `cles-4youpdf` sur une clé USB rangée à part. Ne
  jamais le mettre dans le dépôt ni l'envoyer à qui que ce soit, à Claude
  non plus. Seule la dernière commande affiche quelque chose à partager :
  les deux lignes de `4youpdf.pub`, la clé publique. La seconde commence
  par `RW` ; elle ira dans `PROJECT_KEY`
  (`crates/fyp-host/src/signature.rs`), par une petite session.
- Signer le module de fusion, une fois la clé publique dans le code :

  ```powershell
  python tools\build_modules.py
  python tools\sign_modules.py --minisign <dossier>\minisign.exe --secret-key $HOME\cles-4youpdf\4youpdf.key --public-key $HOME\cles-4youpdf\4youpdf.pub
  cargo run -p fyp-cli -- modules plugins
  ```

  La dernière commande doit dire « signé par le projet ». Chaque nouvelle
  construction du module demande une nouvelle signature.
- Puis la rampe v0.7.0 (nouveau visuel), sur le PC : `/session v0.7.0-A`,
  puis B, C et la clôture (`docs/sessions/v0.7.0-*.md`). L'ordre des
  versions suivantes est dans `docs/feuille-de-route.md`, § 5.

## Si quelque chose bloque

Copier le message d'erreur entier dans le fil du projet. Pour donner à
une nouvelle discussion l'état complet du dépôt :

```powershell
powershell -ExecutionPolicy Bypass -File tools\etat_depot.ps1
```
