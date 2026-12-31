# Marelle sur Android : plan détaillé

Préparé le 29 décembre 2026, d'après Marelle 5.0.20 et son serveur 0.3.0. **Étapes 0 à 2 écrites le 30 décembre 2026**, pas encore essayées sur un vrai téléphone ; le reste est à faire. Ce document dit quoi faire, dans quel ordre, et comment savoir qu'une fonction est finie.

## 1. Le but

Un téléphone qui sert à quatre choses :

1. **Tout son compte Marelle dans la poche** : bibliothèque, notes, bilan, amis, chat, succès.
2. **Piloter le PC** : lancer un jeu, suivre un téléchargement, jouer à distance avec Moonlight.
3. **Jouer aux ports Android** du catalogue RecompLauncher.
4. **Lancer ses jeux d'émulation** et retrouver ses sauvegardes.

### Comment lire les fonctions

- **Numéro** : `B3` est la troisième fonction du groupe B. Il sert dans les commits et le plan de test.
- **Priorité** : **P1** indispensable, **P2** important, **P3** confort.
- **Serveur** : « prêt » si les routes existent, « à ajouter » sinon.

## 2. Choix techniques

| Sujet | Choix | Pourquoi |
|---|---|---|
| Langage | Kotlin, Jetpack Compose | Accès direct aux APK, émulateurs, widgets et fichiers |
| Emplacement | `android/` dans ce dépôt | Une route et l'écran qui s'en sert changent ensemble |
| Android | 9 minimum (API 28) | À revoir selon les appareils visés |
| Base locale | SQLite d'Android, sans Room : cinq petites tables | Hors ligne et recherche |
| Réseau | OkHttp, WebSocket compris | Une seule bibliothèque pour l'API et le temps réel |
| Tâches de fond | WorkManager | Survit au redémarrage du téléphone |
| Images | Coil | Cache sur disque |
| Textes | Français et anglais | Repris de `assets/locales` quand la clé existe |

**Écarté : réutiliser `web/`.** Son interface est celle d'Hydra. Sa connexion passe par un cookie que notre serveur ne fournit pas, et une page web ne peut ni installer un APK ni ouvrir un émulateur.

### Modules

| Module | Contenu |
|---|---|
| `app` | Navigation, écrans, widgets |
| `core/api` | Appels au serveur, jetons, temps réel |
| `core/data` | Base locale, file d'envoi, synchronisation |
| `core/design` | Couleurs, polices, tuiles Marelle |
| `core/rules` | Règles sans Android : étagères, « Ce soir », filtres des ports. Testées seules |
| `ports` | Catalogue, installation, temps de jeu |
| `emulation` | Dossiers de jeux, émulateurs, sauvegardes |
| `remote` | Pilotage du PC, Moonlight |

### Règles de synchronisation

- **Lire** : l'écran montre la base locale, puis se corrige quand le serveur répond.
- **Écrire** : le changement est gardé localement, puis envoyé par une file. Chaque envoi porte son heure.
- **Conflits** : pour une note ou un statut, le dernier choix gagne. Le serveur applique déjà cette règle.
- **Temps de jeu** : on envoie une durée à ajouter, jamais un total. Si la réponse se perd, un nouvel envoi compterait deux fois la session : il faut un identifiant de session que le serveur reconnaît (voir S6).
- **Jeux retirés** : `GET /profile/games` répond toujours `removed: []`. L'app relit donc toute la liste et compare.
- **Ports et consoles** : ils partagent la boutique `launchbox`, absente de la réponse par défaut. Il faut la demander avec `shop=launchbox`.
- **Nom des ports** : le serveur ne connaît pas les identifiants `ext_…`. Le nom et les images viennent du catalogue, comme dans `port_looks.rs`.

### Design

