# Serveur Marelle

Votre propre serveur pour Marelle, à la place de ceux d'Hydra : comptes, bibliothèque, temps de jeu, succès, sauvegardes, amis, messages, captures, classements, badges, avis, support et catalogue. Il tourne sur un Raspberry Pi, ou sur le PC en attendant.

## Sans Raspberry Pi

Dans **Réglages > Général > Mon serveur**, choisissez **Utiliser ce PC**. Marelle lance alors ce serveur en arrière-plan, pour ce PC seulement, et l'arrête en se fermant. Une nouvelle installation le fait toute seule. Les données sont dans `%APPDATA%\hydralauncher-native\local-server` et le journal dans `logs\local-server.log`, à côté.

Le jour où le Pi est prêt, installez-le comme ci-dessous, puis choisissez-le (ou tapez son adresse) et tapez **son code d'invitation** au même endroit : le compte, la bibliothèque, les sauvegardes et les images y sont transférés, et vous restez connecté. Le Pi ne doit encore avoir aucun compte. Une copie des données reste sur le PC, dans `local-server-moved-…`.

## Ce qu'il faut

- Un Raspberry Pi 3 ou plus récent avec **Raspberry Pi OS 64 bits**. 1 Go de mémoire suffit avec la version **Lite** (sans bureau) : le serveur prend environ 100 Mo, et jusqu'à 300 Mo pendant qu'il télécharge le catalogue.
- Environ 1 Go libre pour le catalogue, plus la place de vos sauvegardes. Un SSD ou un disque USB est préférable : une carte SD s'use et finit par lâcher.

## Installer

