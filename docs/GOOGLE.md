# Connecter Gmail et Google Drive

Google demande que chaque application soit inscrite. Lucarne n'a pas d'inscription commune : chacun crée la sienne, gratuitement, une seule fois. Elle sert ensuite à tous ses comptes.

1. Ouvre [console.cloud.google.com](https://console.cloud.google.com/), puis crée un projet « Lucarne ».
2. Active [Gmail API](https://console.cloud.google.com/apis/library/gmail.googleapis.com) et [Google Drive API](https://console.cloud.google.com/apis/library/drive.googleapis.com).
3. Remplis l'[écran d'accord](https://console.cloud.google.com/auth/overview) : type **Externe**, ton adresse comme contact. Puis, dans « Audience », choisis **Publier l'application**. En mode test, Google oublie la connexion au bout de 7 jours.
4. Crée un [client OAuth](https://console.cloud.google.com/auth/clients) de type **Application de bureau**, et télécharge son fichier JSON.
5. Dans Lucarne : Réglages, Comptes, « Choisir le fichier JSON », puis « Ajouter un compte ».

Au moment de l'accord, Google prévient que l'application n'est pas validée : c'est la tienne. Coche les deux cases, mails et fichiers.

Depuis la version 1.2.0, Lucarne ouvre, trie et envoie les mails, et gère les fichiers : un compte ajouté avant doit être autorisé à nouveau, une seule fois, avec le bouton **Autoriser**.

Ne partage pas le fichier JSON, et ne le mets pas dans le projet.
