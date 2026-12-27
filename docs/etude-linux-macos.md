# Étude — livrer la fenêtre sous Linux et sous macOS

Faite le 27 décembre 2026, à la demande de Martin. Elle ne change aucun
code : elle dit ce qui marche déjà, ce qui manque, ce que cela coûte, et
propose un ordre. Les tâches vivent dans le bloc E de
`docs/feuille-de-route.md`. Le téléphone est écarté (Martin, 27 décembre
2026).

## En bref

| | Linux | macOS |
|---|---|---|
| Le code | la fenêtre s'ouvre et dessine déjà (essai ci-dessous) | compile et passe ses tests en CI ; jamais vu tourner avec PDFium |
| Ce qui manque | 1 session de code, 1 session de paquets | 1 session de code, 1 session de paquet signé |
| Coût | aucun | 99 $ par an à Apple, pour une ouverture sans avertissement bloquant |
| Distribution conseillée | AppImage et `.deb` sur la page des versions ; Flathub ensuite, à part | `.dmg` signé sur la page des versions, puis Homebrew ; **pas** le Mac App Store |
| Licence à changer | non | non, tant qu'on reste hors du Mac App Store |

Ordre : Linux pour la 1.0 (gratuit, vérifiable en partie dans le cloud),
macOS après la 1.0 (décision de Martin, 27 décembre 2026).

## Linux

### Ce qui a été essayé
Le 27 décembre 2026, dans un conteneur Ubuntu 24.04 (x86-64), sur `main`
(`239dfbf`), avec la vraie bibliothèque PDFium (`chromium/8044`) :

- la fenêtre compile, s'ouvre et affiche les 12 pages de
  `tests/fixtures/mixed12.pdf` ; son processus de rendu tourne à part.
  Écran virtuel, une seule ouverture : ni clic, ni enregistrement, ni
  comparaison avec Windows ;
- `cargo test -p fyp-app` : 124 tests réussis, 1 échec. Le test qui fait
  dépasser son plafond de mémoire à PDFium réussit : c'est une première
  sous Linux, où la CI ne télécharge pas PDFium ;
- l'échec, reproduit à chaque essai, est
  `an_encrypted_document_is_drawn_again_after_a_restart`. Il attend la
  disparition d'un processus tué ; sous Linux, celui-ci reste inscrit
  (« zombie », vu dans `ps`) jusqu'à ce que la fenêtre le relève, à la
  demande suivante. Il ne travaille plus : c'est le test qui est à
  adapter, a priori pas l'application.

### Ce qui manque avant de livrer
1. Arrêter le processus de rendu quand la fenêtre meurt pendant un dessin
   (backlog technique).
2. Finir le gardien de la mémoire : mémoire partagée, numéro de processus
   réattribué (backlog technique).
3. Ouvrir un lien web : hors de Windows, `open_in_browser`
   (`app/src/main.rs`) refuse toujours. Le module employé sous Windows
   amène sous Linux un client D-Bus visé par des avis de sécurité, ignorés
   dans `deny.toml` parce qu'aucun de nos builds ne le compile. Le choix
   du remplaçant est une décision de la session.
4. Donner PDFium à la CI sous Linux, et un moyen de piloter la fenêtre :
   les scripts de `tools/ui_smoke/` passent par le port de débogage de
   WebView2, que le moteur web de Linux (WebKitGTK) n'offre pas.
5. Les paquets eux-mêmes : `tools/package_app.py` s'arrête hors de Windows.

### Quel paquet
- **AppImage** : un seul fichier, à double-cliquer, sans installation. Il
  emporte ses bibliothèques, d'où 70 Mo et plus, et se construit sur le
  plus vieux système visé ([Tauri][t-appimage]).
- **`.deb`** : pour Debian, Ubuntu et dérivés ; léger, il s'appuie sur le
  WebKitGTK du système.
- Aucun des deux ne se met à jour seul : l'utilisateur retélécharge.
- **Flathub** : le « magasin » de Linux, sans frais trouvés, qui porterait
  les mises à jour. Mais ses [règles][flathub] sur l'IA nous concernent
  directement, le code étant écrit avec Claude :
  - tout code produit par IA doit être déclaré, avec son étendue ; le
    relecteur peut refuser pour ce motif, sans autre examen ;
  - le fichier de fabrication (« manifeste ») ne doit contenir **rien**
    d'écrit ou d'aidé par une IA ;
  - une IA ne peut ni ouvrir la demande, ni répondre aux relecteurs.

  Flathub [interdisait][flathub-avant] ces logiciels jusque vers
  septembre 2026 ; la règle peut encore bouger. Un humain, Martin ou un contributeur, devrait donc
  faire cette partie lui-même, sans garantie. **La 1.0 ne doit pas en
  dépendre.**

## macOS

### Ce qui manque avant de livrer
1. Un plafond de mémoire pour le processus de rendu : aujourd'hui aucun
   (backlog technique).
