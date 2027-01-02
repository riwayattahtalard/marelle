# Plan de test de Marelle 5.0.8

Préparé le 24 décembre 2026, pour la ROG Xbox Ally X. Tout ce qui demande le Raspberry Pi est mis de côté (liste à la fin).

## Mode d'emploi

- `[x]` : ça marche. `[!]` : ça ne marche pas ; écrivez ce que vous avez vu sur la ligne « Note ». Laissez `[ ]` si vous n'avez pas pu tester.
- **P1** : doit marcher avant de publier la 5.0.8. **P2** : important. **P3** : confort, ou demande un compte ou du matériel en plus.
- En cas de problème, notez l'heure : elle permet de retrouver l'erreur dans les journaux (**Réglages > Général > Affichage et diagnostic > Ouvrir le dossier des logs**).
- Suivez l'ordre des parties : la partie 3 change de serveur, et les suivantes se font dessus.
- **Prochains tests : parties 15 à 20.** La 18 vérifie les nouveautés de la 5.0.22, la 19 celles de la 5.0.23, la 20 celles d'après.

---

## 0. Préparer

Votre version installée est la 5.0.7. **Ne la remplacez pas à la main** : elle sert à essayer la mise à jour automatique à la fin (partie 14). La 5.0.8 se teste avec sa version portable, qui utilise les mêmes données.

- [ ] **0.1 · Copier vos données (P1)**
  - Faire : quitter Marelle complètement (clic droit sur l'icône près de l'horloge, puis quitter). Copier `%APPDATA%\hydralauncher-native` (environ 700 Mo) dans un autre dossier, par exemple `Documents\marelle-avant-tests`.
  - Attendu : la copie contient bien le dossier `hydra-db`. Pour revenir en arrière : quitter Marelle, puis remettre cette copie à la place.
  - Note :
- [ ] **0.2 · Fabriquer la 5.0.8 portable (P1)**
  - Faire : dans PowerShell, à la racine du projet : `. tools/env-windows.ps1`, puis `powershell -File tools/package/package-windows.ps1`.
  - Attendu : un zip `Hydra-Neo-5.0.8-devos-…` dans `target\package`. Le décompresser hors du projet, par exemple dans `C:\Marelle-test`.
  - Note :
- [ ] **0.3 · Choisir les jeux de test (P1)**
  - Un jeu Steam installé, léger, sans anti-triche.
  - Un jeu où l'overlay marche déjà : Kingdom Hearts HD ReMIX (l'overlay s'y est chargé le 21 décembre).
  - Un petit jeu **que vous pouvez perdre**, pour les tests de suppression.
  - Un portage installé et une ROM à vous.
  - Note :

## 1. Vérifications automatiques

Claude peut s'en charger. Ces commandes ne touchent pas à vos données.

- [ ] **1.1 · Format (P1)** : `cargo fmt --all --check`
- [ ] **1.2 · Analyse du code (P1)** : `cargo clippy --locked --workspace --all-targets`
- [ ] **1.3 · Tests des crates (P1)** : `cargo test --locked --workspace`. GitHub en refait l'essentiel à chaque envoi (workflow « Marelle »).
- [ ] **1.4 · Serveur (P1)** : dans `server/`, `npm run check` puis `npm test`
- [ ] **1.5 · L'app et le serveur se comprennent (P1)** : `cargo test --locked -p hydra-core --test local_server -- --ignored`, puis `cargo test --locked -p hydra-cloud-save --test server_away -- --ignored`
  - Note :

## 2. Démarrage et apparence

- [ ] **2.1 · Premier lancement de la 5.0.8 (P1)**
  - Faire : quitter la 5.0.7, lancer `Hydra Neo.exe` depuis `C:\Marelle-test`.
  - Attendu : la bibliothèque, les temps de jeu et les réglages sont là, sans rien à refaire.
  - Note :
- [ ] **2.2 · Une seule copie à la fois (P2)**
  - Faire : relancer l'exe pendant que Marelle est ouverte.
  - Attendu : la fenêtre déjà ouverte revient devant, pas de deuxième Marelle.
  - Note :
- [x] **2.3 · Tour des pages (P1)**
  - Faire : ouvrir chaque entrée du rail : accueil, jeux PC, émulation, recomps, émulateurs, bibliothèque, téléchargements, classements, réglages. Ouvrir aussi les notifications et le profil.
  - Attendu : prune et citron partout, textes en français, « Marelle » et non « Hydra » (sauf Hydra Cloud). Aucune page vide sans explication.
  - Note : toutes les pages affichent des données, confirmé le 25 décembre.
- [ ] **2.4 · Recherche (P2)**
  - Faire : chercher depuis la barre du haut un jeu PC, un portage, puis une ROM.
  - Attendu : les trois sont trouvés et leur page s'ouvre.
  - Note :
- [ ] **2.5 · Fermer et rouvrir (P1)**
  - Faire : fermer la fenêtre, rouvrir depuis l'icône près de l'horloge, quitter, relancer.
  - Attendu : rien n'est perdu. Après avoir quitté, aucun `Hydra Neo.exe` ne reste dans le Gestionnaire des tâches.
  - Note :

## 3. Votre serveur, sur ce PC

Aujourd'hui, votre installation utilise encore les serveurs d'Hydra, sans compte connecté. Cette partie la fait passer sur votre propre serveur. C'est réversible (3.9).

- [x] **3.1 · Passer sur ce PC (P1)**
  - Faire : **Réglages > Général > Mon serveur > Utiliser ce PC**, puis confirmer.
  - Attendu : Marelle redémarre déconnectée, avec une copie de votre bibliothèque. Le dossier `%APPDATA%\hydralauncher-native\local-server` apparaît.
  - Note : fait le 25 décembre ; serveur démarré sans erreur, bibliothèque copiée.
- [x] **3.2 · Créer un compte (P1)**
  - Faire : **Se connecter**, puis créer un compte.
  - Attendu : aucun code d'invitation demandé. Vous êtes connecté, et la bibliothèque est toujours complète.
  - Note : connexion au serveur local confirmée le 25 décembre (8 jeux dans le profil).
- [ ] **3.3 · Catalogue (P1)**
  - Faire : laisser Marelle ouverte quelques minutes, puis parcourir les jeux PC et ouvrir cinq fiches.
  - Attendu : les jeux connus arrivent dans les premières minutes, avec jaquette, description et succès.
  - Note :
- [x] **3.4 · Rester connecté (P1)**
  - Faire : quitter, relancer.
  - Attendu : toujours connecté, sans erreur de connexion au démarrage.
  - Note : toujours connecté après plusieurs redémarrages le 25 décembre, sans erreur dans les journaux.
- [ ] **3.5 · Le serveur s'arrête avec Marelle (P2)**
  - Faire : quitter Marelle et regarder le Gestionnaire des tâches. Recommencer en tuant `Hydra Neo.exe`.
  - Attendu : dans les deux cas, le `node.exe` de Marelle disparaît en quelques secondes.
  - Note :
- [ ] **3.6 · Profil (P2)**
  - Faire : changer le pseudo, la photo et l'image de fond, puis redémarrer.
  - Attendu : les changements restent.
  - Note : photo et bannière gardées après plusieurs redémarrages le 25 décembre. Reste à essayer : le pseudo.
- [ ] **3.7 · Copies de secours (P1)**
  - Faire : dans **Mon serveur**, vérifier que la copie du jour est là. Créer ensuite une collection « Test copie », puis restaurer la copie du jour.
  - Attendu : « La copie est restaurée », vous restez connecté, et une copie « Avant la dernière restauration » apparaît. Les données du serveur reviennent à l'heure de la copie. Notez si la collection a disparu, est restée ou revient plus tard.
  - Note :
- [ ] **3.8 · Support (P3)**
  - Faire : envoyer un message avec « Besoin d'aide ? », puis **Mon serveur > Ouvrir la boîte de réception** et répondre.
  - Attendu : le message arrive dans la boîte, et la réponse arrive dans l'app.
  - Note :
- [ ] **3.9 · Aller-retour avec Hydra (P2)**
  - Faire : **Revenir à Hydra**, regarder la bibliothèque, puis de nouveau **Utiliser ce PC**.
  - Attendu : chaque côté garde sa bibliothèque ; votre compte local est retrouvé.
  - Note :

## 4. Bibliothèque et outils

- [ ] **4.1 · Ajouter un jeu à la main (P1)**
  - Faire : ajouter un programme quelconque à la bibliothèque, puis le lancer.
  - Attendu : il apparaît, se lance, et son temps de jeu est compté.
  - Note :
- [ ] **4.2 · Statuts (P1)**
  - Faire : clic droit sur quatre jeux > **Statut** : À faire, En cours, Terminé, Abandonné. Redémarrer. Remettre ensuite un jeu sur **Aucun statut**.
  - Attendu : les statuts restent, et les étagères correspondantes se remplissent.
  - Note :
- [ ] **4.3 · « À faire » devient « En cours » (P2)**
  - Faire : lancer le jeu marqué « À faire », puis le fermer.
  - Attendu : il passe tout seul en « En cours ».
  - Note :
