---
description: Écrire le bilan parlé d'une session et le transformer en mp3 que Martin écoute sur son téléphone
argument-hint: <id de session, ex. v0.5.1-C>
---

Bilan parlé de la session **$ARGUMENTS**. Martin l'écoute sur son
téléphone, souvent sans écran sous les yeux, puis répond en dictant.

## 1. Le texte, écrit pour l'oreille

Relis `docs/sessions/$ARGUMENTS-rapport.md` (et la relecture, les tests,
la pull request s'il y en a une). Écris `docs/sessions/$ARGUMENTS-bilan.md`
en français, de 250 à 450 mots, soit deux à trois minutes d'écoute :

- **Ouvre sur le résultat**, en une phrase : ce qui marche maintenant, ou
  ce qui bloque.
- **Ce qui a été fait**, en trois ou quatre phrases, dites comme à un
  collègue au téléphone. Pas d'identifiant de code, de chemin, de nom de
  commande ni de numéro de commit : « la commande qui ouvre un fichier »,
  pas `open_document`. Les nombres en toutes lettres quand ils sont courts.
- **Ce qui a cassé ou reste ouvert**, franchement, en une ou deux phrases.
- **Les décisions qui attendent Martin**, numérotées et formulées comme des
  questions simples, chacune avec ta recommandation : « Première
  question : est-ce qu'on garde la voix actuelle ? Je recommande oui, parce que… ».
  Martin répondra « oui pour la un, pour la deux je préfère… ». S'il n'y en
  a aucune, dis-le.
- **Ce qu'il doit faire**, s'il y a quelque chose : relire et fusionner la
  pull request, allumer son PC pour une session Windows…
- **Termine par la suite prévue**, en une phrase.

Des phrases courtes, un paragraphe par idée, pas de tableau ni de liste
imbriquée : le script ne lit que le texte, la mise en forme est perdue.
Écris les questions en prose, par leur rang : « Première question : … »,
« Deuxième question : … ». La voix escamote les nasales, et « un » ou
« cinq » écrits en chiffres s'entendraient mal ; Martin répondra quand même
« oui pour la deux ». Pas d'adresse web : elle serait épelée. La voix est française : le script
réécrit à la française les mots anglais de sa table `PRONUNCIATIONS`
(« GitHub », « 4YouPDF », « pull request »…). Évite les autres mots
anglais, ou ajoute-les à la table quand Martin les entend mal prononcés.

## 2. Le mp3

```
python tools/bilan_vocal.py docs/sessions/$ARGUMENTS-bilan.md <sortie>
```

La sortie est `/mnt/project-files/bilans/$ARGUMENTS.mp3` si le dossier
`/mnt/project-files/` existe (fil d'un projet Claude), sinon
`target/bilans/$ARGUMENTS.mp3`. La première fois, le script télécharge la
voix (`tools/fetch_voice.py`, une minute environ). S'il sort en code 3,
ffmpeg manque : il a gardé un fichier WAV à côté, que tu joins à la place
en le disant. La voix escamote
certains sons nasaux (« on », « an ») : n'essaie pas de les contourner par
l'orthographe.

## 3. L'envoi

- Dans un fil de projet : joins le mp3 à ta réponse à Martin, avec en une
  ligne le lien de la pull request et le nombre de questions qui
  l'attendent.
- Ailleurs : donne le chemin du mp3.

Quand Martin répond en dictant, sa réponse peut être décousue : reformule
chaque décision en une ligne, numérotée comme les questions, et demande-lui
de confirmer seulement si une réponse se lit de deux façons.