Depuis le PC, copiez ce dossier sur le Pi, puis connectez-vous dessus (remplacez `pi` par votre nom d'utilisateur) :

```powershell
# dans le dossier hydra
tar --exclude=node_modules --exclude=data --exclude=.env -czf marelle-server.tgz server
scp marelle-server.tgz pi@raspberrypi.local:
ssh pi@raspberrypi.local
```

Puis, sur le Pi :

```sh
tar xzf marelle-server.tgz
sudo bash server/deploy/install.sh
```

Pour ranger les données sur un disque USB, monté par exemple dans `/mnt/disque` :

```sh
sudo MARELLE_DATA=/mnt/disque/marelle bash server/deploy/install.sh
```

À la fin, le script affiche **l'adresse** à taper dans Marelle et **le code d'invitation** pour créer un compte. Le catalogue se télécharge ensuite tout seul. Les jeux connus arrivent dans les premières minutes, le reste suit.

## Brancher Marelle

Dans **Réglages > Général > Mon serveur**, le serveur apparaît tout seul s'il est sur le même réseau : choisissez **Utiliser**. Sinon, tapez son adresse (par exemple `192.168.1.20:3000`), puis **Utiliser ce serveur**. Marelle redémarre. Choisissez **Se connecter**, puis **Créer un compte** avec le code d'invitation. Faites pareil sur chaque appareil, en vous connectant au même compte.

- Votre bibliothèque locale est copiée et envoyée au nouveau compte à la première connexion.
- Vos collections, vos amis et les sauvegardes déjà dans le cloud d'Hydra restent chez Hydra. Vos sauvegardes présentes sur le PC partent vers votre serveur à la synchronisation suivante.
- **Revenir à Hydra**, au même endroit, rend la bibliothèque et le compte d'avant.

Donnez au Pi une adresse fixe dans votre box (« bail DHCP statique »), sinon elle peut changer. Si elle change, Marelle retrouve le serveur au même endroit : choisissez **Suivre**, sans rien perdre.

La recherche passe par le port UDP 47631, que le serveur n'écoute que pour dire où il est. Un pare-feu sur le Pi doit le laisser entrer ; `DISCOVERY=0` dans `.env` l'arrête.

## Jouer hors de chez vous

Le plus simple et le plus sûr est [Tailscale](https://tailscale.com/download), un réseau privé entre vos appareils : installez-le sur le Pi, le PC et la console, puis utilisez l'adresse Tailscale du Pi dans Marelle. Rien n'est ouvert sur internet et tout est chiffré.

N'ouvrez pas le port 3000 sur votre box : la connexion n'y est pas chiffrée et votre mot de passe passerait en clair. Pour un vrai nom de domaine, mettez [Caddy](https://caddyserver.com) devant :

```
marelle.exemple.fr {
    reverse_proxy 127.0.0.1:3000
}
```

avec, dans `/opt/marelle-server/.env`, `HOST=127.0.0.1`, `PUBLIC_URL=https://marelle.exemple.fr` et `TRUST_PROXY=1`.

## S'en occuper

| Pour | Commande |
| --- | --- |
| Voir le journal | `journalctl -fu marelle-server` |
| Lister les comptes | `sudo marelle users` |
| Donner ou retirer le droit de répondre au support | `sudo marelle admin <pseudo>` ou `sudo marelle admin <pseudo> off` |
| Mot de passe oublié | `sudo marelle reset-password <pseudo>` |
| Voir les sauvegardes d'un compte | `sudo marelle saves <pseudo>` |
| Remettre une ancienne sauvegarde | `sudo marelle restore-save <id> <version>` |
| Tout transférer sur un autre serveur, encore vide | arrêter celui-ci, puis `sudo marelle move <adresse> <code>` |
| Retélécharger le catalogue | `sudo marelle resync` |
| Changer un réglage | `sudo nano /opt/marelle-server/.env`, puis `sudo systemctl restart marelle-server` |
| Mettre à jour | recopier le dossier et relancer `install.sh` : réglages et données restent |

Pour fermer les inscriptions, videz `INVITE_CODE` dans `.env`.

### Sur le téléphone

L'adresse du serveur suivie de `/phone`, par exemple `http://192.168.1.20:3000/phone`, ouvre Marelle dans le navigateur du téléphone, avec le même compte : la bibliothèque, une note et un statut par jeu, le bilan, l'état des copies. Depuis la version 0.6.0, deux pages de plus : **Mon PC** (lancer ou fermer un jeu, suivre et mettre en pause les téléchargements, une fois ce téléphone coché sur le PC dans **Réglages > Général > Téléphone**) et **Envies** (les prix suivis et les jeux gratuits du moment). Depuis la 0.7.0 : **Ce soir** (quoi jouer selon le temps libre, et les jeux à finir), **Recomps** (chercher un recomp et l'installer sur le PC), **Amis** (demandes et messages) et les succès de chaque jeu. Depuis la 0.8.0, **Mon PC** montre la batterie et la place libre, et peut mettre le PC en veille, l'éteindre et l'allumer, si vous l'avez permis sur ce PC. Vos PC peuvent aussi se copier un jeu : le serveur transmet seulement la demande, les fichiers passent directement d'un PC à l'autre. Pour allumer un PC, le serveur envoie un signal « Wake on LAN » (UDP 9) : il doit être sur le même réseau que le PC. L'app donne cette adresse dans **Réglages > Général > Mon serveur**. Dans le menu du navigateur, « Ajouter à l'écran d'accueil » en fait une icône.

Hors de chez vous, cela marche avec Tailscale sur le téléphone, comme pour l'app.

Les prix suivis et les jeux gratuits viennent des boutiques Steam, Epic et GOG, pour la France ; `COUNTRY=BE` (code du pays, deux lettres) dans `.env` en choisit un autre. Le serveur les demande quelques fois par jour, sans compte.

L'app Android (`android/`, en préparation) demande un serveur en version 0.5.0 ou plus récente.

### Notifications et adresse sécurisée

Depuis la 0.9.0, un téléphone peut recevoir des notifications : un jeu ou un recomp prêt sur le PC, un prix suivi qui baisse, un nouveau jeu gratuit, un message d'un ami quand vous n'êtes pas en ligne. Elles sont coupées au départ et se règlent téléphone par téléphone, sur la page Marelle du téléphone, **Notifications**.

Un téléphone les refuse sur une adresse `http`. Avec Tailscale, une adresse `https` pour vos seuls appareils se met en place ainsi :

1. Sur [login.tailscale.com/admin/dns](https://login.tailscale.com/admin/dns), activez **MagicDNS** puis **HTTPS Certificates**. Le nom de votre machine devient visible dans un registre public de certificats, pas ce qu'elle contient.
2. Sur le Pi : `sudo bash /opt/marelle-server/deploy/https.sh`. Le script affiche la nouvelle adresse ; l'ancienne marche toujours. `--remove` retire tout.
3. Sur le téléphone, avec Tailscale : ouvrez la nouvelle adresse suivie de `/phone`. **Sur un iPhone, ajoutez-la à l'écran d'accueil et ouvrez Marelle depuis cette icône** : Safari ne permet les notifications que là.

Le texte est chiffré pour le téléphone avant de partir ; il passe par le service d'Apple, de Google ou de Mozilla, qui ne peut pas le lire.

### Captures et clips

Un PC peut envoyer ses nouvelles captures ici (**Bibliothèque > Captures et extraits > Réunir sur mon serveur** dans Marelle) : elles se voient alors sur vos autres PC et sur la page **Captures** du téléphone. Le serveur garde `CAPTURES_MB` Mo (4096 au départ) ; au-delà, les plus anciennes le quittent, les originaux restent sur le PC.

### Support et signalements

« Besoin d'aide ? » dans l'app ouvre une conversation avec vous. Les messages, les rapports de bug et les contenus signalés arrivent dans la **boîte de réception** : **Réglages > Général > Mon serveur**, ou l'adresse du serveur suivie de `/inbox`. Le premier compte créé y a accès.

### Copies de secours

Chaque nuit, les comptes et les bibliothèques sont copiés dans `/var/lib/marelle/backups` (les 7 derniers jours). **Cette copie est sur le même disque et ne contient pas les fichiers de sauvegarde des jeux.** Copiez de temps en temps tout le dossier ailleurs, par exemple sur une clé USB. Il contient aussi le fichier `secret` : sans lui, tout le monde doit se reconnecter et relier à nouveau RetroAchievements.

```sh
sudo rsync -a --exclude 'catalogue.db*' --exclude 'main.db*' /var/lib/marelle/ /mnt/cle/marelle/
```

Pour revenir à une copie, sans déconnecter vos appareils :

```sh
sudo systemctl stop marelle-server
sudo marelle restore-backup main-AAAA-MM-JJ.db
sudo systemctl start marelle-server
```

La base remplacée reste dans `backups/before-restore.db`, à remettre de la même façon.

Quand le serveur tourne sur le PC, les mêmes copies se font chaque jour où Marelle est ouverte. On y revient dans **Réglages > Général > Mon serveur > Copies de secours**.

## Relier Steam, Epic et RetroAchievements

Dans **Réglages > Intégrations** de Marelle. L'app lit vos jeux et les envoie à votre serveur. Vos mots de passe et vos sessions Steam et Epic n'y sont jamais gardés.

- **Steam** : jeux, temps de jeu et succès.
- **Epic** : jeux et temps de jeu. Pas les succès : Epic les garde derrière une protection contre les robots.
- **RetroAchievements** : succès des jeux de console. Il faut votre clé d'API web (sur leur site, dans Settings). Le serveur la garde chiffrée. Dès qu'un compte est relié, tout le monde voit les listes de succès des jeux de console.

Le temps importé est compté à part du temps joué avec Marelle : se déconnecter ne retire que ce qui venait du compte.

## Ce qui n'y est pas

Missions et boutique, cadeaux, double authentification et reconnaissance des jeux PS4. Marelle masque ces parties ou les affiche vides.

Les succès et le catalogue viennent directement de Steam, les jeux de console de LaunchBox, leurs jaquettes de LaunchBox et de libretro (qui prend le relais quand LaunchBox est en panne), les exécutables de Discord et les règles de sauvegarde de Ludusavi : le Pi a besoin d'internet pour les tenir à jour, pas pour servir ce qu'il a déjà. Aucune source de téléchargement n'est fournie.

## Développer

Node 22.18 ou plus récent, sans étape de compilation. `npm install`, `npm start`, `npm test`, `npm run check`. Le code est dans `src/` : une route par besoin de l'app dans `src/routes/`, les imports publics dans `src/catalogue/`. Deux bases SQLite : `main.db` (ce que les gens ont créé, à sauvegarder) et `catalogue.db` (une copie de données publiques, qui se retélécharge).

Après une fusion avec Hydra, `crates/hydra-cloud-save/tests/own_server.rs` vérifie que le code de l'app et ce serveur se comprennent toujours (mode d'emploi en tête du fichier).
