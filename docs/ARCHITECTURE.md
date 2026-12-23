# Architecture et contrats (phase 1)

Écrit avant le code. L'état réel est dans `PROGRESS.md`. `<App>` désigne le nom du produit, à choisir par l'auteur ; il vivra dans une seule constante.

## Programmes

| Crate | Rôle | Durée de vie | Budget |
|---|---|---|---|
| `core-portable` | Logique pure, sans Windows, sans `unsafe` | bibliothèque | – |
| `sys-windows` | Seul endroit qui appelle Windows et contient du `unsafe` | bibliothèque | – |
| `app` | Dock, barre, île, widgets, visualiseur, recherche, grille | résident | ≤ 48 Mo |
| `guardian` | Remet Windows en état si `app` disparaît | résident | ≤ 1 Mo |
| `setup` | Installe, met à jour et désinstalle ; contient les deux programmes | à la demande | – |

Dépendances permises : `app`, `guardian` et `setup` → `sys-windows` → `core-portable`. Jamais l'inverse. `guardian` n'active que la partie « restauration » de `sys-windows`.

## Modules de `core-portable`

| Module | Contenu | Borne |
|---|---|---|
| `dock` | Courbe de grossissement, ordre, épinglage, placement dans les 3 positions | 128 entrées |
| `catalog` | Liste des applications, ajout et retrait, tuile de secours | 4 096 entrées |
| `search` | Recherche floue, calculs, unités | 5 résultats affichés |
| `expr` | Interpréteur des widgets | profondeur 32, 2 000 pas, texte 1 Ko |
| `package` | Lecture et contrôle des `.widget` | 5 Mo, 64 fichiers, 20 Mo décompressés |
| `sign` | SHA-256 et Ed25519 | – |
| `audio` | FFT 2048, 64 bandes, temps fort | tampons fixes |
| `scene` | Dessin des 12 scènes dans une image fournie | aucune allocation par image |
| `theme` | Accent, contraste, couleurs dominantes | – |
| `config` | Réglages, profils, migrations | fichier de 1 Mo au plus |
| `grid` | Placement des widgets S, M, L | 64 widgets par écran |
| `cache` | LRU plafonné en octets | images : 6 Mo au total |
| `ipc` | Messages entre programmes | 64 Ko par message |
| `restart` | Règle de relance du Guardian | 3 en 10 minutes |

## Applications : installées avant ou plus tard

Il n'existe **aucune liste d'applications dans le code**.

1. Au démarrage, `catalog` lit `shell:AppsFolder`, qui réunit applications classiques et empaquetées.
2. `sys-windows` s'abonne aux changements du menu Démarrage et de ce dossier. Une rafale est regroupée pendant 2 s, puis la liste est relue et comparée.
3. Une nouvelle entrée apparaît dans la grille et la recherche, avec une proposition discrète d'ajout au dock. Elle n'est jamais ajoutée sans accord.
4. L'identité est l'`AppUserModelID`, sinon le chemin de l'exécutable. Une mise à jour ne crée donc pas de doublon tant que cette identité ne change pas.
5. Toute fenêtre ouverte figure dans le dock, même si son application est inconnue du catalogue (programme portable).
6. Icône : celle de Windows, sinon celle de la fenêtre ou de l'exécutable, sinon la tuile à initiale.
7. Application désinstallée : son épingle est retirée à la relecture suivante.

À vérifier en phase 2 : les notifications de changement couvrent-elles bien les applications empaquetées ? Sinon, relecture à l'ouverture de la grille ou de la recherche.

## Fils d'exécution de `app`

| Fil | Attend | Présent |
|---|---|---|
| Interface | `GetMessage` | toujours |
| Musique et indicateurs | événements GSMTC et système | si île, barre ou widget concerné |
| Audio | événement WASAPI | si visualiseur visible |
| Travail | file d'attente bornée (icônes, météo, photos) | arrêté après 60 s sans tâche |

Pile de 256 Ko au plus. Aucun fil ne se réveille par sondage permanent. Les fils ne touchent jamais une fenêtre : ils envoient un message au fil d'interface.

## Rendu

Une seule image de travail, partagée par toutes les fenêtres et dimensionnée sur la plus grande. Chaque fenêtre a la taille de son contenu. Le fond flouté du verre est calculé une fois à taille réduite, puis partagé.

## Fichiers

Dans `%LOCALAPPDATA%\<App>\` : `config.toml`, `profiles\`, `themes\`, `widgets\`, `state\`, `logs\` (2 Mo au plus). Écriture atomique : fichier temporaire, vidage sur disque, puis remplacement. Chaque fichier porte `schema_version`. Un fichier illisible est mis de côté, jamais effacé.

## Restauration de Windows

`state\restore.json` est écrit et vidé sur disque **avant** toute modification du système :

| Champ | Exemple |
|---|---|
| `schema_version` | `1` |
| `taskbar_state` | valeur d'origine de `ABM_GETSTATE` |
| `desktop_icons_visible` | `true` |
| `wallpaper` | chemin d'origine par écran, si le profil l'a changé |
| `window_transitions` | fenêtres dont l'animation est suspendue |

Seuls `schema_version` et `taskbar_state` existent aujourd'hui ; chaque ajout augmentera la version. L'absence du fichier signifie « arrêt voulu » pour le Guardian.

Restauration idempotente : la lancer deux fois donne le même résultat. Déclencheurs : arrêt normal, `panic`, fin de session, Ctrl+Alt+Q, Guardian, `--restore-system`. Le fichier n'est supprimé qu'après relecture confirmant l'état rétabli.

## Ordre de la phase 2 (dock seul)

1. Compiler un programme vide et mesurer sa mémoire de base.
2. Écrire Guardian et restauration **avant** de masquer la barre Windows.
3. Dock : fenêtres, icônes, verre, grossissement, menus, aperçus.
4. Essais Genie et flou système ; repli documenté si l'essai échoue.
5. Mesurer, puis montrer le vrai dock à l'auteur.

La barre Windows ne sera masquée sur ce PC qu'après une restauration testée et l'accord de l'auteur.
