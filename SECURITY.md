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
- Un module tiers s'exécute en WebAssembly sans accès au disque, au réseau
  ni aux autres modules, sauf permission déclarée dans son manifeste et
  accordée par l'utilisateur.
- Aucune télémétrie, aucune connexion sortante sans action explicite.
- L'hôte ne lance un module que s'il porte la signature du projet, vérifiée
  sans réseau, sauf en mode développeur (`--allow-unsigned`), demandé à
  chaque exécution. La clé du projet n'est pas encore dans le logiciel :
  d'ici là, aucun module n'est accepté hors de ce mode. Le catalogue, dont
  les modules seront signés et le code source public, n'existe pas encore
  (ADR 0003).

Voir `docs/adr/0003-securite-modules.md` pour le modèle complet.
