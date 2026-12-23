# Accès à Internet

| Service | Quand | Ce qui part | Couper |
|---|---|---|---|
| `geocoding-api.open-meteo.com` | Tu cherches ta ville : une demande après chaque pause de frappe, dès deux lettres | Le texte tapé dans cette recherche | Réglages, Vie privée |
| `api.open-meteo.com` | Une ville est choisie, au plus toutes les 15 minutes | Coordonnées arrondies à deux décimales | Idem, ou « Oublier ma ville » |
| `i.ytimg.com` (YouTube) | Coupé au départ. Stream Tube lit une vidéo : une demande par vidéo, jusqu'à huit si elle échoue | L'identifiant de la vidéo | Réglages, Vie privée, « Miniatures de Stream Tube » |
| `github.com`, qui renvoie vers son serveur de fichiers | Au lancement puis toutes les 30 minutes, version installée seulement | Rien de personnel : une demande de la dernière version, puis de l'installateur s'il est plus récent | Réglages, Système, « Mises à jour automatiques » |
| `accounts.google.com` (dans ton navigateur), `oauth2.googleapis.com`, `gmail.googleapis.com`, `www.googleapis.com` | Seulement si tu ajoutes un compte Google : à la connexion, puis toutes les 3 minutes tant qu'un widget Mails ou Drive est affiché, et quand tu te sers des fenêtres Mails et Drive | La clé d'accès du compte. Pour les widgets : expéditeurs, objets, dates, noms de fichiers et place occupée. Un contenu n'est lu que si tu ouvres le mail ou le fichier. Ce que tu envoies, et le texte cherché dans les widgets Mails et Drive, partent chez Google | Réglages, Comptes, « Retirer » |

Les images distantes d'un mail restent bloquées jusqu'à ce que tu cliques sur « Afficher » : leurs serveurs voient alors l'adresse Internet du PC.

Les fenêtres Mails et Drive utilisent WebView2, le moteur de Microsoft livré avec Windows, qui peut contacter Microsoft pour ses propres besoins.

Rien d'autre, et aucune statistique de Lucarne. Comme tout site, Open-Meteo, YouTube, GitHub et Google voient l'adresse Internet du PC.
