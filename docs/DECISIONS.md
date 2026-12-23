# Décisions

| N° | Décision | Raison | État |
|---|---|---|---|
| 1 | Plafond de 50 Mo appliqué séparément au jeu de travail privé et à la mémoire validée | Lecture la plus cohérente de la section « Budget » | Retenu, à confirmer par l'auteur |
| 2 | `windows` 0.101.0, version exacte épinglée | Dernière version stable au 22/12/2026 | Retenu |
| 3 | Visualiseur affiché avec `SetLayeredWindowAttributes` + `StretchDIBits`, pas `UpdateLayeredWindow` | Évite une image 1080p de 8,3 Mo dans notre mémoire | À prouver en phase 3 |
| 4 | Genie par bandes de miniatures DWM plutôt que par capture d'image | Sans DLL injectée, la fenêtre est déjà réduite quand l'événement arrive ; évite aussi environ 17 Mo temporaires | À prouver en phase 2, repli : échelle |
| 5 | Verre simulé par défaut | Flou système non documenté avec les fenêtres layered | À essayer en phase 2 |
| 6 | Structure du bureau détectée par le style de `Progman`, pas par la version de Windows | Plus fiable selon les sources | Retenu |
| 7 | Studio : contrôles Win32 natifs et dessin maison ; Slint écarté | Clavier et accessibilité déjà fournis par Windows ; licence Slint non permissive | À confirmer en phase 1 |
| 8 | Widget Bourse abandonné : 12 widgets au lieu de 13, aucun appel réseau boursier | Demande de l'auteur | Décidé le 22/12/2026 |
| 9 | Maquettes version 2 validées, valeurs par défaut de la page | « Oui, on part dessus » | Décidé le 22/12/2026 |
| 10 | Aucune liste d'applications dans le code, catalogue lu dans Windows et suivi en direct | Demande de l'auteur : les futures applications doivent marcher | Retenu, notifications à vérifier en phase 2 |
| 11 | Rust 1.100.1, cible `x86_64-pc-windows-gnu`, dans le profil utilisateur | Éditeur de liens fourni avec Rust ; évite les outils Microsoft, bien plus lourds, et les droits administrateur | Installé le 22/12/2026, fixé pour ce projet seulement |
| 12 | Guardian et restauration écrits avant tout masquage de la barre Windows | Sécurité du PC de test pendant les essais | Retenu |
| 13 | Mini-outil `tools/dlltool` écrit pour ce projet | Celui de Rust réclame `as.exe`, absent. Le composant officiel `llvm-tools` pèse 92 Mo, au-delà de l'accord donné. Le format court d'importation faisait planter les programmes au démarrage : format long GNU utilisé | Retenu |
| 14 | Arrêt propre signalé au Guardian par l'absence du marqueur, sans tube nommé | Plus simple et valable même si l'application est tuée | Retenu ; le signal de vie reste à écrire |
| 15 | Dossier de données provisoire `BureauDev` | Nom du produit non choisi | Provisoire |
| 16 | Les applications sont ouvertes par l'Explorateur | Elles ne dépendent pas du dock et lui survivent | Retenu |
| 17 | Animations : réglage à trois valeurs, suivre Windows par défaut ; activées dans la version montrée à l'auteur | Windows les désactive sur ce PC, l'auteur doit pouvoir juger | Choix final à l'auteur |
| 18 | Menu et grille dessinés par le dock, sans menu Windows | Même style que la maquette, et le dock reste vivant pendant qu'ils sont ouverts | Retenu ; accessibilité aux lecteurs d'écran à ajouter |
| 19 | Aperçus par miniatures DWM dans une fenêtre transparente | Essayé avec succès sur ce PC, aucune copie d'image chez nous | Retenu |
| 20 | Nom Lucarne et réglage d'animations propre, activé par défaut | L'auteur a demandé de tout finir d'un coup ; choix conseillés pris par défaut | Appliqué, à confirmer par l'auteur |
| 21 | Réglages dans le programme principal, sans processus à part | Panneau léger, mémoire rendue à la fermeture | Retenu |
| 22 | Icône et manifeste écrits par `build.rs` | Aucun outil Microsoft nécessaire | Retenu |
| 23 | Le visualiseur se cache en silence | Le fond d'écran de l'auteur revient | Retenu |
| 24 | Installateur en scripts lisibles | Simple à vérifier et à retirer | Retenu |
| 25 | Barre Windows : masquage automatique et fenêtre cachée | Avec le seul masquage automatique, elle revenait sous la souris. Toute restauration la remontre d'abord et prévient le dock en cours | Retenu |
| 26 | Épingles suivies depuis Windows, en lecture seule | Demande de l'auteur. Un ajout fait à la main dans le dock est gardé | Retenu, désactivable |
| 27 | Texte dessiné quatre fois plus grand puis réduit, icônes lues en 256 px, visualiseur à la définition de l'écran | L'auteur trouvait le rendu pixelisé | Retenu |
| 28 | Style version 3 : graphite, blanc cassé et ambre | L'auteur trouvait la version 2 enfantine. Les réglages d'avant sont gardés dans `data/dock-avant-style-sobre.json` | À valider par l'auteur |

## 29. Écrire sur le bureau sans écouter le clavier
Les lettres sont prises par `RegisterHotKey` seulement quand le bureau est la fenêtre active, et rendues aussitôt après. Aucun hook clavier, rien n'est enregistré. Un renommage d'icône les rend aussi.

## 30. Nettoyage prudent
Liste fermée de caches connus. Aucun lien suivi, aucun fichier utilisé touché, cache d'une application ouverte laissé, fichiers temporaires de moins d'un jour gardés. Corbeille décochée au départ. Deux clics avant toute suppression. Jamais les cookies, mots de passe ou historiques. Sans droits administrateur, `C:\Windows\Temp` et le cache de Windows Update restent hors de portée.