- [ ] **4.4 · Rangée « À finir » (P2)**
  - Faire : regarder l'accueil après 4.2.
  - Attendu : les jeux en cours d'abord, puis ceux à faire, avec une durée restante plausible.
  - Note :
- [ ] **4.5 · Étagères automatiques (P2)**
  - Faire : ouvrir chaque étagère : jamais lancés, moins de 5 h, compatibles manette, presque à 100 %, pas lancés depuis 6 mois.
  - Attendu : chaque jeu est à sa place. Une étagère sans jeu n'est pas affichée.
  - Note :
- [ ] **4.6 · Jaquettes, puis liste et fiche (P2)**
  - Faire : changer d'affichage, trier, filtrer, créer une collection.
  - Attendu : l'affichage est fluide, et le choix est gardé après un redémarrage.
  - Note :
- [ ] **4.7 · Bilan (P2)**
  - Faire : menu du profil > **Bilan**. Passer du mois à l'année, puis à une période sans partie.
  - Attendu : les chiffres correspondent à ce que vous avez joué. « Aucune partie sur cette période. » quand c'est vide.
  - Note :
- [ ] **4.8 · Ménage du disque, sans rien supprimer (P1)**
  - Faire : Bibliothèque > **Ménage du disque**. Essayer « Tous les jeux », 3 mois, 6 mois, un an.
  - Attendu : les tailles sont proches de celles de l'Explorateur ; les jeux délaissés depuis le plus longtemps sont en premier.
  - Note :
- [ ] **4.9 · Ménage du disque, suppression (P1)**
  - Faire : supprimer **uniquement le jeu que vous pouvez perdre**. Annuler une première fois, puis confirmer.
  - Attendu : une question avant de supprimer ; annuler ne change rien ; seul ce jeu disparaît du disque.
  - Note :
- [ ] **4.10 · Déplacer un jeu (P3)** — demande une carte SD ou un second disque
  - Faire : déplacer un petit jeu depuis le ménage du disque, puis le lancer.
  - Attendu : il se lance depuis le nouvel endroit, et l'ancien dossier est vide ou supprimé.
  - Note :

## 5. En jeu : lancement, overlay, FPS

- [x] **5.1 · Temps de jeu (P1)**
  - Faire : jouer environ 5 minutes à un jeu Steam, puis à un autre jeu.
  - Attendu : le temps ajouté est juste, à une minute près.
  - Note : le 25 décembre, Elden Ring a gagné 2 190 s pour une partie de 154 s. Le temps joué avant le compte (2 037 s en attente d'envoi) a été compté deux fois : l'envoi de la bibliothèque à la première connexion ne vide pas cette attente. Corrigé dans la 5.0.11. Données réparées, puis test refait le 25 décembre au soir avec Duskfade : 512 s ajoutées pour une partie de 515 s, sans rien compter deux fois. Un seul jeu essayé depuis la réparation.
- [x] **5.2 · Overlay (P1)**
  - Faire : activer l'overlay dans les propriétés de Kingdom Hearts HD ReMIX, lancer le jeu, puis Alt+H, ou le bouton M1/M2 réglé sur « Ouvrir l'overlay » (**Réglages > Captures d'écran > ROG Ally M1/M2**, à partir de la 5.0.12).
  - Attendu : l'overlay s'ouvre et se ferme, et le jeu reprend normalement.
  - Note : fait le 26 décembre avec M2 (voir 15.3).
- [ ] **5.3 · Compteur de FPS (P2)**
  - Faire : **Réglages > Général > Affichage et diagnostic**, activer le compteur, puis lancer le jeu.
  - Attendu : le compteur est en haut à gauche ; sa valeur est proche de celle d'Armoury Crate.
  - Note : le compteur s'affiche en haut à gauche de Kingdom Hearts (31 FPS, l'overlay indique 30), le 26 décembre. Reste à comparer avec Armoury Crate.
- [ ] **5.4 · Limite d'images par seconde (P1)** — jamais essayée dans un vrai jeu
  - Faire : clic droit sur le jeu > **Performances**, limite à 30, jouer 2 minutes. Recommencer à 40, 60, puis « Aucune ».
  - Attendu : le compteur se stabilise sur la limite, sans saccades. « Aucune » rend la vitesse d'origine.
  - Note :
- [ ] **5.5 · Limite sans overlay (P2)**
  - Faire : désactiver l'overlay de ce jeu, puis rouvrir **Performances**.
  - Attendu : un texte explique que la limite demande l'overlay.
  - Note :
- [ ] **5.6 · Quitter le jeu avec un raccourci (P1)**
  - Faire : en jeu, maintenir View + Menu. Recommencer au clavier avec Ctrl+Maj+Q.
  - Attendu : le jeu se ferme, et « Jeu fermé, retour à Marelle » s'affiche. **Attention :** ce qui n'est pas sauvegardé est perdu.
  - Note :
- [ ] **5.7 · Captures d'écran (P2)**
  - Faire : prendre une capture en jeu, puis une dans Marelle.
  - Attendu : les deux sont dans le dossier des captures et sur la page des captures.
  - Note : le 26 décembre, capture prise avec M1 dans Longshot et enregistrée dans `Pictures\Hydra\Longshot`. Dans Duskfade, elles étaient refusées après « Fermer le jeu », qui laissait tourner le vrai jeu : à refaire avec la 5.0.14 (15.12). Reste aussi : une capture dans Marelle, et la page des captures.
- [ ] **5.8 · Succès (P2)**
  - Faire : débloquer un succès facile dans un jeu suivi.
  - Attendu : une notification en jeu, puis le succès sur la page du jeu.
  - Note :
- [ ] **5.9 · Mode administrateur (P2)** — activé chez vous aujourd'hui
  - Faire : noter si 5.2 à 5.4 marchent. Désactiver l'option, redémarrer Marelle, refaire 5.2 et 5.3, puis la remettre comme avant.
  - Attendu : sans elle, seuls les jeux lancés en administrateur perdent l'overlay.
  - Note :

## 6. ROG Ally

La puissance et la fréquence d'écran n'ont jamais été essayées en vrai. Faites-le une fois sur batterie et une fois branché.

- [ ] **6.1 · Puissance (P1)**
  - Faire : noter le mode affiché par Armoury Crate. Dans **Performances**, mettre 13 W, lancer le jeu, regarder la consommation. Fermer le jeu. Recommencer avec 25 W.
  - Attendu : la puissance se rapproche de la valeur choisie, et le mode d'avant revient à la fermeture.
  - Note :
- [ ] **6.2 · Fréquence de l'écran (P1)**
  - Faire : choisir 60 Hz pour le jeu et le lancer. Regarder **Windows > Paramètres > Affichage > Affichage avancé** avant, pendant et après.
  - Attendu : 60 Hz pendant le jeu, puis la fréquence d'avant.
  - Note :
- [ ] **6.3 · Marelle s'arrête brusquement (P1)**
  - Faire : avec 13 W et 60 Hz choisis, lancer le jeu, tuer `Hydra Neo.exe` dans le Gestionnaire des tâches, fermer le jeu, puis rouvrir Marelle.
  - Attendu : au redémarrage, la puissance et la fréquence d'avant reviennent.
  - Note :
- [ ] **6.4 · Deux jeux de suite (P2)**
  - Faire : donner un profil différent à deux jeux, puis les lancer l'un après l'autre.
  - Attendu : chacun a son profil, et tout revient à la normale à la fin.
  - Note :
- [ ] **6.5 · M1 et M2 (P1)**
  - Faire : **Réglages**, section des captures, « ROG Ally M1/M2 ». Régler une action pour l'appui court et une autre pour l'appui long. Essayer dans Marelle, puis en jeu.
  - Attendu : chaque appui fait son action, une seule fois. M1 et M2 font la même chose, sauf si l'un des deux est associé à une touche dans Armoury Crate.
  - Note :
- [ ] **6.6 · M1 et M2 séparés (P3)**
  - Faire : associer M2 à une touche dans Armoury Crate, choisir cette touche dans Marelle, et donner une autre action à M2.
  - Attendu : deux actions différentes.
  - Note :
- [ ] **6.7 · Bouton Xbox (P1)**
  - Faire : l'activer dans **Réglages > Général**. Appuyer depuis le bureau, puis en jeu, avec « Ouvrir Marelle », puis « Ouvrir Big Picture ».
  - Attendu : Marelle vient devant et la Game Bar ne s'ouvre pas.
  - Note :
- [ ] **6.8 · Le bouton Xbox est rendu à Windows (P1)**
  - Faire : quitter Marelle, puis appuyer sur le bouton.
  - Attendu : il refait ce qu'il faisait avant Marelle.
  - Note :
- [ ] **6.9 · Veille (P1)**
  - Faire : mettre l'Ally en veille 5 minutes avec Marelle ouverte, puis avec un jeu lancé.
  - Attendu : au réveil, Marelle répond, la manette marche, vous êtes connecté, et la veille n'est pas comptée comme du temps de jeu.
  - Note :

## 7. Écran tactile (nouveau dans la 5.0.8)

Essayé seulement avec des touches simulées : tout est à refaire au doigt.

- [x] **7.1 · De haut en bas (P1)**
  - Faire : faire glisser le doigt dans l'accueil, la bibliothèque, le catalogue, une page de jeu et les réglages.
  - Attendu : la page suit le doigt, puis continue un peu sur son élan. Un nouveau toucher l'arrête.
  - Note : défilement vertical confirmé au doigt le 24 décembre.
- [ ] **7.2 · Toucher n'est pas glisser (P1)**
  - Faire : toucher une jaquette, puis glisser en partant d'une jaquette.
  - Attendu : toucher ouvre le jeu ; glisser ne l'ouvre jamais.
  - Note :
- [x] **7.3 · De côté (P1)**
  - Faire : glisser de côté sur la rangée de cartes de l'accueil et sur les choix en haut de la bibliothèque (s'il y en a plus que la largeur). En Big Picture, sur les captures et les souvenirs du profil.
  - Attendu : la rangée suit le doigt, et la page ne bouge pas de haut en bas.
  - Note : défilement horizontal confirmé au doigt le 24 décembre.
