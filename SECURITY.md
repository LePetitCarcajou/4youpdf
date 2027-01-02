# Sécurité

## Signaler une vulnérabilité

N'ouvrez pas d'issue publique. Utilisez le signalement privé de GitHub :
« Report a vulnerability » dans l'onglet Security du dépôt
(<https://github.com/LePetitCarcajou/4youpdf/security/advisories/new>). Le
rapport n'est lisible que des mainteneurs ; le correctif est préparé puis
publié avec vous, dans un avis de sécurité qui vous crédite. Indiquez :
description, fichier PDF de reproduction si possible, impact.

Nous accusons réception sous 7 jours et publions un correctif de façon
coordonnée avec vous.

## Ce que le projet garantit

- Le noyau est en Rust sans `unsafe` : un PDF malformé peut échouer, jamais
  corrompre la mémoire, ni planter hors des cas de mémoire épuisée nommés
  plus bas. Chaque nuit, la CI fuzze l'ouverture
  complète d'un document, les filtres, le parseur d'objets, la lecture
  rapide de l'en-tête, le contrat des modules et les fonctions WASI de
  l'hôte (`fuzz/README.md`) ; ce qui reste hors de portée est dans
  `docs/backlog-technique.md`.
- Ouvrir, décrire, réécrire ou modifier un PDF ne demande pas plus de
  mémoire, par document ouvert, qu'un multiple borné de sa taille plus une
  constante de quelques gigaoctets au pire : un petit fichier qui se déploie
  sans fin est refusé par une erreur, ou lu dans la borne. La lecture des
  signets et des liens, la fusion et le découpage suivent la même règle ;
  pour ces deux derniers, dans la fenêtre comme dans la ligne de commande.
- Le temps que prend un PDF piégé est moins bien tenu que sa mémoire. Ce
  que coûte la décompression d'un flux, puis de tous ceux qui portent la
  structure du fichier, est borné depuis la 0.6.2. Ce qu'une opération lit
  (pages, liens, signets, extraction, fusion, réécriture) l'est depuis la
  0.6.3 : un petit fichier fabriqué exprès est lu ou refusé en quelques
  secondes au plus, un gros peut durer plus longtemps, à proportion de sa
  taille.
  Une fusion compte une limite par fichier, un découpage une par partie :
  couper un tel fichier en milliers de parties peut encore occuper le
  logiciel longtemps (`docs/backlog-technique.md`).
- Un fichier fait de quelques pages d'un document (extraction, suppression,
  découpage, fusion d'une partie) ne garde pas ce qui ne tenait qu'aux
  pages laissées : valeurs de champs de formulaire, texte de la structure
  balisée, signets, destinations nommées, annotations. Les pièces jointes
  et les scripts du document entier n'y sont pas repris, ceux de ses
  signets compris. Limites connues, qui restent dans le fichier : ses
  métadonnées (titre, auteur, XMP) ; le titre d'un signet qui ne menait à
  aucune page ; ce
  qui est sur une page gardée, même invisible à l'écran (calque masqué,
  texte hors cadre). Quand le fichier range les images, les polices et les
  dessins de ses pages dans une liste commune (certains scanners et
  certaines imprimantes PDF le font), chaque page gardée ne garde que ceux
  que son contenu emploie. **Exception : une page que 4YouPDF ne sait pas
  lire jusqu'au bout** (contenu abîmé, ou compressé en LZW, ancien procédé
  que le noyau ne décode pas) garde toute sa liste, donc peut-être une image
  ou un texte d'une autre page ; la ligne de commande nomme ces pages, la
  fenêtre pas encore. Quand le document est trop gros pour que ses pages
  soient lues en entier, elles gardent aussi leur liste, avec le même
  avertissement. Dans des fichiers inhabituels, un dessin que la page nomme
  sans le montrer, ou qui porte le même nom que celui qu'elle montre, peut
  rester sans avertissement. Restent aussi les préfixes de
  numérotation des pages et les noms des calques
  (`docs/backlog-technique.md`, `docs/backlog-ui.md`).
- 4YouPDF dit qu'un PDF porte une signature électronique, et que ce qu'il
  écrit n'est pas couvert par elle. Il ne vérifie aucune signature : il ne
  dit pas qu'elle est bonne. Un fichier annoncé sans signature peut en
  contenir une, rangée hors des endroits prévus par la norme.
- Un module tiers s'exécute en WebAssembly sans accès au disque, au réseau
  ni aux autres modules, sauf permission déclarée dans son manifeste et
  accordée par l'utilisateur.
- 4YouPDF n'envoie aucune télémétrie et n'ouvre aucune connexion ; un lien
  web n'est confié au navigateur du système que sur un bouton. Sous Windows,
  les connexions que WebView2, le composant de Microsoft qui affiche la
  fenêtre, ouvrait de lui-même sont coupées, par des réglages que Microsoft
  ne documente pas : vérifié pour une version de WebView2 et une minute et
  demie d'observation (`docs/charte.md`, promesse 2).
- L'hôte ne lance un module que s'il porte la signature du projet, vérifiée
  sans réseau, sauf en mode développeur (`--allow-unsigned`), demandé à
  chaque exécution. Le catalogue, dont les modules seront signés et le
  code source public, n'existe pas encore (ADR 0003).

Voir `docs/adr/0003-securite-modules.md` pour le modèle complet.

## Ce que le projet ne garantit pas

Le code de 4YouPDF est écrit par une IA (Claude Code) et relu par des IA,
sous la direction du mainteneur. Aucun expert humain ne l'a relu et aucun
audit de sécurité indépendant n'a eu lieu. Les garanties ci-dessus reposent
sur des tests, du fuzzing et des relectures automatiques, décrits dans
`docs/feuille-de-route.md` (§ 2). Une relecture ou un signalement venu de
l'extérieur est bienvenu, par la voie indiquée en tête de cette page.