- Fond prune `#1b1120`, panneaux `#281a2e`, accent citron `#e8f15b` avec texte `#1b1120`.
- Pêche pour l'émulation, lilas pour les ports, corail pour le danger.
- Gabarito pour les titres, Onest pour le texte.
- Tuiles carrées aux coins de 11 à 14 px, un dôme pour ce qui est actif, pas de pastilles.

**Barre du bas, cinq entrées** : Accueil, Bibliothèque, Catalogue, Amis, Mon PC. Le profil, les notifications et les réglages s'ouvrent depuis l'en-tête.

## 3. Les fonctions

### A. Connexion et compte

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| A1 | Trouver le serveur | Même question UDP que l'app PC (port 47631), puis contrôle par `GET /` | P1 | Prêt |
| A2 | Taper une adresse | Adresse locale, Tailscale ou nom de domaine | P1 | Prêt |
| A3 | Se connecter | Pseudo ou e-mail, et mot de passe, dans un écran de l'app | P1 | À ajouter (S1) |
| A4 | Associer par QR code | Le PC affiche un code, le téléphone le scanne : ni adresse ni mot de passe à taper | P2 | À ajouter (S2) |
| A5 | Créer un compte | Avec le code d'invitation | P3 | À ajouter (S1) |
| A6 | Rester connecté | Jeton de 24 h renouvelé seul ; session de 180 jours sans utilisation | P1 | Prêt |
| A7 | Changer de serveur | Une base locale par serveur, jamais mélangées | P2 | Prêt |
| A8 | Serveur éteint | Bandeau discret, app utilisable, envoi au retour | P1 | Prêt |
| A9 | Verrouiller l'app | Empreinte ou code du téléphone, facultatif | P3 | Aucun |

**À savoir**
- La connexion du PC finit sur un lien `hydralauncher://` qui porte les jetons. Sur Android, une autre app pourrait déclarer ce lien et les recevoir. D'où une vraie route pour le mobile.
- Les jetons sont chiffrés avec une clé du Keystore Android, et exclus des sauvegardes du téléphone.
- Un serveur qui tourne sur le PC n'écoute que ce PC. Le téléphone a donc besoin d'un serveur joignable, comme un Raspberry Pi.
- Les versions récentes d'Android peuvent demander une autorisation pour le réseau local : l'expliquer avant de la demander.

### B. Bibliothèque

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| B1 | Grille et liste | Jaquettes, temps joué, tri par nom, date ou temps | P1 | Prêt |
| B2 | Recherche | Immédiate, sans accents, hors ligne | P1 | Aucun |
| B3 | Filtres | PC, émulation, ports ; favoris ; statut ; boutique | P1 | Prêt |
| B4 | Fiche d'un jeu | Image, temps, dernière partie, succès, statut, note, actions | P1 | Prêt |
| B5 | Statut | À faire, en cours, terminé, abandonné, sans statut | P1 | Prêt |
| B6 | Note | Texte libre jusqu'à 20 000 caractères, enregistré tout seul | P1 | Prêt |
| B7 | Favori et épinglé | Appui long ou bouton | P1 | Prêt |
| B8 | Collections | Créer, renommer, ranger, supprimer | P2 | Prêt |
| B9 | Étagères automatiques | Jamais lancés, commencés, presque finis, manette, endormis | P2 | Aucun |
| B10 | Ajouter ou retirer | Depuis le catalogue ; retirer demande confirmation | P2 | Prêt |
| B11 | Cacher un jeu | Aux autres, ou de sa propre bibliothèque | P2 | Prêt |
| B12 | Corriger le temps | Saisie manuelle, retour au temps compté | P3 | Prêt |
| B13 | Changer les images | Jaquette, bannière, logo ou icône, depuis la galerie | P3 | Prêt |

**Règles des étagères** (`smart_shelves.rs`)
- *Jamais lancés* : aucun temps, aucune date de partie.
- *Commencés* : moins de cinq heures, et pas terminé, abandonné ni à faire.
- *Presque finis* : au moins 75 % des succès, mais pas tous.
- *Manette* et *Endormis* (six mois sans y jouer) dépendent de ce qui est installé. Le téléphone ne le sait pas pour le PC : ces deux étagères attendent D2.