- [ ] **7.4 · En biais (P2)**
  - Faire : sur une de ces rangées, glisser en diagonale, puis de haut en bas.
  - Attendu : un seul sens à la fois. De haut en bas, c'est la page qui défile.
  - Note :
- [ ] **7.5 · Curseurs et carrousels (P1)**
  - Faire : déplacer au doigt un curseur des réglages, puis un carrousel de Big Picture.
  - Attendu : ils suivent le doigt comme avec la souris.
  - Note :
- [ ] **7.6 · Fenêtres et menus (P2)**
  - Faire : défiler dans une longue fenêtre posée sur la page, puis faire un appui long sur un jeu.
  - Attendu : seule la fenêtre défile, pas la page derrière. L'appui long ouvre le menu du jeu.
  - Note :

## 8. Big Picture, à la manette seule

Posez la souris et le clavier. Si vous êtes bloqué à un endroit, c'est un échec à noter.

- [ ] **8.1 · Se déplacer (P1)**
  - Faire : ouvrir Big Picture, parcourir tous les onglets avec LB et RB, ouvrir une page dans chacun, revenir avec B.
  - Attendu : le contour citron est toujours visible, et B revient au bon endroit.
  - Note :
- [ ] **8.2 · Barre du bas (P2)**
  - Faire : sur chaque page, essayer tous les boutons indiqués en bas.
  - Attendu : chaque bouton fait ce qui est écrit.
  - Note :
- [ ] **8.3 · Accueil (P1)**
  - Faire : A lance le jeu, X ouvre sa page, ↓ va vers « À découvrir ».
  - Attendu : comme indiqué, y compris au retour d'un jeu.
  - Note :
- [ ] **8.4 · Recherche et clavier à l'écran (P1)**
  - Faire : chercher un jeu avec le clavier à l'écran, y compris avec des accents.
  - Attendu : résultats justes, et le clavier se ferme avec B.
  - Note :
- [ ] **8.5 · Catalogues et filtres (P2)**
  - Faire : jeux PC, émulation et recomps : ouvrir le panneau de filtres, en mettre trois, tout effacer.
  - Attendu : la liste suit, et le contour ne se perd pas.
  - Note :
