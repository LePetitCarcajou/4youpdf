# Reprendre sur le PC : ordre de passage et commandes prêtes à coller

Écrit le 10 décembre 2026, mis à jour le 27 décembre 2026 à la clôture du
palier v0.6.1. Les versions 0.5.1 et 0.6.0 sont publiées : leurs étapes
sont retirées de cette page.

Le principe : **publier la 0.6.1 avant d'ouvrir quoi que ce soit de
nouveau**. On ne passe à une étape que quand la précédente est finie et
que le robot de la CI (le programme qui revérifie tout sur GitHub) est
vert.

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
3. **Le palier v0.6.1 solde la dette des modules** (la signature est
   passée en v0.6.2 le 27 décembre 2026) : compiler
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

Ces quatre commandes doivent finir sans `FAILED` ni `error`.

## Étape 2 — Publier la 0.6.1

Quand la pull request de clôture est fusionnée, que la CI de `main` est
verte et que les vérifications du PC sont remplies
(`docs/sessions/v0.6.1-cloture-rapport.md`, § 8) :

```powershell
git switch main
git pull --ff-only origin main
python tools\check_version.py --tag v0.6.1
```

La dernière commande doit répondre `0.6.1`. Alors seulement, le tag, qui
déclenche la publication :

```powershell
git tag -a v0.6.1 -m "v0.6.1: user protection"
git push origin v0.6.1
```

Vérifier sur la page Releases de GitHub que les fichiers s'appellent
`4YouPDF_0.6.1_…`, puis mettre en tête de ses notes le paragraphe « À
faire si… » du CHANGELOG : elles sont écrites par un robot, qui ne le
reprend pas. Ne fusionner la pull request #36 (signature des
modules) qu'après.

## Ensuite

- Créer la clé de signature du projet (question 5), avant de fusionner la
  pull request #36. Télécharger `minisign-…-win64.zip` depuis la page
  officielle (<https://github.com/jedisct1/minisign/releases>), l'extraire
  et ouvrir PowerShell dans son dossier `x86_64`, où est `minisign.exe`,
  puis (version 2 ou plus récente ; `-E` demande une clé Ed25519, la seule
  que le logiciel lise) :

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
  (`crates/fyp-host/src/signature.rs`), dans la pull request #36.
- Fusionner la pull request #36, signature des modules (session v0.6.1-B,
  questions 3 et 4), une fois la clé publique ajoutée à cette pull request.
  Fusionnée avant, elle ferait refuser même le module de fusion par
  `fyp run`, sauf avec `--allow-unsigned`.
- Signer le module de fusion, une fois la clé publique dans le code :

  ```powershell
  python tools\build_modules.py
  python tools\sign_modules.py --minisign <dossier>\minisign.exe --secret-key $HOME\cles-4youpdf\4youpdf.key --public-key $HOME\cles-4youpdf\4youpdf.pub
  cargo run -p fyp-cli -- modules plugins
  ```

  La dernière commande doit dire « signé par le projet ». Chaque nouvelle
  construction du module demande une nouvelle signature.
- Les autres sessions du palier v0.6.2 : la fin de v0.6.1-G
  (avertissement pour un PDF signé), sur le PC ;
  `copie-partielle-ressources` dans le cloud. Puis la clôture et le tag
  v0.6.2.
- Puis la rampe v0.7.0 (nouveau visuel), sur le PC : `/session v0.7.0-A`,
  puis B, C et la clôture (`docs/sessions/v0.7.0-*.md`). L'ordre des
  versions suivantes est dans `docs/feuille-de-route.md`, § 5.

## Si quelque chose bloque

Copier le message d'erreur entier dans le fil du projet. Pour donner à
une nouvelle discussion l'état complet du dépôt :

```powershell
powershell -ExecutionPolicy Bypass -File tools\etat_depot.ps1
```