### C. Accueil et temps de jeu

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| C1 | Reprendre | Le dernier jeu, avec les actions possibles | P1 | Prêt |
| C2 | À finir | Jeux en cours puis à faire, avec la durée restante | P2 | Durées à ajouter (S7) |
| C3 | Que jouer ce soir ? | Choisir une durée, recevoir des propositions avec leur raison | P2 | Durées à ajouter (S7) |
| C4 | Bilan | Mois ou année : heures, jours, série, jeux, barres, terminés | P1 | Prêt |
| C5 | Partager le bilan | Une image à envoyer | P3 | Aucun |
| C6 | Actualités d'un jeu | Annonces Steam, ou notes de version d'un port | P2 | Aucun |

`tonight.rs` donne les règles de C3. Les recopier dans `core/rules` **avec ses tests**, pour que PC et téléphone proposent la même chose.

### D. Piloter le PC

Aujourd'hui, rien ne permet d'envoyer un ordre au PC : le temps réel va seulement du serveur vers l'app. C'est la plus grosse nouveauté de ce plan.

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| D1 | Mes appareils | Nom, en ligne ou non, version, dernière activité ; retirer un appareil | P1 | À ajouter (S3) |
| D2 | Ce qui est installé | Le PC envoie sa liste de jeux installés | P1 | À ajouter (S3) |
| D3 | Lancer un jeu | Le PC répond : lancé, refusé ou impossible | P1 | À ajouter (S4) |
| D4 | Fermer le jeu | Confirmation, car la partie non enregistrée est perdue | P2 | À ajouter (S4) |
| D5 | Voir ce qui tourne | Jeu en cours et sa durée | P1 | En partie prêt |
| D6 | Suivre les téléchargements | Nom, avancement, vitesse, temps restant | P1 | À ajouter (S5) |
| D7 | Agir sur un téléchargement | Pause, reprise, ordre ; annuler demande confirmation | P2 | À ajouter (S4) |
| D8 | Installer un port sur le PC | Depuis sa fiche dans le catalogue | P2 | À ajouter (S4) |
| D9 | Mises à jour prêtes | Liste du PC, une par une ou toutes | P2 | À ajouter (S4) |
| D10 | Jouer ici | Ouvre Moonlight directement sur le jeu | P1 | Aucun |
| D11 | Mettre le PC en veille | Confirmation, refusé pendant un téléchargement | P3 | À ajouter (S4) |
| D12 | Réveiller le PC | Wake-on-LAN envoyé par le serveur | P3 | À ajouter, à essayer |

**Sécurité, non négociable**
- Une **liste fermée** d'actions. Jamais de commande libre, de chemin de fichier ni d'adresse à ouvrir.
- Un jeu est désigné par sa boutique et son identifiant ; le PC vérifie qu'il est dans sa bibliothèque.
- Éteint par défaut : on l'active **sur le PC**, qui montre quels téléphones ont le droit.
- Une commande expire au bout de 60 secondes : un PC rallumé le lendemain ne lance rien.
- Chaque commande a un identifiant et n'est exécutée qu'une fois.
- Un appareil ne pilote que ceux du même compte.

**Limites**
- Le PC doit être allumé, avec Marelle ouverte, au moins dans la zone de notification.
- D10 demande Sunshine sur le PC, et Moonlight installé et associé sur le téléphone. Moonlight accepte d'être ouvert par une autre app avec le nom du PC et du jeu (`ShortcutTrampoline`, vérifié dans son code le 29 décembre 2026). Pas encore essayé.
- D12 dépend du PC. En Wi-Fi, beaucoup de machines ne se réveillent pas ainsi.

