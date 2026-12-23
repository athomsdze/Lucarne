# Accès à Internet

| Service | Quand | Ce qui part | Couper |
|---|---|---|---|
| `geocoding-api.open-meteo.com` | Tu cherches ta ville : une demande après chaque pause de frappe, dès deux lettres | Le texte tapé dans cette recherche | Réglages, Vie privée |
| `api.open-meteo.com` | Une ville est choisie, au plus toutes les 15 minutes | Coordonnées arrondies à deux décimales | Idem, ou « Oublier ma ville » |
| `i.ytimg.com` (YouTube) | Coupé au départ. Stream Tube lit une vidéo : une demande par vidéo, jusqu'à huit si elle échoue | L'identifiant de la vidéo | Réglages, Vie privée, « Miniatures de Stream Tube » |
| `github.com`, qui renvoie vers son serveur de fichiers | Au lancement puis toutes les 30 minutes, version installée seulement | Rien de personnel : une demande de la dernière version, puis de l'installateur s'il est plus récent | Réglages, Système, « Mises à jour automatiques » |
| `accounts.google.com` (dans ton navigateur), `oauth2.googleapis.com`, `gmail.googleapis.com`, `www.googleapis.com` | Seulement si tu ajoutes un compte Google : à la connexion, puis toutes les 5 minutes tant qu'un widget Mails ou Drive est affiché | La clé d'accès du compte. Lucarne reçoit expéditeurs, objets, dates, noms de fichiers et place occupée, jamais les contenus | Réglages, Comptes, « Retirer » |

Rien d'autre, et aucune statistique. Comme tout site, Open-Meteo, YouTube, GitHub et Google voient l'adresse Internet du PC.