- [ ] **8.6 · Outils (P1)**
  - Faire : depuis Big Picture, ouvrir Bilan (profil), Ménage du disque (bibliothèque), puis Performances et Statut (menu Y d'un jeu).
  - Attendu : tout se règle à la manette, avec les mêmes valeurs qu'en mode fenêtre.
  - Note :
- [ ] **8.7 · Batterie (P2)**
  - Faire : comparer le niveau affiché à celui de Windows, branché puis débranché.
  - Attendu : même valeur, et l'état de charge suit.
  - Note :
- [ ] **8.8 · Quitter (P1)**
  - Faire : menu d'alimentation : quitter Big Picture. Y retourner, puis quitter Marelle.
  - Attendu : le premier revient à la fenêtre, le second ferme tout.
  - Note :

## 9. Recompilations et mods

- [ ] **9.1 · Catalogue (P1)**
  - Faire : ouvrir Recomps, défiler longtemps, filtrer par console, trier par étoiles, puis par date.
  - Attendu : fluide jusqu'en bas (plus de 3 600 portages), du plus récent au plus ancien par défaut, émulateurs compris.
  - Note :
- [ ] **9.2 · Installer et lancer (P1)**
  - Faire : installer un petit portage, suivre les étapes pour vos fichiers du jeu, puis le lancer.
  - Attendu : il s'installe, se lance, et arrive dans la bibliothèque avec son temps de jeu.
  - Note :
- [ ] **9.3 · TotK NS2E (P1)** — a échoué chez vous le 18 décembre
  - Faire : lancer son installation. Le 18 décembre, Marelle avait essayé d'ouvrir le `Setup.exe` de la v0.4.0 comme une archive.
  - Attendu : il s'installe, ou un message clair dit quoi faire. Une « Échec » sans explication est un échec du test.
  - Note :
- [ ] **9.4 · Longshot et Vodka (P1)** — corrigé dans la 5.0.10, à revérifier. Avait échoué chez vous le 24 décembre (« unsupported host »)
  - Avant : avoir la 5.0.10 installée. Garder votre copie du jeu Ocarina of Time à portée de main.
  - Faire (Longshot, votre copie actuelle) : ouvrir sa page, puis la lancer.
  - Attendu : elle se lance comme avant. Marelle ne la met pas à jour elle-même (son lanceur s'en charge), mais annonce une nouvelle version : voir 15.11.
  - Faire (Longshot, installation neuve) : seulement si vous acceptez de retirer votre copie de Marelle, avec un retrait qui garde les fichiers (voir 9.5). Choisir **Installer**, dans un autre dossier que `C:\Games`, puis **Lecture**, et donner votre copie du jeu au lanceur.
  - Attendu : « Prêt à jouer » après environ 25 Mo, puis le lanceur s'ouvre, construit le jeu, et le jeu démarre. Votre ancienne copie est intacte.
  - Faire (Vodka) : ouvrir sa page, dans la fenêtre puis en Big Picture.
  - Attendu : « Ce portage a été retiré du catalogue ». **Installer** est grisé dans la fenêtre, et Big Picture affiche « Plus disponible ». Si vous avez déjà une copie, elle se lance toujours. Ne pas chercher Vodka ailleurs : de faux sites distribuent des virus.
  - Déjà vérifié par Claude le 25 décembre : l'installation du lanceur de Longshot dans un dossier d'essai, et les deux pages dans les deux modes. Pas essayé : lancer le lanceur, construire le jeu, lancer votre copie.
  - Note : Longshot se lance depuis Marelle, le 26 décembre : 2 minutes de jeu, comptées. Reste à vérifier : l'absence de mise à jour proposée, l'installation neuve et la page de Vodka.
- [ ] **9.5 · « J'ai déjà le jeu » (P1)**
  - Faire : relier un dossier de portage déjà présent, le lancer, puis le retirer de Marelle (sans choisir de désinstaller).
  - Attendu : après le retrait, **le dossier et tous ses fichiers sont encore là**.
  - Note :
- [ ] **9.6 · Mises à jour (P1)**
  - Faire : si « Mises à jour prêtes » apparaît sur l'accueil, en mettre une à jour, puis **Tout mettre à jour**. Essayer aussi pendant que le portage tourne.
  - Attendu : une à la fois ; sauvegardes et réglages gardés ; « Fermez-le d'abord » s'il tourne.
  - Note :
- [ ] **9.7 · Mods depuis un site (P2)**
  - Faire : sur un portage installé qui les accepte (Zelda 64: Recompiled, Ship of Harkinian, Banjo: Recompiled, Unleashed Recompiled…), **Mods**, installer un petit mod, lancer le jeu.
  - Attendu : « Installé : … », et le mod est actif en jeu.
  - Note :
- [ ] **9.8 · Désactiver, retirer, ajouter un fichier (P2)**
  - Faire : désactiver le mod, lancer le jeu, puis le retirer. Ajouter ensuite un mod depuis le disque, puis un fichier qui n'en est pas un.
  - Attendu : le jeu redevient normal. Le mauvais fichier est refusé, sans rien changer.
  - Note :

## 10. Émulation

- [ ] **10.1 · Installer un émulateur (P1)**
  - Faire : en installer un que vous n'avez pas, puis suivre sa configuration.
  - Attendu : il passe à « Prêt », ou ce qui manque est nommé (BIOS, micrologiciel, cœurs, dossier de ROM).
  - Note :
- [ ] **10.2 · Dossier de ROM (P1)**
  - Faire : ajouter un dossier qui contient quelques jeux.
  - Attendu : jeux reconnus, bon nom, bonne console, jaquette.
  - Note :
- [ ] **10.3 · Lancer et quitter (P1)**
  - Faire : lancer une ROM de chaque console configurée, puis quitter avec View + Menu.
  - Attendu : le jeu démarre en plein écran, la manette marche, le temps est compté.
  - Note :
- [ ] **10.4 · Sauvegardes (P1)**
  - Faire : sauvegarder dans un jeu, quitter, relancer depuis Marelle.
  - Attendu : la sauvegarde est là.
  - Note :

## 11. Téléchargements

Utilisez un contenu libre, que vous avez le droit de télécharger.

- [ ] **11.1 · Pause et reprise (P1)**
  - Faire : lancer un téléchargement, le mettre en pause, reprendre, puis redémarrer Marelle au milieu.
  - Attendu : il reprend là où il en était.
  - Note :
- [ ] **11.2 · Coupure du Wi-Fi (P1)**
  - Faire : couper le Wi-Fi 1 minute pendant le téléchargement.
  - Attendu : il reprend, ou propose de réessayer, sans fichier abîmé.
  - Note :
- [ ] **11.3 · File d'attente et extraction (P2)**
  - Faire : mettre deux téléchargements dans la file, dont une archive, et changer leur ordre.
  - Attendu : l'ordre est respecté, et l'archive est extraite à la fin.
  - Note :

## 12. Comptes et jeu à distance

Chaque test demande un compte ou un second appareil. Ne notez jamais un mot de passe dans ce fichier.

- [x] **12.1 · Steam (P2)**
  - Faire : relier Steam dans **Réglages > Intégrations**.
  - Attendu : jeux, temps et succès arrivent, sans doublon. Le temps n'est pas compté deux fois.
  - Note : jeux et temps confirmés justes le 25 décembre. 215 jeux et 155 succès lus sur Steam, tous enregistrés, sans doublon. Essayé avec la version de développement : Steam a refusé sa page de connexion, et c'est la correction sortie dans la 5.0.11 qui a relié le compte. À refaire avec la version installée. Reste à essayer : jouer à un jeu Steam lancé depuis Marelle, son temps ne doit compter qu'une fois.
- [ ] **12.2 · RetroAchievements (P3)**
  - Faire : relier avec votre clé d'API web, puis ouvrir un jeu de console.
  - Attendu : la liste des succès s'affiche, avec ceux déjà débloqués.
  - Note :
- [ ] **12.3 · GOG, connexion (P2)** — jamais essayé avec un vrai compte
  - Faire : relier GOG dans **Réglages > Intégrations**. Un compte avec un jeu gratuit suffit.
  - Attendu : « {n} jeux GOG sur {total} sont dans la bibliothèque », et les absents sont nommés. Toujours relié après un redémarrage.
  - Note :
- [ ] **12.4 · GOG, installer et jouer (P2)**
  - Faire : **Installer depuis GOG**, lancer le jeu, puis le désinstaller.
  - Attendu : le jeu se lance, son temps est compté, et c'est le désinstalleur de GOG qui s'ouvre.
  - Note :
- [ ] **12.5 · Délier GOG (P3)**
  - Attendu : les jeux restent dans la bibliothèque.
  - Note :
- [ ] **12.6 · Sunshine : envoyer vos jeux (P3)** — jamais essayé en vrai
  - Faire : installer Sunshine sur l'Ally et créer son compte. Puis **Réglages > Général > Jouer sur un autre appareil > Ajouter mes jeux**. Ouvrir Moonlight sur un téléphone ou un autre PC et lancer un jeu.
  - Attendu : vos jeux sont dans la liste, vos propres entrées sont intactes, et le temps est compté dans Marelle.
  - Note :
- [ ] **12.7 · Sunshine : cas à part (P3)**
  - Faire : taper un mauvais mot de passe, arrêter Sunshine, puis **Retirer mes jeux**.
  - Attendu : un message clair à chaque fois, et seuls les jeux ajoutés par Marelle sont retirés.
  - Note :
- [ ] **12.8 · Moonlight : recevoir (P3)** — demande un autre PC avec Sunshine
  - Faire : installer Moonlight sur l'Ally, l'associer au PC, puis rouvrir Marelle.
  - Attendu : un bouton « Jouer depuis … » sur les jeux de ce PC ; il lance directement le jeu.
  - Note :

## 13. Hors ligne et solidité

- [ ] **13.1 · Préparer le hors-ligne (P2)**
  - Faire : **Réglages > Général > Bibliothèque & Mode hors-ligne > Télécharger les jaquettes et infos**. Annuler une fois en route, puis relancer.
  - Attendu : annuler marche tout de suite ; à la fin, un résumé donne les nombres.
  - Note :
- [ ] **13.2 · Mode avion (P1)**
  - Faire : passer en mode avion et redémarrer Marelle. Parcourir la bibliothèque dans les deux modes, lancer un jeu, changer un statut.
  - Attendu : démarrage normal, images présentes, jeu lancé, compte toujours connecté (le serveur est sur ce PC).
  - Note :
- [ ] **13.3 · Retour du réseau (P2)**
  - Faire : couper le mode avion sans redémarrer.
  - Attendu : le catalogue revient, et le temps joué hors ligne est gardé.
  - Note :
- [ ] **13.4 · Longue session (P2)**
  - Faire : laisser Marelle ouverte une demi-journée, avec quelques parties. Noter la mémoire au début et à la fin.
  - Attendu : pas de ralentissement, et la mémoire ne monte pas sans arrêt.
  - Note :
- [x] **13.5 · Relire les journaux (P1)** — Claude peut s'en charger
  - Faire : chercher les nouvelles lignes de `logs\error.txt` et de `logs\local-server.log`.
  - Attendu : aucune ligne « Unhandled panic ». Il y en a eu une le 24 décembre à 20 h 30 min 50 s, pendant la mise à jour vers la 5.0.7 (`recompilation-external-launch`) ; elle ne doit pas revenir.
  - Note : l'erreur `recompilation-external-launch` du 24 décembre, corrigée dans la 5.0.9, n'est revenue ni à la mise à jour vers la 5.0.9 ni à celle vers la 5.0.10.

## 14. Publier la 5.0.8, en dernier

À faire quand tous les P1 sont bons, et seulement quand vous décidez de publier.

- [x] **14.1 · Mise à jour automatique (P1)**
  - Faire : quitter la version portable et rouvrir la 5.0.7 installée. Publier la 5.0.8 avec le zip, l'installateur et `marelle-windows.yml`. Attendre ou choisir **Réglages > Général > Rechercher des mises à jour**, puis redémarrer.
  - Attendu : la 5.0.8 se télécharge et s'installe. Au redémarrage : « Marelle 5.0.8-devos est bien installée ».
  - Note : mise à jour vers la 5.0.8 confirmée le 24 décembre.
- [x] **14.2 · La notification (P1)**
  - Faire : cliquer dessus, puis redémarrer Marelle encore une fois.
  - Attendu : la page de la version 5.0.8 s'ouvre. La notification ne revient pas au second démarrage.
  - Note : notification confirmée le 24 décembre.
- [ ] **14.3 · Rien n'est perdu (P1)**
  - Attendu : compte, bibliothèque, statuts, profils de performances et mods sont tous là.
  - Note : compte, bibliothèque et temps de jeu gardés à la mise à jour vers la 5.0.12. Reste à vérifier : statuts, profils de performances et mods.
- [x] **14.4 · Version affichée par Windows (P3)**
  - Faire : regarder **Paramètres > Applications installées**.
  - Attendu : 5.0.8. Aujourd'hui, Windows affiche encore 5.0.6 alors que la 5.0.7 est installée.
  - Note : Windows affiche 5.0.12-devos depuis la mise à jour du 25 décembre.
- [ ] **14.5 · Installateur sur un PC neuf (P2)** — demande un autre PC ou une machine virtuelle
  - Faire : installer avec `Marelle-5.0.8-devos-setup.exe`, créer un compte, puis désinstaller.
  - Attendu : le serveur de ce PC démarre tout seul, sans rien choisir.
  - Note :

## 15. Nouveautés depuis la 5.0.11

À faire avec la version **installée**, pas avec la version de développement, et dans cet ordre. Après 15.3, faites 5.2 (overlay), 5.3 (compteur de FPS), 5.4 (limite d'images) et 6.5 (M1 et M2).

- [x] **15.1 · Passer à la 5.0.12 (P1)**
  - Faire : quitter la version de développement, ouvrir la Marelle installée, puis **Réglages > Général > Rechercher des mises à jour**. Quitter, puis rouvrir.
  - Attendu : « Marelle 5.0.12-devos est bien installée ». Compte, bibliothèque et temps de jeu sont là. Windows affiche 5.0.12 dans **Paramètres > Applications installées** (vaut aussi pour 14.3 et 14.4).
  - Note : fait le 25 décembre, de la 5.0.11 à la 5.0.12. Téléchargée seule et installée en quittant, sans erreur dans les journaux. Les 222 jeux, les temps de jeu, les 155 succès et le lien Steam sont là.
- [ ] **15.2 · Donner l'overlay à M1 (P1)**
  - Faire : **Réglages > Captures d'écran > ROG Ally M1/M2**, mettre « Ouvrir l'overlay » sur l'appui long de M1. Redémarrer Marelle, puis ouvrir les propriétés d'un jeu.
  - Attendu : le réglage est gardé, et les trois autres appuis n'ont pas changé. Sous « Overlay en jeu », le texte finit par « Sur la ROG Ally : M1 (appui long). »
  - Note : action mise sur l'appui long de M2, le 26 décembre ; les trois autres appuis n'ont pas changé. Réglage gardé après le redémarrage de la 5.0.13. Reste à vérifier : le texte dans les propriétés du jeu.
- [x] **15.3 · Ouvrir l'overlay avec M1 (P1)** — jamais essayé dans un jeu
  - Faire : activer l'overlay de Kingdom Hearts HD ReMIX, lancer le jeu, maintenir M1 une demi-seconde. Recommencer cinq fois. Essayer aussi sur le bureau, sans jeu.
  - Attendu : un appui ouvre, le suivant ferme, jamais les deux d'un coup. Le jeu reprend normalement. En bas de l'overlay : « M1 (appui long) » au lieu de « Alt+H ». Sans jeu, rien ne s'ouvre.
  - Note : fait le 26 décembre avec l'appui long de M2, dans Kingdom Hearts Birth by Sleep : six appuis, chacun compté une seule fois, et « M2 (appui long) » affiché. Les boutons Succès, Résumé, Capture et Erreur répondaient mal : ils ne montraient que des notifications d'essai, ils sont retirés dans la 5.0.13. Pas essayé sans jeu.
- [x] **15.4 · Jeu Steam lancé depuis Marelle (P1)**
  - Faire : noter le temps d'un jeu Steam installé (Stardew Valley par exemple). Le lancer depuis Marelle, jouer 5 minutes, le fermer, attendre une minute.
  - Attendu : environ 5 minutes de plus, pas 10.
  - Note : fait le 26 décembre avec Stardew Valley, de 4 h 28 à 4 h 43 (14 min 53 s). Le total passe de 74 h 06 à 74 h 21 : 15 minutes de plus, comptées une seule fois. Défaut trouvé : la partie compte 0 seconde dans l'activité du jour, donc elle manque au Bilan. Corrigé dans la 5.0.13 et revérifié le 26 décembre : après une partie de 5 min 11 s, le Bilan de décembre passe de 13 min 58 s à 19 min 08 s, et le total du jeu de 74 h 21 à 74 h 26.
- [ ] **15.5 · Catégorie Steam (P2)**
  - Faire : dans la bibliothèque, ouvrir la catégorie Steam. Puis masquer Steam dans **Filtres > Afficher les jeux de**. Regarder Big Picture (**Trier et filtrer > Comptes**), redémarrer, puis réafficher.
  - Attendu : masqués, ces jeux quittent la bibliothèque dans les deux modes, même après un redémarrage, et la catégorie reste. Réaffichés, ils reviennent tous.
  - Note :
- [ ] **15.6 · Temps joué avant le compte (P2)** — seulement si Phantom Blade Zero est encore installé
  - Faire : le rajouter à la bibliothèque **avec la 5.0.12**, noter son temps, puis y jouer 5 minutes.
  - Attendu : environ 5 minutes de plus. Une heure de plus voudrait dire que l'ancien temps est compté deux fois.
  - Note :
- [ ] **15.7 · Composants Windows (P2)**
  - Faire : ouvrir **Réglages > Compatibilité**, dans les deux modes. S'il manque quelque chose, l'installer et accepter la demande de Windows.
  - Attendu : « Tout est installé sur ce PC », ou la liste de ce qui manque. Après l'installation, l'état change sans redémarrer.
  - Note :
- [ ] **15.8 · Relier Steam de nouveau (P3)**
  - Faire : **Réglages > Intégrations**, dissocier Steam, puis le relier.
  - Attendu : les jeux venus de Steam partent, puis reviennent avec leur temps et leurs succès. Le temps joué dans Marelle (Duskfade, Elden Ring) ne bouge pas.
  - Note :

- [x] **15.9 · Overlay sans ses boutons d'essai (P2)** — nouveau dans la 5.0.13
  - Faire : passer à la 5.0.13, puis ouvrir l'overlay dans Kingdom Hearts avec l'appui long de M2.
  - Attendu : les boutons Succès, Résumé, Capture et Erreur ont disparu. M2 ouvre et ferme toujours l'overlay après la mise à jour (termine aussi 15.2).
  - Note : fait le 26 décembre sur la 5.0.13 : les quatre boutons ont disparu, et l'appui long de M2 ouvre et ferme l'overlay dans Duskfade et Longshot.
- [ ] **15.10 · Une partie Steam dans le Bilan (P1)** — nouveau dans la 5.0.13
  - Faire : noter le temps du jour dans le Bilan. Lancer un jeu Steam depuis Marelle, jouer 5 minutes, le fermer, attendre une minute, puis rouvrir le Bilan.
  - Attendu : environ 5 minutes de plus dans le Bilan, et autant sur la page du jeu, pas le double.
  - Note : le 26 décembre, le serveur a bien compté une partie de Stardew Valley : 310 s dans l'activité du jour et 300 s de plus sur le jeu. Reste à voir ce que le Bilan affiche.
- [ ] **15.11 · Mise à jour de Longshot annoncée (P1)** — nouveau dans la 5.0.15
  - Avant : passer à la 5.0.15, et ne pas encore avoir accepté la mise à jour dans Longshot. Dans Longshot, copier le dossier que montre **Saves > Open save folder**.
  - Faire : regarder **Mises à jour prêtes** sur l'accueil, dans la fenêtre puis en Big Picture. Presser **Lancer**, mettre à jour dans Longshot, puis le fermer.
  - Attendu : « 4.2.0 → 4.3.1 » dans la fenêtre, « Lancer · 4.3.1 » en Big Picture. Le bouton ouvre le lanceur de Longshot. Une fois Longshot à jour et fermé, l'annonce disparaît, la page du jeu dit 4.3.1 et la sauvegarde est là.
  - Note :

- [ ] **15.12 · Quitter Duskfade pour de bon (P1)** — nouveau dans la 5.0.14, jamais essayé avec le vrai jeu
  - Faire : passer à la 5.0.14 ou plus récente. Lancer Duskfade depuis Marelle, aller jusqu'au menu du jeu, puis appui court sur M2 (« Quitter le jeu »). Ensuite, relancer le jeu, ouvrir et fermer l'overlay, puis prendre une capture avec M1. **Attention :** ce qui n'est pas sauvegardé est perdu.
  - Attendu : le jeu quitte vraiment l'écran, et `Duskfade-Win64-Shipping.exe` n'est plus dans le Gestionnaire des tâches. Si Windows demande une autorisation pour le fermer, accepter : le jeu a plus de droits que Marelle. Au second lancement, la capture est enregistrée.
  - Note :

- [ ] **15.13 · Jeu reconstruit après une mise à jour (P1)** — nouveau dans la 5.0.15. **Pas possible sur ce PC pour l'instant** : aucune recomp installée ne convient
  - Avant : il faut une recomp que RecompLauncher a déjà construite avec votre copie du jeu, et qui a une mise à jour. Pas Longshot (son lanceur s'en charge) ni Mario Kart World (son propre écran de démarrage s'en charge). Il faudra en construire une depuis RecompLauncher, puis attendre une nouvelle version. Copier d'abord ses sauvegardes. Brancher la console : une construction peut durer 20 minutes ou plus.
  - Faire : lancer la mise à jour depuis **Mises à jour prêtes**. Pendant la construction, choisir « Arrêter » (en Big Picture : A deux fois), puis « Reconstruire », et attendre la fin.
  - Attendu : la carte affiche « Construction, x % », sans fenêtre noire, et **Jouer** attend la fin. « Arrêter » arrête vraiment, et la carte propose alors « Reconstruire ». À la fin, la carte disparaît et le jeu se lance avec ses sauvegardes.
  - Note :

- [ ] **15.14 · Installer par-dessus Marelle ouverte en administrateur (P1)** — nouveau dans la 5.0.18
  - Avant : activer « Exécuter en tant qu'administrateur » dans les réglages, puis rouvrir Marelle.
  - Faire : sans fermer Marelle, lancer l'installateur. Le faire une fois depuis la 5.0.17, puis une fois depuis la 5.0.18 ou plus récente.
  - Attendu : depuis la 5.0.17, l'installateur prévient que Marelle est en mode administrateur, puis Windows demande l'autorisation. Depuis la 5.0.18, Marelle se ferme seule, sans question. L'installation va au bout, et la bibliothèque est là à la réouverture.
  - Note : sans le mode administrateur, essayé le 27 décembre sur une copie, les deux cas passent.

- [ ] **15.15 · Jouer pendant que le Pi est éteint (P1)** — nouveau dans la 5.0.19
  - Avant : un jeu dont la sauvegarde automatique est activée, déjà synchronisé avec le Pi.
  - Faire : éteindre le Pi et lancer le jeu. Sauvegarder, quitter, puis rallumer le Pi sans fermer Marelle.
  - Attendu : le jeu se lance en quelques secondes. Un message dit que le serveur ne répond pas et que les sauvegardes restent sur ce PC. Environ une minute après le retour du Pi, « Vos sauvegardes sont à jour » s'affiche.
  - Les deux modifiées : si un autre appareil a joué entre-temps, « Quelle sauvegarde garder ? » s'affiche, et rien n'est remplacé avant votre choix. Copier la sauvegarde avant cet essai.
  - Note :

## 16. Nouveautés de la 5.0.20

À faire avec la version **installée**. Les tests 16.3 et 16.4 demandent la version 0.3.0 du serveur : le Pi l'a depuis le 28 décembre.

- [ ] **16.1 · Mise à jour signée (P1)**
  - Faire : passer de la 5.0.19 à la 5.0.20, puis de la 5.0.20 à la suivante quand elle existe.
  - Attendu : les deux mises à jour s'installent. Seule la seconde vérifie la signature : la 5.0.19 ne sait pas encore le faire.
  - Note :
- [ ] **16.2 · Pi rallumé pendant que Marelle est ouverte (P1)**
  - Faire : éteindre le Pi, ouvrir Marelle, attendre deux minutes, rallumer le Pi. Ne toucher à rien.
  - Attendu : une à deux minutes après son retour, la bibliothèque, les jeux Steam et les badges sont à jour sans redémarrer Marelle.
  - Note :
- [ ] **16.3 · Marelle sur le téléphone (P2)**
  - Faire : ouvrir l'adresse que donne **Réglages > Général > Mon serveur** sur le téléphone, se connecter, écrire une note et changer le statut d'un jeu.
  - Attendu : bibliothèque, Bilan et copies s'affichent. La note et le statut arrivent dans l'app, et une note écrite dans l'app arrive sur le téléphone.
  - Note :
- [ ] **16.3 bis · Piloter le PC depuis l'app Android (P1)**
  - Avant : serveur en 0.5.0, et Marelle à jour sur le PC.
  - Faire : sur le PC, **Réglages > Général > Téléphone**, associer le téléphone avec le code, allumer le pilotage et cocher ce téléphone. Sur le téléphone, page d'un jeu installé, **Lancer**, puis **Fermer le jeu**. Suivre un téléchargement dans **Mon PC** et le mettre en pause. Poser le widget sur l'écran d'accueil.
  - Attendu : le jeu démarre sur le PC et le téléphone le dit ; fermer demande deux appuis. Une fois le téléphone décoché, plus rien ne lui obéit. Marelle fermée sur le PC, le téléphone dit que le PC est éteint, et rien ne se lance à son retour.
  - Note :
- [ ] **16.3 ter · Jouer ici avec Moonlight (P2)**
  - Avant : Sunshine réglé sur le PC (12.6), Moonlight installé, associé et ouvert une fois sur le téléphone.
  - Faire : page d'un jeu, **Jouer ici**.
  - Attendu : Moonlight s'ouvre directement sur ce jeu.
  - Note :
- [ ] **16.4 · Une note par jeu (P2)**
  - Faire : menu d'un jeu > **Note**, dans les deux modes. Lancer ce jeu, ouvrir l'overlay.
  - Attendu : la note est sur la page du jeu, et l'overlay la montre.
  - Note :
- [ ] **16.5 · Profil sur batterie (P1)**
  - Faire : dans les performances d'un jeu, choisir d'autres valeurs sur batterie. Lancer le jeu branché, débrancher, attendre 10 secondes, rebrancher, quitter.
  - Attendu : puissance, fréquence de l'écran et limite d'images changent à chaque fois. En quittant, tout revient comme avant. Après une vraie partie sur batterie, la page du jeu dit combien de temps il tient.
  - Note :
- [ ] **16.6 · Taille des textes en Big Picture (P2)**
  - Faire : **Réglages > Big Picture > Taille des textes et des jaquettes**, essayer « Plus grande » puis « Très grande », parcourir quelques pages, revenir à « Normale ».
  - Attendu : rien n'est coupé, le doigt et la manette visent juste. « Normale » est exactement comme avant.
  - Note :
- [ ] **16.7 · Que jouer ce soir ? (P2)**
  - Faire : depuis « À finir » sur l'accueil, dans les deux modes. Changer le temps disponible, demander trois autres jeux, en lancer un.
  - Attendu : seulement des jeux installés, et une raison qui a du sens pour chacun.
  - Note :
- [ ] **16.8 · Actualités d'un jeu (P3)**
  - Faire : menu d'un jeu Steam, puis d'un portage > **Actualités**.
  - Attendu : les annonces de Steam en français quand elles existent, ou les notes de version du portage.
  - Note :
- [ ] **16.9 · Jeux Xbox, Ubisoft, EA et Battle.net (P2)** — jamais essayé avec un vrai jeu de ces magasins
  - Faire : **Réglages > Intégrations**, activer les jeux des autres magasins. Lancer un jeu Xbox ou Game Pass, jouer 5 minutes, quitter.
  - Attendu : les jeux installés arrivent dans la bibliothèque avec leur catégorie, le jeu se lance par son magasin, le temps est compté. Désactiver les retire de la bibliothèque sans rien désinstaller.
  - Note :
- [ ] **16.10 · Extrait vidéo dans un vrai jeu (P1)** — essayé seulement avec un faux jeu
  - Faire : **Réglages > Captures d'écran > Extraits vidéo**, activer. Jouer deux minutes, puis Alt+G. Recommencer avec l'action donnée à M1 ou M2.
  - Attendu : un message, et un fichier dans `Vidéos\Marelle\<jeu>` avec l'image et le son des dernières secondes. Le jeu ne ralentit pas.
  - Note :
- [ ] **16.11 · Extrait vidéo, cas difficiles (P2)**
  - Faire : un jeu en plein écran exclusif, un jeu en HDR, un casque branché pendant la partie.
  - Attendu : l'image n'est ni noire ni délavée, et le son continue après le casque. Noter ce qui se passe : l'HDR est le plus incertain.
  - Note :
- [ ] **16.12 · Marelle dans le mode Xbox (P1)** — jamais essayé pour de vrai
  - Faire : **Réglages > Général > Mode Xbox**, activer et accepter la demande de Windows. Ouvrir le mode Xbox (**Win + F11**, ou la vue des tâches). Ensuite, redémarrer la console si Windows y démarre dans ce mode.
  - Attendu : un fond prune, puis Marelle en Big Picture. **Paramètres > Jeux > Expérience plein écran** montre Marelle comme application d'accueil. Dans **Paramètres > Système > Avancé** (ou « Espace développeurs »), le mode développeur est comme avant.
  - Puis : désactiver le réglage. Le mode Xbox ouvre de nouveau l'application Xbox.
  - Note :
- [ ] **16.13 · Processeur au repos (P3)**
  - Faire : laisser Marelle réduite dix minutes, regarder le Gestionnaire des tâches.
  - Attendu : presque 0 % du processeur.
  - Note :

## 17. Nouveautés de la 5.0.21 : envies, objectifs, recherche, pause et iPhone

Il faut un serveur en version 0.6.0 : celui de ce PC, ou le Pi une fois mis à jour.

- [ ] **17.1 · Piloter le PC depuis l'iPhone (P1)** — lancer un jeu et mettre un port à jour : vus sur un iPhone 13 le 31 décembre 2026
  - Faire : dans Safari, ouvrir l'adresse du serveur suivie de `/phone`, se connecter, puis **Mon PC**. Sur le PC, **Réglages > Général > Téléphone** : activer, cocher « iPhone ». Lancer un jeu, le fermer, mettre un téléchargement en pause et le reprendre.
  - Attendu : rien n'est possible avant la case cochée. Ensuite chaque ordre se fait en quelques secondes et la page dit ce qui s'est passé. Case décochée : plus rien ne passe. Avec un serveur 0.6.1, la page d'un jeu propose **Fermer le jeu** tant qu'il tourne, et une mise à jour répond « C'est lancé ».
  - Note :
- [ ] **17.2 · Ajouter la page à l'écran d'accueil (P2)**
  - Faire : Safari > Partager > « Sur l'écran d'accueil », ouvrir l'icône, fermer, rouvrir le lendemain.
  - Attendu : toujours connecté, et toujours autorisé sur le PC.
  - Note :
- [ ] **17.3 · Suivre un prix (P1)**
  - Faire : ouvrir la page d'un jeu Steam absent de la bibliothèque, **Suivre le prix**. Ouvrir **Vos envies** (menu du profil), changer l'alerte, retirer le jeu. Recommencer en Big Picture (X et Y).
  - Attendu : le prix est celui de Steam en France. Une notification arrive quand le prix baisse jusqu'à l'alerte, une seule fois par baisse.
  - Note :
- [ ] **17.4 · Jeux gratuits (P2)**
  - Faire : regarder « Gratuits en ce moment » sur les deux accueils, comparer avec le site d'Epic, en ouvrir un.
  - Attendu : les mêmes jeux, la bonne date de fin, et la page officielle de la boutique dans le navigateur.
  - Note :
- [ ] **17.5 · Objectifs (P2)**
  - Faire : **Bilan > Mois**, régler « Jeux terminés » avec + et −, marquer un jeu comme terminé, revenir. Même chose à la manette.
  - Attendu : la barre avance, l'objectif est encore là après un redémarrage et dans le bilan du téléphone.
  - Note :
- [ ] **17.6 · Rechercher partout (P1)**
  - Faire : **Ctrl+K**, taper un jeu, « oled », « iphone » ; flèches puis Entrée. En Big Picture, bouton **View** (les deux carrés) depuis plusieurs pages, puis pendant un jeu.
  - Attendu : le bon résultat en premier, la bonne page s'ouvre. Pendant un jeu, View reste au jeu et View+Menu quitte toujours le jeu.
  - Note :
- [ ] **17.7 · Rappel de pause (P2)**
  - Faire : **Réglages > Général > Affichage et diagnostic**, « Toutes les 30 min », jouer 35 minutes.
  - Attendu : un seul message par-dessus le jeu, sans perdre la manette ni le plein écran.
  - Note :

---

## Quand publier

- Tous les **P1** des parties 0 à 13 sont `[x]`, ou l'échec est compris et accepté.
- Aucun test n'a fait perdre une donnée (3.7, 3.9, 4.9, 9.5, 9.6 et 10.4 surtout).
- Les échecs **P2** et **P3** sont notés ; ils peuvent attendre la version suivante.

## Mis de côté : le Raspberry Pi

À tester quand le Pi sera prêt : installation du serveur, mémoire utilisée sur 1 Go, découverte sur le réseau, transfert depuis ce PC avec le code d'invitation, changement d'adresse, plusieurs appareils sur le même compte, amis et messages entre deux comptes, copies de nuit, accès hors de chez vous.

## 18. Page du téléphone : ce soir, recomps, amis et succès

Il faut un serveur en version 0.7.0. Les durées (« encore environ 3 h ») demandent aussi Marelle 5.0.22 sur le PC : sans elle, les idées s'affichent sans durée.

- [ ] **18.1 · Ce soir (P1)**
  - Faire : **Ce soir**, choisir 30 min puis 4 h, « D'autres idées », et lancer un des jeux.
  - Attendu : seulement des jeux installés sur le PC, une raison qui a du sens, et le jeu démarre.
  - Note :
- [x] **18.2 · Installer un recomp (P1)**
  - Faire : **Recomps**, chercher « zelda n64 » ou un autre, ouvrir une fiche, **Installer sur…**, puis suivre dans **Mon PC**.
  - Attendu : l'installation avance dans **Mon PC**, puis le recomp est dans la bibliothèque du PC. Ses fichiers de jeu, s'il en demande, se donnent sur le PC.
  - Note :
- [ ] **18.3 · Succès (P2)**
  - Faire : page d'un jeu Steam, **Voir les succès**.
  - Attendu : les obtenus d'abord avec leur date, et la description des succès cachés reste secrète.
  - Note :
- [ ] **18.4 · Amis et messages (P2)**
  - Avant : un second compte sur le même serveur.
  - Faire : ajouter cet ami par son pseudo, accepter la demande de l'autre côté, s'écrire depuis le téléphone et depuis l'app.
  - Attendu : les messages arrivent des deux côtés en quelques secondes, et l'onglet compte ceux qui ne sont pas lus.
  - Note :
- [ ] **18.5 · Adresse à la maison (P2)**
  - Faire : **Réglages > Général > Mon serveur** et **Téléphone**, puis ouvrir l'adresse « à la maison » dans le navigateur du téléphone, en Wi-Fi.
  - Attendu : la page s'ouvre. L'adresse en `100.` est annoncée comme demandant Tailscale sur le téléphone.
  - Note :

## 19. Deux PC et leur alimentation

Il faut le serveur en version 0.8.0, et Marelle 5.0.23 sur les deux PC, connectés au même compte.

- [ ] **19.1 · Aussi sur l'autre PC (P1)**
  - Faire : ouvrir sur un PC la page d'un jeu installé sur l'autre.
  - Attendu : « Aussi sur » ou « Installé sur », le nom de l'autre PC et la taille. La ligne disparaît si l'autre PC décoche « Montrer à mes autres PC les jeux installés ici ».
  - Note :
- [ ] **19.2 · État du PC (P2)**
  - Faire : sur le téléphone, **Mon PC**.
  - Attendu : la batterie de la ROG et la place libre de chaque disque où il y a des jeux.
  - Note :
- [ ] **19.3 · Veille et arrêt (P1)** — jamais essayé pour de vrai
  - Avant : **Réglages > Général > Téléphone et autres PC**, cocher « Ils peuvent aussi mettre ce PC en veille… ». Enregistrer son travail.
  - Faire : depuis le téléphone, **Mettre en veille**, puis une autre fois **Éteindre**. Essayer aussi **Éteindre** pendant un jeu.
  - Attendu : une seconde touche confirme, le PC prévient, puis agit après 5 secondes. Pendant un jeu, il refuse de s'éteindre.
  - Note :
- [ ] **19.4 · Allumer (P2)** — jamais essayé pour de vrai
  - Avant : le PC gamer est relié par câble, et « Wake on LAN » est permis dans son BIOS.
  - Faire : le PC en veille, puis éteint, toucher **Allumer** sur le téléphone.
  - Attendu : il s'allume et apparaît dans **Mon PC** en deux minutes au plus, si Marelle s'ouvre avec Windows.
  - Note :
- [ ] **19.5 · Copier un jeu d'un PC à l'autre (P1)** — jamais essayé entre deux vrais PC
  - Avant : sur le PC qui a le jeu, **Réglages > Général > Téléphone et autres PC**, cocher « Laisser mes autres PC copier les jeux installés ici… ». Si Windows pose une question sur le réseau, accepter pour les réseaux privés. Commencer par un petit jeu qui ne vient ni de Steam, ni d'Epic, ni de GOG.
  - Faire : sur l'autre PC, ouvrir la page du jeu, **Copier depuis** ce PC.
  - Attendu : le bouton montre l'avancement et le temps restant, puis le jeu est prêt et se lance. Un jeu qui a besoin de son installateur (pilotes, registre) peut ne pas démarrer : le noter.
  - Note :
- [ ] **19.6 · Arrêter et reprendre la copie (P1)**
  - Faire : arrêter une copie au milieu, puis **Reprendre la copie**. Une autre fois, couper le Wi-Fi 30 secondes. Une autre fois, lancer le jeu sur le PC qui l'envoie.
  - Attendu : la copie reprend où elle en était. Après la coupure, elle continue seule. Si le jeu est lancé, elle s'arrête et le dit.
  - Note :
- [ ] **19.7 · Copier un recomp (P2)**
  - Faire : la même chose depuis la page d'un recomp.
  - Attendu : il est installé, avec sa version, et se met à jour comme avant.
  - Note :
- [ ] **19.8 · Installer un recomp sur l'autre PC (P2)**
  - Faire : depuis la ROG, page d'un recomp, **Installer sur** le PC gamer (dans **Options** en Big Picture).
  - Attendu : l'autre PC l'installe. S'il demande votre copie du jeu, c'est à faire là-bas.
  - Note :
- [ ] **19.9 · Reprendre sur l'autre PC (P1)**
  - Avant : un jeu installé sur les deux PC, avec la sauvegarde automatique.
  - Faire : jouer sur un PC, fermer le jeu, attendre l'envoi de la sauvegarde, puis ouvrir Marelle sur l'autre.
  - Attendu : l'accueil montre le jeu, « Joué aujourd'hui sur … ». **Reprendre ici** ramène la sauvegarde puis lance le jeu. « Pas maintenant » cache la proposition. En Big Picture, c'est la première case de **À finir**.
  - Note :

## 20. Réglages, captures, santé et notifications

Il faut le serveur en version 0.9.0, et la même version de Marelle sur les deux PC.

- [ ] **20.1 · Mêmes réglages partout (P1)** — jamais essayé entre deux vrais PC
  - Faire : **Réglages > Général > Téléphone et autres PC**, cocher « Garder les mêmes réglages sur tous mes PC » sur les deux PC. Changer le rappel de pause sur l'un, attendre quelques minutes, regarder l'autre.
  - Attendu : le réglage a suivi. Dossiers, écran, puissance, manettes et démarrage restent propres à chaque PC.
  - Note :
- [ ] **20.2 · Captures des deux PC (P1)** — jamais essayé entre deux vrais PC
  - Faire : **Bibliothèque > Captures et extraits**, **Réunir sur mon serveur** sur les deux PC. Prendre une capture et un extrait dans un jeu, le fermer, attendre dix minutes.
  - Attendu : ils apparaissent sur l'autre PC et sur la page **Captures** du téléphone, avec le nom du PC. Les anciennes captures ne partent pas.
  - Note :
- [ ] **20.3 · Bilan de santé (P2)**
  - Faire : chercher « santé » avec Ctrl+K, ouvrir **Bilan de santé**, dans la fenêtre puis en Big Picture.
  - Attendu : l'état du PC, du serveur et des copies de secours. Chaque point qui ne va pas dit quoi faire.
  - Note :
- [ ] **20.4 · Batterie par jeu (P2)**
  - Faire : sur la ROG débranchée, jouer au moins 20 minutes, puis rouvrir la page du jeu.
  - Attendu : l'autonomie estimée pour ce jeu, crédible par rapport à ce que vous constatez.
  - Note :
- [ ] **20.5 · Notifications sur le téléphone (P1)** — jamais essayé sur un vrai téléphone
  - Avant : suivre « Notifications et adresse sécurisée » dans `server/README.md`. Sur l'iPhone, ouvrir Marelle depuis l'icône de l'écran d'accueil.
  - Faire : **Notifications**, choisir, **Activer**, puis **Envoyer un essai**. Ensuite, installer un recomp sur le PC.
  - Attendu : l'essai arrive en quelques secondes, écran verrouillé compris, puis une notification quand le recomp est prêt.
  - Note :
- [ ] **20.6 · Démarrage et défilement (P2)**
  - Faire : ouvrir Marelle, puis faire défiler vite toute la page des recomps.
  - Attendu : la fenêtre s'affiche en une seconde environ et le défilement ne saccade pas.
  - Note :
- [ ] **20.7 · Télécharger un jeu depuis le téléphone (P1)** — jamais essayé pour de vrai
  - Avant : serveur en 0.10.0, Marelle ouverte sur le PC, avec au moins une source de téléchargement, et ce téléphone autorisé.
  - Faire : sur la page du téléphone, **Jeux**, **Télécharger sur le PC**, chercher un petit jeu, **Voir les versions**, en choisir une, toucher deux fois **Télécharger**. Recommencer avec le même jeu.
  - Attendu : les mêmes versions que sur le PC. Le téléchargement part dans le dossier habituel et se suit dans **Mon PC**. La seconde fois, c'est refusé : il est déjà dans les téléchargements.
  - Note :

## 21. Vocal, pause, extraits et autres ajouts de janvier 2027

Il faut le serveur en version 0.11.0.

- [ ] **21.1 · Parler avec un ami (P1)** — jamais essayé entre deux vrais PC
  - Avant : deux comptes amis sur le même serveur en 0.11.0, un casque sur chaque PC.
  - Faire : ouvrir **Vocal**, créer un salon, inviter l'ami, qui accepte. Parler chacun à son tour, puis ensemble, puis pendant un jeu. Couper et rétablir le micro.
  - Attendu : on s'entend clairement, sans écho ni retard gênant. Le nom de celui qui parle s'allume. Sans parler, le clavier et le ventilateur ne passent pas.
  - Note :
- [ ] **21.2 · Mettre un jeu en pause (P1)** — jamais essayé avec un vrai jeu
  - Faire : lancer un jeu hors ligne, le mettre en pause depuis sa page, puis le reprendre. Recommencer avec M1/M2 et depuis le téléphone. Une fois, fermer Marelle pendant la pause.
  - Attendu : le jeu s'arrête net, sans son, puis reprend où il en était. Fermer Marelle le fait reprendre. Ne pas essayer avec un jeu en ligne : il serait déconnecté.
  - Note :
- [ ] **21.3 · Revenir à une ancienne sauvegarde (P1)** — jamais essayé pour de vrai
  - Avant : un jeu avec plusieurs sauvegardes envoyées. Garder une copie de la sauvegarde à part.
  - Faire : dans les sauvegardes du jeu, choisir une ancienne version. Recommencer depuis la page du téléphone.
  - Attendu : le jeu s'ouvre avec l'ancienne partie, et celle d'avant reste dans la liste.
  - Note :
- [ ] **21.4 · Heures de téléchargement (P2)**
  - Faire : **Réglages > Téléchargements** : choisir des heures et la pause pendant le jeu. Lancer un téléchargement, puis un jeu.
  - Attendu : le téléchargement attend pendant le jeu et en dehors des heures, puis reprend seul.
  - Note :
- [ ] **21.5 · Couper un extrait (P1)**
  - Avant : un extrait pris avec Alt+G ou M1/M2, si possible juste après un succès.
  - Faire : **Bibliothèque > Captures et extraits**, **Couper** sur l'extrait (X en Big Picture). Changer le début et la fin, toucher le bouton du succès, **Enregistrer cette partie**.
  - Attendu : un second fichier apparaît à côté, image et son ensemble. L'original est toujours là. Il peut commencer jusqu'à deux secondes plus tôt que choisi.
  - Note :
- [ ] **21.6 · Sorties à venir (P2)**
  - Faire : ouvrir la page des prix suivis, en bas : **Ce qui sort bientôt**. Suivre un jeu qui sort dans les prochains jours.
  - Attendu : les dates sont justes, et une notification arrive le jour de la sortie.
  - Note :
- [ ] **21.7 · Page « En ce moment » et notifications (P1)** — jamais essayé sur un vrai téléphone
  - Avant : serveur en 0.11.0, notifications activées (20.5).
  - Faire : lancer un jeu sur le PC, ouvrir **En ce moment** sur le téléphone, obtenir un succès, laisser la batterie de la ROG descendre.
  - Attendu : le jeu et sa durée se suivent sur le téléphone, et les notifications choisies arrivent.
  - Note :
- [ ] **21.8 · Réponses rapides (P3)**
  - Faire : dans une discussion, toucher une des réponses toutes prêtes, dans la fenêtre et sur le téléphone.
  - Attendu : elle part aussitôt.
  - Note :
- [ ] **21.9 · Écran de veille (P2)**
  - Faire : en Big Picture, ne toucher à rien pendant cinq minutes, puis appuyer sur A. Le délai est dans **Réglages > Big Picture**.
  - Attendu : vos jeux et vos captures défilent avec l'heure. La première touche ramène Big Picture sans rien ouvrir. Rien ne s'affiche pendant un jeu.
  - Note :
- [ ] **21.10 · Succès dans l'overlay (P2)** — jamais essayé dans un vrai jeu
  - Faire : dans un jeu qui a des succès, ouvrir l'overlay (Alt+H ou M1/M2).
  - Attendu : le compte des succès, les cinq prochains, puis votre note. Un succès secret reste secret.
  - Note :
- [ ] **21.11 · Batterie de la manette (P2)**
  - Faire : brancher une manette sans fil, regarder le haut de Big Picture.
  - Attendu : sa batterie est affichée, et un message prévient en jeu quand il en reste 15 %.
  - Note :
- [ ] **21.12 · Modifier plusieurs jeux (P2)**
  - Faire : **Bibliothèque > Trier mes jeux**, cocher quelques jeux, changer le statut, la collection, les favoris. Recommencer en Big Picture.
  - Attendu : tous les jeux cochés changent, et eux seulement.
  - Note :
- [ ] **21.13 · Réglages conseillés (P2)** — jamais essayé entre deux vrais joueurs
  - Avant : serveur en 0.11.0.
  - Faire : menu d'un jeu, **Performance**, tout en bas : **Partager les miens**. Sur le compte de l'ami, **Reprendre**.
  - Attendu : l'ami voit la machine et les valeurs, et elles s'appliquent à son prochain lancement.
  - Note :
- [ ] **21.14 · Amazon Games et itch.io (P3)** — jamais essayé avec ces magasins installés
  - Faire : **Réglages > Intégrations**, la carte des magasins, **Activer** ou **Synchroniser**.
  - Attendu : leurs jeux installés arrivent dans la bibliothèque et se lancent.
  - Note :

## 22. Nouveautés d'Hydra (5.0.28)

- [ ] **22.1 · Jeu ajouté à la main sur deux PC (P1)**
  - Avant : serveur en 0.12.0, Marelle à jour sur les deux PC.
  - Faire : **Bibliothèque > +**, ajouter un jeu avec son programme, y jouer quelques minutes. Ouvrir la bibliothèque sur l'autre PC.
  - Attendu : il y est, avec son titre, ses images et son temps de jeu, mais sans programme.
  - Note :
- [ ] **22.2 · Jeux des magasins (P1)**
  - Faire : sur les deux PC, regarder les jeux Xbox, Ubisoft, GOG, Battle.net, EA, Amazon ou itch.io.
  - Attendu : chaque PC montre les siens, aucun n'est en double. En retirer un sur un PC ne change rien sur l'autre.
  - Note :
- [ ] **22.3 · Retirer un jeu ajouté à la main (P2)**
  - Faire : ajouter un jeu d'essai, attendre qu'il soit sur l'autre PC, puis le retirer.
  - Attendu : il disparaît aussi de l'autre PC, et ne revient pas.
  - Note :
- [ ] **22.4 · Vérifier les fichiers d'un torrent (P2)**
  - Faire : **Téléchargements**, menu d'un torrent terminé, **Vérifier les fichiers**.
  - Attendu : le contrôle avance, puis un message dit que tout est intact, ou propose **Réparer**.
  - Note :
- [ ] **22.5 · Temps de jeu avec un lanceur (P2)**
  - Faire : lancer depuis Marelle un jeu qui ouvre d'abord son propre lanceur, jouer quelques minutes, quitter.
  - Attendu : tout le temps passé dans le jeu est compté.
  - Note :
- [ ] **22.6 · Retour dans le catalogue (P3)**
  - Faire : descendre loin dans **Jeux PC**, ouvrir un jeu, puis **Retour**.
  - Attendu : la liste est là où vous l'aviez laissée.
  - Note :
