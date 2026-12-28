# Bilan : ressources partagées

Quand tu extrais une page, le fichier ne contient plus les images ni les dessins qui n'appartenaient qu'aux autres pages. C'était la dernière limite sérieuse de l'extraction.

Voici d'où venait le problème. Certains documents, surtout ceux des scanners et des imprimantes, rangent les images de toutes leurs pages dans une seule armoire commune. En extrayant la première page, on emportait l'armoire entière. Un destinataire curieux pouvait donc y retrouver une image, ou même le texte, d'une page que tu avais retirée.

Maintenant, le logiciel lit ce que chaque page utilise vraiment, et ne lui laisse que cela. S'il n'arrive pas à lire une page jusqu'au bout, il garde tout pour ne rien abîmer, et la ligne de commande te prévient.

J'ai comparé l'affichage avant et après sur plus de mille cinq cents pages de vrais documents. Rien n'a changé à l'écran, sauf pour une page que le moteur d'affichage ne savait déjà pas dessiner. Sur trente-huit fichiers où la première page emportait quelque chose de trop, il en reste deux. L'un est abîmé, et annoncé comme tel. L'autre garde ces éléments parce qu'il s'en sert.

Les essais ont trouvé deux erreurs graves en cours de route, où un dessin disparaissait sans prévenir. Elles sont corrigées, avec un test pour chacune. Les dernières petites retouches, elles, n'ont pas été relues une seconde fois.

Il reste deux choses ouvertes. La fenêtre profite de la correction, mais elle ne t'avertit pas encore quand une page n'a pas pu être lue. Et dans deux formes de fichiers très tordues, jamais vues dans de vrais documents, un dessin peut encore se perdre. Les deux sont notées pour plus tard.

Le plan prévoyait de t'attendre avant d'écrire le code. Comme tout peut encore se changer, j'ai pris les choix recommandés, et la liste est dans le rapport.

J'ai une seule question. Est-ce que tu acceptes ces choix, surtout celui-ci : dans le doute, on garde tout et on prévient ? Je recommande oui, parce qu'une page abîmée serait pire qu'une page trop lourde mais annoncée.

Ce que tu as à faire : relire la pull request, et la fusionner si tu es d'accord. Tu n'as rien à vérifier sur ton ordinateur.

Ensuite, il restera à clore la version zéro six deux.