### E. Catalogue

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| E1 | À la une | Sélections du serveur | P1 | Prêt |
| E2 | Recherche et suggestions | Jeux PC et consoles | P1 | Prêt |
| E3 | Filtres | Genres, étiquettes, développeurs, éditeurs | P2 | Prêt |
| E4 | Fiche complète | Description, images, succès, jeux proches ; durée après S7 | P1 | Prêt, sauf durée |
| E5 | Avis | Lire, écrire, voter, répondre | P3 | Prêt |

### F. Succès, profil et classements

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| F1 | Succès d'un jeu | Obtenus, restants, date, rareté si connue | P1 | Prêt |
| F2 | Comparer | Avec un ami | P3 | Prêt |
| F3 | Mon profil | Photo, bannière, texte, badges, chiffres | P1 | Prêt |
| F4 | Modifier le profil | Recadrage sur le téléphone | P2 | Prêt |
| F5 | Profil d'un ami | Bibliothèque, chiffres, avis | P2 | Prêt |
| F6 | Classements | Généraux, par jeu, par période | P2 | Prêt |
| F7 | Souvenirs | Images de succès : aimer, masquer, supprimer | P3 | Prêt |
| F8 | Comptes liés | Voir l'état de Steam, Epic et RetroAchievements | P3 | Prêt |

Relier un nouveau compte reste sur le PC : c'est lui qui lit les jeux et les envoie.

### G. Amis et messages

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| G1 | Amis | En ligne, jeu en cours | P1 | Prêt |
| G2 | Demandes | Chercher, envoyer, accepter, refuser | P1 | Prêt |
| G3 | Chat | Texte, « écrit… », lu, réactions | P1 | Prêt |
| G4 | Images dans le chat | Depuis la galerie ou l'appareil photo | P2 | Prêt |
| G5 | Bloquer et signaler | Depuis le profil ou un message | P2 | Prêt |
| G6 | Support | Conversation avec l'équipe | P3 | Prêt |
| G7 | Répondre au support | Pour un administrateur : la page `/inbox` | P3 | Prêt |

**À corriger côté serveur** : un compte est « en ligne » dès qu'une connexion est ouverte. Avec le téléphone, on paraîtrait en ligne sans être devant son PC. La connexion doit dire si elle vient d'un téléphone (S3).

### H. Captures

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| H1 | Mes captures | Par jeu, plein écran | P2 | Prêt |
| H2 | Enregistrer ou partager | Vers la galerie ou une autre app | P2 | Aucun |
| H3 | Publier une capture | Depuis le téléphone | P3 | Prêt |
| H4 | Aimer et commenter | Sur celles des autres | P3 | Prêt |

Les clips vidéo restent sur le PC : le serveur ne les reçoit pas.

### I. Notifications et widgets

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| I1 | Centre de notifications | Lire, tout lire, supprimer | P1 | Prêt |
| I2 | App ouverte | Immédiates, par le temps réel | P1 | Prêt |
| I3 | App fermée | Vérification environ toutes les 15 minutes | P2 | Prêt |
| I4 | Choisir | Un réglage par type : messages, amis, téléchargements, mises à jour | P2 | Aucun |
| I5 | Widget « Reprendre » | Dernier jeu ; un appui le lance sur le PC ou l'ouvre | P2 | Prêt |
| I6 | Widget « Ce soir » | Une proposition par jour | P3 | Comme C3 |
| I7 | Raccourcis | Appui long sur l'icône : bilan, téléchargements, dernier jeu | P3 | Aucun |

- **Pas de service Google**, donc I3 n'est pas immédiat. Android peut encore espacer ces vérifications pour ménager la batterie.
- Les messages du chat ne sont pas des notifications du serveur : I3 doit aussi demander les messages non lus.

### J. Ports Android