## 31. Visualiseur par-dessus le fond d'écran
Le fond est relu à la taille de l'écran puis recouvert par la scène. « Marée » ne redessine que les lignes qui changent.

## 32. Toujours une image dans l'île
Si l'application ne donne pas d'image à Windows, Lucarne montre son icône, puis cherche dans sa fenêtre visible la zone qui bouge (deux images à 0,4 s d'écart, 12 essais au plus par titre). L'image reste en mémoire, jamais enregistrée ni envoyée. Pour un navigateur, le titre de la fenêtre doit contenir celui de la vidéo, afin de ne pas montrer un autre onglet.

## 33. Plein écran
La barre du haut réserve sa place : une fenêtre qui couvre tout l'écran est donc en plein écran, même déclarée « agrandie » ou sans titre. La barre et l'île sont cachées immédiatement.

## 34. Outils de la barre des tâches

Le gestionnaire est lancé par `Taskmgr.exe` : un remplaçant installé par l'utilisateur est donc respecté. Lucarne ne s'élève jamais ; « Exécuter en administrateur » passe par la demande de Windows. Redémarrer, éteindre et arrêter une application demandent une confirmation, et l'arrêt du PC n'est pas forcé.

## 35. Temps sans donnée de l'application

Quand une application n'annonce ni position ni durée, Lucarne compte le temps de lecture depuis qu'il voit le titre. Il ne peut pas voir un saut dans la vidéo ni ce qui a été lu avant son lancement.

## 36. Widgets et « Afficher le bureau »

Windows place alors le bureau devant toutes les fenêtres, widgets compris. Tant que le bureau est actif, les widgets se remettent juste au-dessus de lui ; ils retournent derrière les applications ensuite. Le bureau, la vue des tâches et « Exécuter » sont demandés à l'Explorateur (`IShellDispatch5`) : les raccourcis `shell:::` ouvraient une boîte d'erreur.

## 37. Temps lu dans la fenêtre, jamais d'image de la vidéo (remplace 35)

Quand une application ne donne pas son temps, Lucarne lit « 9:43 / 17:54 » dans sa fenêtre avec la reconnaissance de texte de Windows, sans réseau, puis compte seul et relit toutes les 10 secondes. Le texte blanc est isolé si la vidéo gêne la lecture. Un nouveau titre n'est plus supposé partir de zéro : le temps est affiché une fois lu. La capture de la vidéo, essayée puis refusée par l'utilisateur, est retirée : sans miniature fournie, l'île montre l'icône de l'application.
## 38. Applications en arrière-plan

La liste d'icônes tenue par Windows était presque vide sur le PC d'essai. La flèche du dock part donc des programmes allumés de la session, hors Windows, reconnus dans le catalogue et sans fenêtre ouverte. La croix demande une confirmation avant l'arrêt.

## 39. Vraie miniature pour Stream Tube

Stream Tube ne donne que son titre à Windows et ne garde aucune image sur le PC. Avec l'accord explicite de l'utilisateur, Lucarne lit ses trente dernières fiches d'historique (lecture seule, SQLite fourni avec Windows, aucune bibliothèque ajoutée), retrouve la vidéo par son titre exact et charge sa miniature depuis YouTube. L'image reste en mémoire. L'option est coupée pour toute nouvelle installation.

## 40. Un seul fichier d'installation

`Lucarne-Setup.exe` contient les deux programmes et remplace les anciens scripts. La même copie sert à désinstaller. Un fond d'écran créé par Lucarne déménage avec les réglages ; à la désinstallation complète, celui d'avant revient. Le lancement avec Windows est coché mais visible à la première installation.

## 41. Dessin par groupes de colonnes

« Marée » saute les colonnes où il n'y a rien à dessiner et mélange le reste par groupes de 32 points, avec les instructions que Windows 11 exige déjà. L'image reste identique au pixel près.

## 42. Mises à jour déposées sur le PC et signées

`tools/publier.ps1` signe l'installateur (ECDSA P-256) et le dépose dans `%USERPROFILE%\Lucarne\Mises à jour`. Lucarne y regarde une fois par minute, contrôle signature, empreinte et numéro, puis s'installe quand aucun plein écran ni minuteur n'est en cours. Une version qui échoue n'est essayée qu'une fois. La clé privée est chiffrée pour le compte Windows, hors du projet.

## 43. Arrêt du PC

Le démarrage avancé et le BIOS passent par `shutdown.exe`. Le BIOS demande l'accord administrateur de Windows ; il n'est proposé que sur un PC UEFI.

## 44. Mises à jour par GitHub

Les versions sont publiées sur GitHub, avec la même signature qu'avant. Lucarne les cherche au lancement puis toutes les 30 minutes. Le dossier local de la décision 42 marche toujours.

## 45. Gmail et Drive par une seule connexion Google

Demande de l'auteur : plusieurs comptes, sans l'application Google Drive. OAuth plutôt qu'un mot de passe d'application, avec les droits les plus petits (gmail.metadata, drive.metadata.readonly). L'inscription chez Google appartient à chaque utilisateur : ces droits demanderaient sinon une validation payante.

## 46. Fenêtres Mails et Drive avec WebView2

Demande de l'auteur : lire et gérer mails et fichiers dans Lucarne. Un mail est une page web : la dessiner soi-même serait long et moins sûr. WebView2 tourne dans un programme séparé, lancé au clic et fermé avec la fenêtre, pour que le bureau reste léger. Les droits passent à gmail.modify et drive : le glisser-déposer dans un dossier existant et la corbeille le demandent.
