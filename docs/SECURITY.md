# Sécurité

- Aucun droit administrateur, pilote, service ni code injecté dans un autre programme.
- Installation : `%LOCALAPPDATA%\Programs\Lucarne`, réglages dans `%LOCALAPPDATA%\Lucarne`, un raccourci, une entrée de désinstallation et, si demandé, le lancement avec Windows dans `HKCU`.
- Le visualiseur écoute seulement la sortie audio. Rien n'est enregistré ni envoyé.
- Le micro et la caméra ne sont pas ouverts : les témoins lisent ce que Windows note déjà.
- Le code `unsafe` est limité à `sys-windows`, chaque bloc est justifié.
- La barre Windows n'est masquée qu'après l'écriture du marqueur et le démarrage du gardien.
- L'installateur contient tout : aucun téléchargement, aucun script. La désinstallation rétablit Windows avant de retirer quoi que ce soit, et s'arrête si elle n'y arrive pas.
- Mises à jour : l'annonce puis l'installateur viennent de GitHub. Rien n'est lancé sans notre signature ECDSA P-256, la bonne empreinte et un numéro plus récent. La clé privée n'est ni dans le projet ni sur GitHub.
- Comptes Google : connexion dans le navigateur (OAuth avec PKCE, retour sur `127.0.0.1`), lecture seule des titres. L'identité OAuth et les clés sont dans `google.dat`, chiffré par Windows pour ce compte. « Retirer » efface la clé du PC ; l'accord se coupe aussi sur la page de sécurité du compte Google.
- Pas encore faits : signature du programme, `cargo audit`, `cargo deny`, relecture extérieure.