Relevé du 29 décembre 2026 : **541 ports sur 3 476 ont un APK**, dont 529 pour arm64. Tous ont une empreinte de signature, 418 ont aussi un SHA-256.

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| J1 | Catalogue des ports | Seulement ceux qui vont sur ce téléphone, avec un bouton pour tout voir | P1 | Aucun |
| J2 | Tris et filtres | Console, genre, fonctions, populaires, récents | P1 | Aucun |
| J3 | Fiche d'un port | Images, taille, version, ce qu'il demande, licence | P1 | Aucun |
| J4 | Installer | Téléchargement, contrôles, puis fenêtre d'Android | P1 | Aucun |
| J5 | Lancer | Depuis la fiche ou la bibliothèque | P1 | Aucun |
| J6 | Mettre à jour | Liste « Mises à jour prêtes » | P1 | Aucun |
| J7 | Désinstaller | Prévient que les sauvegardes partent avec | P1 | Aucun |
| J8 | Reconnaître un port installé | Par son nom de paquet **et** sa signature | P2 | Aucun |
| J9 | Temps de jeu | Ajouté au même jeu que sur le PC (`ext_…`) | P1 | Prêt (S6 conseillé) |
| J10 | Port retiré | Dit comme tel, sans autre adresse proposée | P2 | Aucun |

**Contrôles avant d'installer**
1. Processeur et version d'Android compatibles.
2. SHA-256 identique, quand le catalogue le donne.
3. Nom de paquet attendu.
4. Signature identique à celle du catalogue.

Un contrôle qui échoue arrête tout et dit lequel. Il n'y a pas de bouton « continuer quand même ».

**À savoir**
- Le catalogue pèse environ 21 Mo : le lire au fil de l'eau, garder l'utile en base, et ne le redemander que s'il a changé.
- J9 demande l'autorisation « Accès aux données d'utilisation ». Sans elle, tout marche sauf le temps.
- Beaucoup de ports demandent les fichiers du jeu d'origine. L'app le dit et n'en fournit ni n'en cherche jamais.
- Android peut mettre à jour sans demander seulement une app installée par Marelle, et sous conditions. Il faut toujours prévoir la confirmation.

### K. Émulation

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| K1 | Choisir ses dossiers | Sélecteur d'Android, dossier par dossier | P1 | Aucun |
| K2 | Reconnaître les jeux | Nom, console, jaquette | P1 | En partie prêt |
| K3 | Émulateurs présents | Détecter, proposer la page officielle de ceux qui manquent | P1 | Aucun |
| K4 | Lancer un jeu | RetroArch, puis PPSSPP, Dolphin, DuckStation | P1 | Aucun |
| K5 | Émulateur par console | Et une exception possible par jeu | P2 | Aucun |
| K6 | Temps de jeu | Comme J9 | P2 | Prêt |

Chaque émulateur a sa façon d'être ouvert, et certains n'acceptent pas de fichier venant d'une autre app. Un émulateur n'est annoncé comme pris en charge qu'après un essai réel.

### L. Sauvegardes

| N° | Fonction | Détail | Priorité | Serveur |
|---|---|---|---|---|
| L1 | Voir ses sauvegardes | Par jeu : date, taille, version | P1 | Prêt |
| L2 | Copies du serveur | Date des dernières copies de secours | P2 | À ajouter en JSON |
| L3 | PPSSPP | Envoyer et remettre | P2 | Prêt |
| L4 | RetroArch | Envoyer et remettre, selon le cœur | P2 | Prêt |
| L5 | DuckStation, Dolphin | Cartes mémoire, si le dossier est accessible | P3 | Prêt |
| L6 | Ports | 23 ports au plus ont un emplacement connu, dont 16 marqués partagés | P3 | Prêt |
| L7 | Exporter | Un fichier vers le téléphone | P3 | Prêt |

**Règles, non négociables**
- Une copie de l'état présent avant tout remplacement.
- Si les deux côtés ont changé, l'app demande. Elle ne choisit jamais seule.
- Pas de synchronisation tant que le jeu tourne.
- Un format n'est partagé entre PC et téléphone qu'après un aller-retour réussi avec le vrai émulateur.
- Le serveur contrôle les réponses clé par clé : ne pas ajouter de champ à ses routes de sauvegarde.