2. Arrêter ce processus si la fenêtre meurt pendant un dessin, comme sous
   Linux : seul Windows le garantit.
3. Ouvrir un lien web : refusé, comme sous Linux.
4. Les habitudes du Mac : le zoom au clavier et la sélection multiple ne
   connaissent que Ctrl (`zoom.ts`, `main.ts`), pas Cmd ; l'ouverture d'un
   PDF depuis le Finder est à vérifier, le Mac ne passant pas le fichier
   comme Windows.
5. Un vrai Mac pour l'essai final. Le robot de GitHub sait construire et
   tester sur Mac, pas juger la fenêtre.
6. Plus tard, avec les modules (bloc C) : Wasmtime fabrique du code en
   mémoire, ce qui demande une autorisation déclarée dans l'application
   signée (`allow-jit`). La fenêtre n'embarque pas encore l'hôte des
   modules.

### Signer : les 99 $
Pour qu'un Mac ouvre sans barrage un logiciel téléchargé, il faut le signer
avec un certificat « Developer ID », puis le faire contrôler par un robot
d'Apple, la « notarisation ». Apple précise que [ce n'est pas la validation
de l'App Store][notar]. Le certificat [demande une adhésion][devid], à
[99 $ par an][prix].

- **Gratuité** : Apple [en dispense][dispense] les associations reconnues,
  écoles et administrations, **pas les particuliers**. Il faudrait une
  association, ce qui n'en vaut pas la peine pour ce seul motif.
- **Nom visible** : une adhésion personnelle est au nom légal de
  l'adhérent. Sur l'App Store, il est affiché comme vendeur ; il figure
  aussi, à notre connaissance, dans le certificat Developer ID.
- **Sans payer** : le `.dmg` reste possible, mais l'utilisateur doit aller
  dans Réglages, « Confidentialité et sécurité », « [Ouvrir quand
  même][ouvrir] ». C'est lui apprendre à passer outre une alerte de
  sécurité, l'inverse de ce que promet le projet. Homebrew [refuse][brew]
  aussi ce qui oblige à contourner cette protection.

### Mac App Store : non
1. **La licence.** La GPL interdit d'ajouter des restrictions à celles
   qu'elle pose ; la Free Software Foundation a jugé en [2010][fsf] que les
   règles de l'App Store en ajoutent. Apple impose encore une licence
   [non transférable][minterms], là où l'AGPL permet de redonner le
   logiciel. L'AGPL-3.0 a la même interdiction (articles 7 et 10).
2. **Les modules.** Une application du Mac App Store [ne peut pas
   installer de code qui ajoute des fonctions][review] (2.4.5, iv). C'est
   le bloc C.
3. **Rien ne l'exige** : hors du magasin, aucun de ces deux points ne
   s'applique.

## La licence : ne rien changer

- Hors du Mac App Store, rien dans la signature ni dans la notarisation ne
  demande de changer l'AGPL.
- S'il fallait un jour y entrer, la voie serait une permission ajoutée à
  l'AGPL (article 7), avec l'accord de tous les auteurs. VLC est
  [revenu sur iPhone en 2013][vlc] sous une double licence, dont la MPL.
- L'historique ne montre aujourd'hui que des commits de Martin et de
  Claude : l'accord serait simple à réunir, il le sera moins après de
  premières contributions. Ce n'est pas une raison d'ajouter une
  permission dont personne n'a besoin.
- Les 620 paquets de `Cargo.lock`, toutes plateformes comprises, sont sous
  licences permissives ou MPL-2.0, à part les nôtres : rien n'y bloque
  Linux ni macOS.

Ceci est une lecture de textes publics, pas un avis de juriste.

## Décisions

1. **macOS : après la 1.0** (Martin, 27 décembre 2026). Rien à payer à
   Apple tant que le logiciel n'a pas d'utilisateurs ; les tarifs et règles ci-dessus seront à revérifier.
2. **Flathub**, encore ouvert : qui écrit le manifeste et parle aux relecteurs ?
   Rien ne presse, la 1.0 n'en dépend pas.

[t-appimage]: https://v2.tauri.app/distribute/appimage/
[flathub]: https://docs.flathub.org/docs/for-app-authors/requirements
[flathub-avant]: https://github.com/flathub-infra/documentation/commit/43e6e1579eee941dcd645c49a7fa9db95c47bc7b
[notar]: https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution
[devid]: https://developer.apple.com/support/developer-id
[prix]: https://developer.apple.com/help/account/membership/program-enrollment
[dispense]: https://developer.apple.com/help/account/membership/fee-waivers/
[ouvrir]: https://support.apple.com/en-us/102445
[brew]: https://docs.brew.sh/Acceptable-Casks
[fsf]: https://www.fsf.org/blogs/licensing/more-about-the-app-store-gpl-enforcement
[minterms]: https://www.apple.com/legal/internet-services/itunes/dev/minterms/
[review]: https://developer.apple.com/app-store/review/guidelines/
[vlc]: https://www.videolan.org/press/ios2out.html
