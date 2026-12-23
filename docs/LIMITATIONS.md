# Limites

## Pas encore fait
- Widget Studio et bibliothèque de widgets.
- Anglais et espagnol, plusieurs écrans, dock à gauche ou à droite.
- Pastilles et icônes de notification, dépôt de fichiers sur le dock, dossiers dans la grille.
- Accessibilité aux lecteurs d'écran. Programme non signé : Windows peut afficher un avertissement.

## Comportements connus
- Le verre montre le fond d'écran flouté, pas les fenêtres derrière. Un fond qui ne remplit pas l'écran donnera un verre décalé.
- « Afficher le bureau » (Win+D) peut cacher les widgets.
- Les widgets se posent par-dessus les icônes du bureau situées au même endroit.
- La boule à neige ne s'anime qu'une vingtaine de secondes après un survol.
- La pause des alertes et le Bluetooth ouvrent la page de Windows : aucun réglage direct officiel n'est utilisé.
- Barre Windows cachée : ses icônes de notification près de l'heure sont inaccessibles. Si l'Explorateur la remet, Lucarne la recache.
- Caché, le dock revient quand la souris touche le bas de l'écran, sur toute la largeur, sauf devant une application en plein écran.
- Retirer du dock une application toujours épinglée dans Windows ne la retire pas de Windows.
- Le gardien ne tourne que si la barre Windows est masquée ; sinon, un plantage ne relance pas Lucarne.

## Nettoyage et saisie sur le bureau
- Le nettoyage ne touche ni les dossiers de Windows, ni ceux qui demandent les droits administrateur.
- Les jeux recréent leurs shaders : le premier lancement peut saccader ou durer plus longtemps.
- Sur le bureau, taper une lettre ne sélectionne plus l'icône qui commence par elle, sauf si le réglage est coupé. Seules les lettres sans accent et le pavé numérique ouvrent la recherche.

## Image de l'île
Sans image fournie par l'application, une fenêtre réduite, en pause ou protégée contre la copie ne montre que l'icône de l'application.

## Barre des tâches et temps de lecture

- Les icônes près de l'heure ne sont accessibles qu'en montrant la barre de Windows un instant.
- Pas encore dans le dock : dépôt de fichier sur une icône, progression des téléchargements, tâches propres à chaque application (par exemple « Nouvelle fenêtre privée »).
- Une application qui ne donne pas son temps (Stream Tube) a un temps compté par Lucarne, faux après un saut dans la vidéo ou si Lucarne démarre en cours de lecture. Sa durée totale reste inconnue.

## Temps lu à l'écran et flèche du dock (22 décembre 2026)

- Le temps d'une application qui le tait n'est connu que si sa fenêtre n'est pas réduite et que le temps y est écrit. Un saut dans la vidéo fenêtre réduite n'est pas vu.
- La flèche ne montre pas les programmes absents du menu Démarrer ni les programmes protégés.

## Miniatures de Stream Tube (22 décembre 2026)

- L'icône de l'application reste affichée sans Internet, si l'historique de Stream Tube est coupé, ou si le titre affiché diffère de celui de l'historique.
- Une nouvelle version de Stream Tube peut ranger son historique autrement : l'icône revient alors.

## Version 1.0.0 (22 décembre 2026)

- L'installateur n'est pas signé : Windows peut afficher « Windows a protégé votre ordinateur ».
- Il demande un processeur x86-64-v2, que Windows 11 exige déjà.
- Les réglages d'une version portable sont repris si elle est ouverte, ou si l'installateur est à côté de son dossier `data`.
- Désinstaller en effaçant les réglages garde le fond d'écran créé par Lucarne si celui d'avant n'existe plus.
- Son de l'île : agit sur l'application entière (tous les onglets d'un navigateur) ; le curseur affiché dans la page ne bouge pas.

## Mails et Drive

- Gmail et Google Drive seulement pour l'instant. Les fenêtres reprennent l'organisation de Gmail et de Drive, pas toutes leurs fonctions : ni libellés personnels, ni filtres, ni réglages de partage. Les documents Google s'ouvrent dans le navigateur. Les fenêtres Mails et Drive demandent WebView2, présent dans Windows 11.
- Relevé toutes les 5 minutes, 8 lignes par compte.