### M. Réglages et app

| N° | Fonction | Détail | Priorité |
|---|---|---|---|
| M1 | Mise à jour de l'app | Depuis les versions GitHub, fichier signé et contrôlé | P1 |
| M2 | Stockage | Taille du cache, vider | P2 |
| M3 | Réseau | Gros téléchargements en Wi-Fi seulement | P2 |
| M4 | Langue | Français, anglais, ou celle du téléphone | P2 |
| M5 | Tablette et paysage | Deux colonnes | P2 |
| M6 | Manette | Navigation complète, pour les consoles Android | P3 |
| M7 | Accessibilité | TalkBack, textes agrandis, contrastes, cibles de 48 dp | P1 |
| M8 | Diagnostic | Journal à partager, sans jeton ni mot de passe | P2 |

## 4. Ce qui change sur le serveur

Chaque ajout a ses tests dans `server/test/` et fait monter `version` dans `server/package.json`. L'app prévient quand le serveur est trop ancien.

| N° | Ajout | Contenu |
|---|---|---|
| S1 | Connexion mobile | Connexion et inscription en JSON, avec les mêmes limites d'essais que les pages actuelles |
| S2 | Association par QR code | Code à usage unique, valable deux minutes |
| S3 | Appareils | Nom, type (PC ou téléphone), version, dernière activité, jeux installés ; retrait possible |
| S4 | Commandes | Créer, recevoir, répondre ; expiration, usage unique, liste fermée |
| S5 | Avancement | Le PC publie ses téléchargements, au plus une fois par seconde, seulement si un téléphone regarde |
| S6 | Sessions de jeu | Identifiant de session, pour ne jamais compter deux fois |
| S7 | Durée des jeux | La route `how-long-to-beat` répond toujours vide : y mettre les durées que le PC connaît déjà |

Le serveur visé est un **Raspberry Pi 3 avec 1 Go de mémoire** : S5 reste en mémoire et n'écrit rien sur la carte.

## 5. Ce qui change dans l'app PC

- Un service dans son propre fichier (`services/remote_control.rs`) qui reçoit les commandes et appelle les fonctions existantes : lancer, fermer, téléchargements, mises à jour des ports.
- Une carte « Téléphone » dans **Réglages > Général > Mon serveur** : QR code, téléphones associés, interrupteur du pilotage.
- En mode test (`HYDRA_TEST_MODE=1`), aucune commande n'est exécutée.

## 6. Les étapes

| Étape | Contenu | Finie quand |
|---|---|---|
| **0. Fondations** | JDK et SDK, projet, design, clé de signature, vérification automatique | Une app vide aux couleurs de Marelle s'installe sur un vrai téléphone |
| **1. L'essentiel** | A1-A3, A6, A8, B1-B7, C1, C4, L1, M7, S1 | Une note écrite en mode avion arrive sur le PC au retour du réseau |
| **2. Piloter le PC** | A4, D1-D10, I2, I5, S2-S5 | Un jeu choisi sur le téléphone démarre sur le PC, et Moonlight s'ouvre dessus |
| **3. Le compte complet** | B8-B13, C2, C3, C6, E, F, G, H, le reste de I, S7 | Une journée de chat et de bibliothèque sans ouvrir le PC |
| **4. Ports Android** | J, M3, S6 | Un port installé, joué puis mis à jour, avec son temps visible sur le PC |
| **5. Émulation** | K, L2-L7 | Une partie PPSSPP commencée sur PC continue sur le téléphone, puis revient |
| **6. Finitions** | A5, A7, A9, C5, D11, D12, M1-M6, M8, plan de test | Installation et mise à jour réussies depuis GitHub |

