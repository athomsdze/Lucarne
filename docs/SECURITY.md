# Sécurité

- Aucun droit administrateur, pilote, service ni code injecté dans un autre programme.
- Installation : `%LOCALAPPDATA%\Programs\Lucarne`, réglages dans `%LOCALAPPDATA%\Lucarne`, un raccourci, une entrée de désinstallation et, si demandé, le lancement avec Windows dans `HKCU`.
- Le visualiseur écoute seulement la sortie audio. Rien n'est enregistré ni envoyé.
- Le micro et la caméra ne sont pas ouverts : les témoins lisent ce que Windows note déjà.
- Le code `unsafe` est limité à `sys-windows`, chaque bloc est justifié.
- La barre Windows n'est masquée qu'après l'écriture du marqueur et le démarrage du gardien.
- L'installateur contient tout : aucun téléchargement, aucun script. La désinstallation rétablit Windows avant de retirer quoi que ce soit, et s'arrête si elle n'y arrive pas.
- Mises à jour : l'annonce puis l'installateur viennent de GitHub. Rien n'est lancé sans notre signature ECDSA P-256, la bonne empreinte et un numéro plus récent. La clé privée n'est ni dans le projet ni sur GitHub.
- Comptes Google : connexion dans le navigateur (OAuth avec PKCE, retour sur `127.0.0.1`), droits `gmail.modify` et `drive`. Lucarne n'appelle aucune suppression définitive : « Supprimer » met à la corbeille. L'identité OAuth et les clés sont dans `google.dat`, chiffré par Windows pour ce compte. « Retirer » efface la clé du PC ; l'accord se coupe aussi sur la page de sécurité du compte Google.
- Fenêtres Mails et Drive : un programme à part, avec WebView2. La page n'a jamais la clé d'accès ; elle passe par une liste fermée de demandes. Un mail s'affiche nettoyé, dans un cadre sans script. Seuls les fichiers donnés par l'utilisateur partent, seuls ceux téléchargés s'ouvrent, et Windows les marque comme venant d'Internet.
- Pas encore faits : signature du programme, `cargo audit`, `cargo deny`, relecture extérieure.