L'étape 1 est écrite et essayée contre un vrai serveur, mais pas encore sur un téléphone. Elle demande un serveur en version 0.4.0 (`POST /auth/sign-in` et `/auth/sign-out`) ; créer un compte depuis le téléphone (A5) viendra à l'étape 6.

L'étape 2 est écrite et essayée contre un vrai serveur et un PC simulé, mais ni avec un téléphone, ni avec la vraie app du PC, ni avec Moonlight. Elle demande un serveur en version 0.5.0 (`server/src/devices.ts`) et une app PC qui sait suivre un ordre (`services/remote_control.rs`). D11 et D12 restent à l'étape 6.

L'étape 1 donne déjà une app utile. Chaque étape finit par une version à essayer.

## 7. Vérifier

- **Règles** (`core/rules`) : mêmes cas que les tests Rust.
- **API** : tests contre un vrai serveur Marelle jetable, lancé pour l'occasion, jamais celui du joueur.
- **Écrans** : captures comparées, en petit téléphone, grand téléphone et tablette.
- **Vrais appareils** : obligatoire pour l'installation d'APK, les émulateurs, Moonlight et la batterie.
- **CI** : compilation, tests et format à chaque push.
- Les essais à la main iront dans `docs/plan-de-test.md`, dans une partie Android.

## 8. Publier

- **Par GitHub**, avec un APK signé et la mise à jour intégrée (M1).
- **Pas par le Play Store** : une app qui en installe d'autres risque d'y être refusée.
- **Vérification des développeurs par Google** : elle s'étend au monde entier en 2027.
  - Compte gratuit : 50 appareils au plus, sans pièce d'identité.
  - Compte complet : 25 $.
  - Sans compte : l'utilisateur passe par le « parcours avancé » d'Android ou par ADB.
  - Les ports dont l'auteur n'est pas vérifié seront concernés aussi : l'app devra l'expliquer.
- **Clé de signature** : hors du dépôt, avec une copie hors du PC. Sans elle, plus aucune mise à jour n'est possible.

## 9. Risques

| Risque | Réponse |
|---|---|
| Google durcit encore l'installation d'APK | Les étapes 1 à 3 n'en dépendent pas, sauf pour installer Marelle elle-même |
| Une commande reçue deux fois ou trop tard | Identifiant unique, expiration |
| Une sauvegarde écrasée | Copie avant remplacement, question en cas de conflit |
| Le Raspberry Pi ralentit | Pages de 100 jeux, cache d'images, avancement gardé en mémoire |
| Les règles PC et Android divergent | Mêmes tests des deux côtés |
| Adresse en `http` | Tailscale chiffre le trajet ; sur le réseau de la maison il reste en clair, comme pour l'app PC |

## 10. Ce qui n'y sera pas

- Les jeux PC exécutés sur le téléphone : seulement à distance.
- L'overlay, le compteur d'images, les boutons M1/M2, les profils d'énergie, le mode Xbox : propres au PC.
- Les mods des ports PC, et la construction d'un port sur le téléphone.
- L'enregistrement de clips.
- La recherche ou la fourniture de fichiers de jeux.

## 11. À décider

1. **Appareil** : quel téléphone, et quelle version d'Android ?
2. **Public** : quelques proches (compte Google gratuit) ou tout le monde ?
3. **Nom de paquet** : il est définitif après la première installation.

## Sources

- Code de ce dépôt : `server/src`, `crates/hydra-core`, `crates/hydra-recomp`, `crates/hydra-emulators`
- [Catalogue de RecompLauncher](https://recomplauncher.com/pc-catalog.json)
- [Google : vérification des développeurs](https://support.google.com/android-developer-console/answer/16561738?hl=en)
- [Android : PackageInstaller](https://developer.android.com/reference/android/content/pm/PackageInstaller)
- [Moonlight pour Android](https://github.com/moonlight-stream/moonlight-android)
- [Pegasus : lancer des émulateurs sur Android](https://pegasus-frontend.org/docs/user-guide/platform-android/)
