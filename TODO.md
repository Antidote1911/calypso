# Calypso : travail à faire

Les identifiants (A1, C4…) désignent les fonctions suivies dans ce document. Voir aussi le [guide détaillé](README.fr.md).

**P1** : gêne quotidienne, à faire d'abord. **P2** : attendu d'un équivalent d'Opus. **P3** : avancé ou de niche.

## Ce qui reste

1. **R6** : finir la traduction des phrases composées, essayer un lecteur d'écran.
2. **V4** : Wayland à 150 et 200 %, glisser vers une autre application sous X11.
3. **V1 et V2** : essais avec un vrai serveur distant, un périphérique amovible et une carte son.

Une case cochée peut garder des limites : elles sont écrites sur sa ligne.

## A. Sélection

- [x] **A1 · P1 · Rectangle de sélection.** Fait dans les trois vues, groupes compris : sens libre, Ctrl pour inverser, Maj pour ajouter, Échap pour revenir en arrière, défilement automatique près des bords (`src/lasso.rs`).
- [x] **A2 · P1 · Séparer « tirer un fichier » et « tirer un rectangle ».** Fait. L'icône et le nom déplacent le fichier, le reste de la ligne ou de la cellule trace le rectangle, même sur un fichier déjà sélectionné. Déposer un élément dans son propre dossier ne fait plus rien. En Mosaïques et Miniatures, seuls l'icône et le nom sont surlignés, cliquables et pris par le rectangle.
- [x] **A3 · P1 · Clavier complet.** Ctrl + flèches déplace le focus sans changer la sélection. Ctrl + Espace bascule l'élément. Inser bascule et descend. Dessiner un cadre de focus distinct de la sélection. Fait. Le cadre de focus a été vu à l’écran ; Inser et Ctrl + Espace ne sont couverts que par le code.
- [x] **A4 · P1 · Sélection par motif.** Dialogue avec `*.(mp3|m4a)`, expression régulière, ajouter, retirer ou remplacer. Ctrl+S est libre. Fait.
- [x] **A5 · P2 · Commandes de sélection.** Même extension, même nom sans extension, fichiers seuls, dossiers seuls, vers l'autre volet, restaurer la sélection précédente. Fait. Non essayé à l’écran.
- [x] **A6 · P2 · Boutons droit et central.** Rectangle au bouton droit suivi du menu contextuel. Rectangle au bouton central en inversion. Fait.
- [x] **A7 · P2 · Zone sélectionnée réglable.** Nom seul, largeur de la colonne ou ligne entière. Fait. Réglage dans Configuration générale, non essayé à l’écran.
- [x] **A8 · P3 · Sélection de cellules.** Ctrl + clic droit pour copier des colonnes, avec ou sans en-têtes. Fait. Copie des colonnes par commande, avec ou sans en-têtes ; pas de sélection de cellules à la souris.
- [x] **A9 · P3 · Mode Power et ouverture en un clic.** Sélection persistante, action de chaque bouton de souris au choix. Fait. Non essayé à l’écran.

## B. Icônes

- [x] **B1 · P1 · Moteur de thèmes freedesktop.** Fait (`src/themes.rs`) : `index.theme`, héritage, tailles, échelles, repli sur `hicolor`. Les lanceurs l'utilisent aussi.
- [x] **B2 · P1 · Choisir la source.** Fait dans Configuration générale : thème du système, Calypso ou un thème installé, séparément pour les fichiers et les barres, avec aperçu. Reste à lire le portail XDG quand GSettings est absent.
- [x] **B3 · P1 · Icônes de fichiers par type MIME.** Fait d'après le nom (`src/mime.rs`), avec les dossiers XDG, les exécutables et une flèche sur les liens. Le contenu n'est pas lu : un fichier sans extension connue garde une icône générale.
- [x] **B4 · P1 · Cache.** Fait : lecture et rendu hors du fil d'affichage, 24 Mo et 2 048 icônes au plus.
- [x] **B5 · P1 · Sélecteur d'icône.** Grille avec recherche et catégories, plus « choisir un fichier ». Sert aux boutons, lanceurs et favoris. Fait.
- [x] **B6 · P2 · Taille des icônes.** Petites et grandes, par barre et par vue. Fait. Réglage par barre ; la taille par vue passe par Ctrl + molette.
- [x] **B7 · P2 · Emblèmes et icônes propres.** Lien, lecture seule, lien cassé, icône imposée à un dossier. Fait : `view.rs`, `themes.rs`. « Changer l’icône du dossier » dans l’arbre et la palette.
- [x] **B8 · P3 · Jeux d'icônes empilés.** Ordre de priorité entre plusieurs jeux, import et modèle à compléter. Fait : « Plusieurs jeux… » dans la page Icônes, importation d'une archive, jeu modèle créé dans ~/.local/share/icons.

## C. Éditeur de barres et de menus

L'écran actuel est une liste de cases à cocher avec « Gauche » et « Droite ». Il ne modifie ni le libellé, ni l'icône, ni la fonction d'un bouton.

- [x] **C1 · P1 · Modèle unique.** Une barre est une liste d'éléments : bouton, menu, bouton-menu, séparateur, espace, champ ou groupe dynamique. Chaque élément porte libellé, bulle, icône, affichage, couleurs, raccourcis et fonction. Une barre et un menu partagent ce modèle.
  - Migrer `toolbar`, `personal.menus`, `personal.buttons` et `launchers` sans perte, avec sauvegarde des anciennes préférences et tests de migration.
- [x] **C2 · P1 · Mode Personnaliser.** Les vraies barres deviennent modifiables sur place, les autres actions sont suspendues. **OK** valide, **Annuler** rend l'état de départ. Accès par le menu, le clic droit sur une barre et un raccourci de secours toujours actif.
- [x] **C3 · P1 · Glisser-déposer.** Déplacer un bouton, le changer de barre, le mettre dans un menu qui s'ouvre au survol. Ctrl pour dupliquer. Repère d'insertion visible. Lâcher hors des barres pour retirer.
- [x] **C4 · P1 · Catalogue de commandes.** Onglet **Commandes** : catégories, icône, description, recherche, puis glisser vers une barre. Catégorie **Nouveau** pour bouton, menu, séparateur, espace et champ. Fait.
- [x] **C5 · P1 · Éditeur de bouton.** Double-clic pour modifier libellé, bulle, icône (B5), position du texte, couleurs, raccourcis et fonction. Bouton **Tester**. Mode simple sur une ligne, mode avancé sur plusieurs. Fait.
- [x] **C6 · P1 · Menu contextuel d'édition.** Modifier, couper, copier, coller, supprimer, insérer, début de groupe, convertir en menu ou en bouton-menu. Fait.
- [x] **C7 · P1 · Gestion des barres.** Créer, dupliquer, renommer, supprimer, afficher, ordonner. Placer en haut, en bas ou sur les côtés. Verrouiller. Taille des icônes et libellés par barre. Fait.
- [x] **C8 · P1 · Annuler et rétablir.** Annulation pendant l'édition, retour d'usine par barre ou global, aperçu des barres d'origine d'où tirer un élément supprimé.
- [x] **C9 · P2 · Sous-menus et trois fonctions.** Menus en cascade, action distincte au clic gauche, droit et central. Fait.
- [x] **C10 · P2 · Champs.** Chemin, recherche, filtre, taille des miniatures, espace libre. Largeur fixe ou étirée. Fait.
- [x] **C11 · P2 · Groupes dynamiques.** Volumes, favoris, récents, dispositions, sites, scripts. Fait. Sauf le groupe des sites, lié à S1.
- [x] **C12 · P2 · Déposer sur une barre.** Une application ouvre les options de lancement, un dossier crée un raccourci. Hors édition, déposer des fichiers sur un bouton les transmet au programme. Fait : un dossier, une application ou un programme lâché dans le vide d’une barre devient un bouton. Un bouton de programme, de dossier ou de script reçoit les fichiers. Les options se règlent ensuite avec Ctrl+F9.
- [x] **C13 · P2 · État des boutons.** Actif, grisé ou masqué selon la sélection, le type et le dossier. Fait.
- [x] **C14 · P2 · Tous les menus contextuels.** Fond de liste, en-têtes, onglets, arbre, chemin, visionneuse. Inclure les actions conditionnelles. Fait. Chaque ligne a une icône, désactivable dans Préférences → Icônes (`src/menus.rs`). Un menu ouvert, survoler son voisin l’ouvre.
- [x] **C15 · P2 · Jeux de barres.** Enregistrer et rappeler un ensemble. Affichage automatique selon la vue ou le dossier, par exemple une barre Images en Miniatures. Fait. Jeux de barres non essayés à l’écran.
- [x] **C16 · P2 · Partage.** Exporter, importer et coller un bouton ou une barre en texte. Montrer les commandes externes avant import. Fait. Import non essayé à l’écran.
- [x] **C17 · P3 · Barres flottantes indépendantes.** Vraies fenêtres, premier plan, verticales, masquage automatique. Le placement et le premier plan dépendent du compositeur Wayland. Fait : fenêtre séparée, premier plan, en colonne, repliée hors du pointeur. Le repli ne concerne pas les fenêtres séparées. Sous Wayland, le compositeur décide de la place et du premier plan.

## D. Commandes et raccourcis

- [x] **D1 · P1 · Commandes à arguments.** Des identifiants stables plutôt que des libellés français : `Copier VERS=… SI_CONFLIT=…`. Garder les anciens noms comme alias. Fait (`src/script.rs`) pour 17 commandes, listées dans `docs/scripts.md`. Les anciens noms restent acceptés. Seule Copier a été essayée à l’écran.
- [x] **D2 · P1 · Raccourcis.** Plusieurs touches par commande, recherche par touche et par nom, conflits listés, activation individuelle. Rendre modifiables les raccourcis réservés de `commands.rs`. Fait (`src/keys.rs`). Restent fixes : Tab, Espace, Échap, Inser, les flèches, Début, Fin et les pages. Désactiver, retirer et capturer une touche n’ont pas été essayés à l’écran.
- [x] **D3 · P2 · Commandes personnelles.** Nom, description, icône, paramètres. Utilisables partout comme une commande interne. Fait par les scripts : ligne `# Description:`, paramètres `@Nom CLÉ=valeur`, utilisables dans les barres, la palette et les raccourcis. L’icône se règle sur chaque bouton ; la ligne `# Icône:` est lue mais pas encore affichée.
- [x] **D4 · P2 · Variables.** Nom sans extension, extension, date, presse-papiers, saisie demandée, choix de dossier, un lancement par fichier ou un seul pour tous. Fait.
- [x] **D5 · P3 · Raccourcis globaux.** Par le portail XDG GlobalShortcuts quand le bureau le propose. Fait par le portail dans la veille. Non essayé : le bureau de ce poste ne propose pas ce portail.
- [x] **D6 · P3 · Séquences et raccourcis selon le contexte.** Liste, arbre, visionneuse. Suites de touches faites (`Ctrl+Y puis Ctrl+E`). Fait : clic sur une combinaison, puis liste, arborescence ou visionneuse.

## E. Affichage des fichiers

- [x] **E1 · P1 · Largeur et ordre des colonnes.** Redimensionner à la souris, double-clic pour ajuster, glisser un en-tête pour le déplacer. Les largeurs sont fixées dans `view.rs`. Fait.
- [x] **E2 · P1 · Défilement horizontal.** Ne plus masquer les colonnes quand le volet est étroit. Fait.
- [x] **E3 · P1 · Tri naturel.** `image2` avant `image10`. Options : dossiers mêlés aux fichiers, dossiers toujours alphabétiques. Fait.
- [x] **E4 · P1 · Choix des colonnes.** Créé, accédé, extension, propriétaire, groupe, étiquette, note, dimensions, durée, artiste, album, date de prise de vue, cible du lien, somme de contrôle. Chargement en arrière-plan. Fait.
- [x] **E5 · P2 · Vues manquantes.** Liste en colonnes, petites icônes, grandes icônes, Détails avec miniatures. Fait : Ctrl+8, Ctrl+5, menu Vue et Ctrl+7.
- [x] **E6 · P2 · Tri secondaire et tri manuel.** Maj + clic sur un en-tête, ordre libre enregistré. Fait (`src/order.rs`). Tirer les fichiers pour les ranger ; valable pour un dossier, sans groupes ni dossiers dépliés. Rangement essayé en Détails, à la souris simulée.
- [x] **E7 · P2 · Groupes.** Dans toutes les vues, par n'importe quelle colonne, avec clic pour sélectionner le groupe. Fait (`src/groups.rs`, `src/plan.rs`). Clic sur le titre pour sélectionner, sur la flèche pour replier.
- [x] **E8 · P2 · Fenêtre Format de dossier.** Colonnes, tri, groupes, affichage, filtres. Portée : ce dossier, ses sous-dossiers, un motif, un type de contenu ou tous. Fait (`src/formats.rs`). Le filtre enregistré couvre les types et les dossiers, pas le nom. Seule la portée « type de contenu » a été essayée à l’écran.
- [x] **E9 · P2 · Formats automatiques.** Mémorisation facultative, verrou de format, explication de l'origine du format actif. Fait. Mémorisation dans Préférences → Listes et miniatures, 2 000 dossiers au plus. Verrou non essayé à l’écran.
- [x] **E10 · P2 · Miniatures.** Noms sur plusieurs lignes, miniatures de dossiers, ajuster ou remplir, cache disque freedesktop partagé. Fait (`src/thumbcache.rs`). Miniatures relues par GLib. Le remplissage d’un carré n’a pas été essayé à l’écran.
- [x] **E11 · P2 · Barre d'état réglable.** Champs, ordre, durée des médias, compte par extension, camembert des types. Fait (`src/status.rs`). Clic droit sur la barre d’état pour choisir les champs.
- [x] **E12 · P2 · Bulles.** Contenu par type, avec miniature et métadonnées. Fait (`src/tips.rs`). Quatre familles : dossiers, images, sons et vidéos, autres. Pas de contenu par extension.
- [x] **E13 · P2 · Molette.** Ctrl pour la taille, Maj pour l'historique. Fait. Non essayé à l’écran.
- [x] **E14 · P3 · Apparence.** Colonnes figées, quadrillage, lignes alternées, barres de taille relative, dates relatives, fond par dossier. Fait : seul le nom peut être figé.

## F. Navigation

- [x] **F1 · P1 · Frappe directe.** Taper des lettres dans la liste saute au fichier, surligne les correspondances, F3 passe à la suivante. Réaffecter l'aperçu ou choisir une autre touche, car F3 est pris. Fait.
- [x] **F2 · P2 · Modes de frappe.** Préfixes pour filtrer, sélectionner, aller à un dossier, lancer une commande. Fait.
- [x] **F3 · P1 · Menus du chemin.** La flèche entre deux dossiers liste ses voisins. Clic droit sur un segment. Fait.
- [x] **F4 · P1 · Complétion du chemin** pendant la saisie, avec `~` et variables d'environnement. Fait.
- [x] **F5 · P1 · Historique.** Clic droit sur Précédent et Suivant, boutons latéraux de la souris, liste globale des récents. Fait.
- [x] **F6 · P2 · Favoris en dossiers.** Sous-menus, séparateurs, noms libres, icônes, ajout et tri par glisser-déposer. Fait : `places.rs`.
- [x] **F7 · P2 · Alias.** `/projets` pour un chemin long. Fait : `places.rs`, dans la barre d’adresse.
- [x] **F8 · P2 · Dossiers appariés.** Paires enregistrées, utilisées par le double volet, la navigation liée et la synchronisation. Fait : `places.rs`.
- [x] **F9 · P3 · Favoris automatiques** selon la fréquence. Fait : dossiers fréquents.

## G. Arborescence

- [x] **G1 · P1 · Menu contextuel.** Ouvrir dans un onglet ou l'autre volet, nouveau, renommer, copier, coller, corbeille, propriétés. Fait. Non essayé à l’écran.
- [x] **G2 · P1 · Suivre le dossier actif** : déplier et faire défiler, avec option pour l'arrêter.
- [x] **G3 · P1 · Navigation au clavier** et recherche dans l'arbre. Fait. Non essayé à l’écran.
- [x] **G4 · P2 · Racines au choix.** Ordre et visibilité : favoris, volumes, réseau, collections, corbeille, récents. Fait.
- [x] **G5 · P2 · Ouverture au survol** pendant un glisser. Branches épinglées. Fait dans l’arbre et sur les onglets, pas sur les dossiers de la liste.

## H. Onglets, fenêtres et dispositions

- [x] **H1 · P1 · Réordonner les onglets** à la souris, les passer d'un volet à l'autre, y déposer des fichiers. Fait.
- [x] **H2 · P2 · Plusieurs fenêtres.** Calypso n'en ouvre qu'une. Détacher un onglet, ouvrir un dossier ailleurs, instance unique facultative. Fait : `instances.rs`. Chaque fenêtre est un processus, les réglages sont fusionnés.
- [x] **H3 · P2 · Onglets.** Renommer, colorer, choisir la position, verrou avec ou sans navigation, onglets liés. Fait : `tabs.rs`.
- [x] **H4 · P2 · Groupes d'onglets** enregistrés. Fait.
- [x] **H5 · P2 · Sélecteur Ctrl+Tab** en liste. Fait.
- [x] **H6 · P2 · Styles.** Changer volets et panneaux sans changer de dossiers. Fait.
- [x] **H7 · P3 · Dispositions à plusieurs fenêtres** et écrans, selon les limites de Wayland. Fait pour les fenêtres et leur taille. La position et l’écran restent au choix du bureau.

## I. Recherche, filtres et collections

- [x] **I1 · P2 · Filtre composé.** Clauses Et, Ou, Non et sous-groupes sur nom, type, taille, dates, dimensions, étiquettes. Un seul composant pour la recherche, la sélection, la copie et la synchronisation. Fait : `clause.rs`.
- [x] **I2 · P2 · Barre de filtre par volet.** Expression régulière, extensions présentes, historique, « Tout afficher ». Fait.
- [x] **I3 · P2 · Recherche simple.** Expression régulière, plusieurs dossiers, exclusions, intervalle de dates, accents ignorés. Fait.
- [x] **I4 · P2 · Recherche indexée facultative** : plocate, Baloo ou Tracker s'ils sont présents. Fait : plocate, Baloo, LocalSearch ou Tracker.
- [x] **I5 · P2 · Requêtes enregistrées** relancées à l'ouverture. Sous-collections. Fait.
- [x] **I6 · P3 · Filtres globaux** pour ne jamais montrer certains fichiers. Fait.

## J. Opérations sur les fichiers

- [x] **J1 · P1 · Dialogue de conflit complet.** Miniatures, tailles et dates côte à côte. Remplacer, garder le plus récent, ignorer les identiques, renommer l'ancien ou le nouveau, pour un élément ou pour tous. Fait.
- [x] **J2 · P1 · Suppression définitive.** Maj+Suppr avec confirmation distincte. Calypso ne connaît que la corbeille. Fait.
- [x] **J3 · P1 · Ouvrir avec.** Applications du type MIME, choix par défaut, autre programme. Fait. Le clic droit a un sous-menu « Ouvrir » avec ces applications et la visionneuse (`src/opener.rs`).
- [x] **J4 · P1 · Glisser vers d'autres applications.** Seule l'entrée fonctionne. À étudier d'abord : winit n'offre pas cette sortie, il faudra sans doute passer par Wayland et X11. Fait. Dans les deux sens sous Wayland (`src/dnd.rs`), essayé avec Thunar. Sous X11, seule l’entrée marche.
- [x] **J5 · P1 · Couper reconnu par le bureau** (`x-special/gnome-copied-files` et équivalent KDE). Fait. Sous Wayland, lu et écrit. Sous X11, « couper » reste propre à Calypso.
- [x] **J6 · P2 · Copier sous, déplacer sous, dupliquer** avec jokers. Fait.
- [x] **J7 · P2 · Mise à jour** : tout ce qui est plus récent, ou seulement l'existant. Fait.
- [x] **J8 · P2 · Files parallèles** par disque, réordonnables, courbe de débit, temps restant, limite de vitesse. Fait.
- [x] **J9 · P2 · Mode sans surveillance.** Erreurs réunies à la fin, relance des échecs. Fait.
- [x] **J10 · P2 · Liens** symboliques absolus ou relatifs, et physiques. Fait.
- [x] **J11 · P2 · Création multiple.** Plusieurs dossiers, chemin imbriqué, modèles de `~/Modèles`. Fait.
- [x] **J12 · P2 · Coller du texte ou une image** en nouveau fichier. Fait.
- [x] **J13 · P2 · Menu de dépôt.** Copier, déplacer, lier au bouton droit. Action par défaut réglable. Fait.
- [x] **J14 · P2 · Droits récursifs, dates, propriétaire.** Élévation par polkit, limitée à l'opération. Fait. L’élévation par polkit n’a pas été essayée.
- [x] **J15 · P2 · Annulation étendue.** Liste des actions, copies, créations et corbeille. Fait. Jusqu’à 40 opérations. Un remplacement ou une suppression définitive ne s’annule pas.
- [x] **J16 · P3 · Vérifier après copie, effacement sécurisé.** Avertir que l'effacement n'est pas garanti sur SSD, Btrfs et ZFS. Fait.

## K. Renommage

- [x] **K1 · P1 · Renommer dans la liste.** F2 édite sur place, extension exclue. F2 alterne nom, extension et tout. Haut et bas passent au fichier voisin. Fait.
- [x] **K2 · P2 · Variables** de date, dossier parent, EXIF et musique. Fait.
- [x] **K3 · P2 · Règles.** Jokers, capitales par mot, retrait d'accents, insertion et suppression par position, enchaînement. Fait.
- [x] **K4 · P2 · Échanges de noms** et résolution automatique des doublons. Fait.
- [x] **K5 · P2 · Édition dans l'aperçu** et sous-dossiers. Fait.
- [x] **K6 · P3 · Règles par script.** Fait : Rhai, sans accès aux fichiers.

## L. Synchronisation et doublons

- [x] **L1 · P2 · Modes de comparaison.** Date, taille, contenu, tolérance d'une heure et de deux secondes. Fait.
- [x] **L2 · P2 · Miroir.** Suppressions affichées à part, corbeille par défaut, confirmation dédiée. Fait.
- [x] **L3 · P2 · Filtres et exclusions.** Résultat annoté dans les deux volets. Fait : pastilles sur les icônes des deux volets.
- [x] **L4 · P2 · Doublons.** Plusieurs racines, nom, taille ou contenu, taille minimale, choix par dossier préféré. Fait.

## M. Archives

- [x] **M1 · P2 · Archives comme des dossiers.** Navigation dans le volet, copier-coller et glisser dans les deux sens. Fait : `vault.rs`. ZIP, 7z, TAR (gz, xz, bz2, zst) ; RAR et ISO en lecture. Un fichier ouvert dans une autre application est une copie en lecture seule.
- [x] **M2 · P2 · Modifier** une archive : ajouter, renommer, supprimer, avec réécriture atomique. Fait. Pas d’annulation après une suppression dans une archive.
- [x] **M3 · P2 · Options.** Niveau, volumes, TAR.XZ et TAR.ZST, une archive par élément. Fait : `bundles.rs`.
- [x] **M4 · P2 · Extraire ici,** vers l'autre volet ou dans des dossiers séparés. Fait.
- [x] **M5 · P3 · ISO,** commentaire ZIP et création RAR si `rar` est installé. Fait. La création RAR n’a pas été essayée : `rar` n’est pas installé ici.

## N. Visionneuse et images

- [x] **N1 · P2 · Fenêtre séparée,** liée ou non à la sélection, avec barre réglable. Fait : fenêtre à part (`Visionneuse dans une fenêtre`), ou qui suit la sélection ; clic droit sur la barre pour choisir ses boutons. Fenêtres à part non essayées à l'écran.
- [x] **N2 · P2 · Manipulation.** Tirer pour déplacer, molette pour zoomer, taille réelle, ajuster, rotation, fond. Fait : fond du thème, noir, blanc, gris ou damier (touche B).
- [x] **N3 · P2 · Aperçu rapide** en surimpression, fermé par la même touche. Fait : Maj+Espace ouvre et ferme, sur environ 80 % de la fenêtre.
- [x] **N4 · P2 · Formats.** AVIF, HEIC, JPEG XL, PSD et RAW par outils facultatifs. GIF animé. Fait par outils facultatifs (avifdec, heif-convert, djxl, dcraw_emu, magick) ; GIF, APNG et WebP animés. HEIC et RAW non essayés avec de vrais fichiers.
- [x] **N5 · P2 · Texte.** Recherche, coloration, encodage. Markdown et documents bureautiques par convertisseur. Fait (`src/reader.rs`) : 4 Mo lus au plus, coloration jusqu'à 768 Ko. Documents bureautiques par LibreOffice, non essayés à l'écran.
- [x] **N6 · P2 · Conversion.** Aperçu avant et après, recadrage, rotation, qualité, préréglages, métadonnées gardées. Fait (`src/recipe.rs`) : préréglages gardés, AVIF si avifenc est là. WebP sans perte seulement.
- [x] **N7 · P3 · Tri de photos.** Marquer, retrouver dans une collection, comparer. Fait : touche M, collection « Photos retenues », deux images côte à côte avec zoom commun.
- [x] **N8 · P3 · Fond d'écran, impression, position GPS** sur une carte après accord. Fait : fond d'écran, impression si CUPS est là (absent ici, non essayée), carte OpenStreetMap après accord.

## O. Métadonnées et étiquettes

- [x] **O1 · P2 · Volet Métadonnées** ancré, mis à jour avec la sélection, édition de plusieurs fichiers. Fait (`src/metadata.rs`) : volet du bas, jusqu'à 200 fichiers à la fois, original gardé.
- [x] **O2 · P2 · Musique et vidéo.** Titre, artiste, album, piste, pochette. Fait : balises et pochette des formats lus par lofty (MP3, FLAC, OGG, Opus, M4A, WAV, MP4). MKV, WebM et AVI non.
- [x] **O3 · P2 · Étiquettes libres.** Nom, couleur, style, icône, attribution par motif. Colonne d'état. Fait (`src/labels.rs`) : nom, couleur, fond de ligne, icône, motif.
- [x] **O4 · P2 · Attributs `user.xdg.tags`** pour partager les étiquettes avec Dolphin. Fait : facultatif, avec la note et le commentaire. Non comparé avec Dolphin lui-même.
- [x] **O5 · P3 · Décalage horaire en lot** et copie de métadonnées entre fichiers. Fait : menu « Autres actions » du volet Métadonnées.

## U. Types de fichiers

- [x] **U1 · P2 · Éditeur de types et groupes.** Images, Musique, Archives… avec extensions et types MIME. Fait (`src/kinds.rs`).
- [x] **U2 · P2 · Actions par type.** Double-clic, clic central et modificateurs, menu contextuel, dépôt, bulle, texte des mosaïques. Fait : clics, menu, dépôt, bulle, mosaïques. Déposer sur une archive y ajoute les fichiers.

## Q. Scripts

- [x] **Q1 · P2 · Conditions, variables et sortie visible.** Journal, erreurs et codes de retour. Fait : `si … sinon … fin`, `soit`, `{sortie}`, `{code}`, sortie dans le journal.
- [x] **Q2 · P2 · Langage embarqué** à évaluer (Lua ou Rhai) avec droits explicites. Fait (`src/coded.rs`) : Rhai. Lire des fichiers et agir s'accordent script par script ; modifier le texte retire ces droits.
- [x] **Q3 · P3 · Événements.** Ouverture de dossier, fin de copie, démarrage. Désactivés par défaut. Fait, désactivé par défaut, onglet Événements de Ctrl+F10. Non essayé à l’écran.
- [x] **Q4 · P3 · Colonnes, commandes et dialogues** fournis par des scripts. Fait : fonctions `champs`, `executer` et `colonne`. Trois colonnes au plus, sans valeur pour les dossiers.
- [x] **Q5 · P3 · Éditeur** avec coloration, complétion et gestionnaire. Fait (`src/studio.rs`) : coloration, complétion (Ctrl+Espace), importation et exportation.

## R. Préférences et apparence

- [x] **R1 · P1 · Fenêtre de préférences** avec catégories, recherche et retour par page. Les réglages actuels sont répartis entre plusieurs dialogues. Fait : onze pages, recherche, valeurs d’origine par page. La recherche estompe les pages sans rapport, elle ne surligne pas le réglage.
- [x] **R2 · P2 · Thèmes complets.** Toutes les couleurs, polices, import et export. Suivre clair ou sombre du système. Fait pour treize couleurs par thème et la police, avec copie et collage du thème. Le suivi du bureau passe par GSettings et n’a pas été essayé.
- [x] **R3 · P2 · Polices et densité.** Taille du texte, hauteur des lignes, échelle. Fait et vu à l’écran à 130 %.
- [x] **R4 · P2 · Sauvegarde.** Exporter, restaurer, réinitialiser, copies datées. Fait : une copie par jour, dix gardées. Seule la copie quotidienne a été vérifiée ; restaurer et réinitialiser n’ont pas été essayés.
- [x] **R5 · P2 · Vie privée.** Effacer historiques et récents. Fait. Non essayé à l’écran.
- [ ] **R6 · P3 · Traductions.** Sortir les textes du code. Lecteurs d'écran par AccessKit. *En partie :* anglais fourni pour les menus, commandes, colonnes et textes fixes (`langues/en.txt`), autres langues par un fichier personnel ; boutons et lignes décrits aux lecteurs d'écran. Restent les phrases composées et quelques titres, et un essai avec Orca.

## S. Réseau et système

- [x] **S1 · P2 · Carnet de sites.** Dossiers, clé SSH, FTPS, SMB, WebDAV, trousseau Secret Service. Fait : SFTP, FTP, FTPS, SMB, WebDAV, dossiers, clé SSH, trousseau. Seuls FTP et SFTP ont été essayés avec un serveur.
- [x] **S2 · P2 · Journal de connexion,** reconnexion, reprise. Fait : journal, reconnexion automatique, reprise des lots par la file. Coupure réelle non essayée.
- [x] **S3 · P2 · Gestionnaire par défaut.** `inode/directory` et `org.freedesktop.FileManager1`, sur demande. Fait : fenêtre « Intégration au bureau », avec retour au gestionnaire précédent.
- [x] **S4 · P3 · Téléphones MTP** par GVFS. Fait : liste des appareils vus par GVFS. Aucun téléphone pour l'essayer.
- [x] **S5 · P3 · Icône de notification** et ouverture au démarrage de session. Fait (`src/daemon.rs`) : `calypso --veille`, facultative. Icône non vue dans une barre réelle.

## T. Outils

- [x] **T1 · P2 · Sommes de contrôle.** Calculer, copier, vérifier un fichier SHA256SUMS. Fait : SHA-256, SHA-1, SHA-512, MD5 ; fichiers de sommes vérifiés à l'ouverture de la commande.
- [x] **T2 · P2 · Liste de dossier.** Texte, HTML ou CSV, colonnes au choix, impression. Fait : HTML, texte ou CSV, sous-dossiers, impression par le navigateur.
- [x] **T3 · P3 · Découper et joindre** des fichiers. Fait : somme de l'original vérifiée à la jonction.
- [x] **T4 · P3 · Trouver les dossiers vides** et les gros fichiers. Fait : le résultat s'affiche dans le volet.

## Validations ouvertes

- [ ] **V1** · Mesurer les transferts sur un réseau distant à forte latence et sur différents serveurs. *Non fait :* demande un réseau distant réel.
- [ ] **V2** · Valider l'éjection physique d'un périphérique amovible et écouter la sortie sur une carte son. *Non fait :* demande un périphérique et une écoute.
- [x] **V3** · Reprendre une copie à l'intérieur d'un fichier et gérer les chemins non UTF-8 dans le journal. *Fait :* noms non UTF-8 gardés ; partiel repris par parts de 64 Mio pour un fichier d’au moins 128 Mio copié directement. Dans un dossier copié, le fichier en cours repart du début.
- [ ] **V4** · Tester A1, C3 et J4 sous Wayland et sous X11, à 100 %, 150 % et 200 %. Le rectangle (A1) n'a été essayé que sous X11 à 100 %. *En partie :* A1 et C3 réussis sous X11 à 100, 150 et 200 % (27 décembre 2026), et sous Wayland à 100 %. Restent Wayland à 150 et 200 %, et J4 : glisser vers une autre application n'existe pas sous X11.

## Déjà disponible, versions 0.2 et 0.3

Trois points étaient cochés trop largement et sont rouverts : la personnalisation des boutons (C), celle des menus (C6, C14) et la barre flottante (C17).

### Disponible en 0.2

- [x] Conserver la compilation dans le seul dossier `target` de Calypso.
- [x] Inventorier les grandes fonctions de Directory Opus et étudier les huit captures officielles.
- [x] Garder le Lister à trois barres, les lanceurs d’applications XDG, les thèmes et le curseur de miniatures indépendant dans chaque volet.
- [x] Choisir et ordonner les boutons de la barre Opérations, modifier les raccourcis des commandes proposées. Le véritable éditeur reste à faire (C).
- [x] Restaurer les favoris, onglets de dossiers et dispositions. Gérer plusieurs dispositions enregistrées.
- [x] Verrouiller et rouvrir les onglets, lier deux racines, proposer deux arbres et déplier des sous-dossiers dans Détails.
- [x] Mémoriser les présentations par dossier, masquer des colonnes et calculer la taille des dossiers.
- [x] Actualiser les dossiers courants lors des événements inotify.
- [x] Ajouter les vues à plat, les recherches récursives, les collections, les étiquettes, les notes et les doublons par contenu.
- [x] Renommer en série avec aperçu, expressions régulières et numérotation.
- [x] Gérer la file de transferts, les conflits, les déplacements entre volumes, le journal et l’annulation des déplacements locaux et renommages compatibles.
- [x] Comparer et synchroniser dans un ou deux sens, avec validation, sans suppression automatique.
- [x] Prendre en charge le presse-papiers de fichiers, le glisser-déposer interne et les dépôts externes de chemins locaux.
- [x] Créer et extraire des archives ZIP, TAR et TAR.GZ, exporter en CSV et convertir des images.
- [x] Afficher les images, la vidéo, le début des textes, la première page PDF et les inventaires d’archives. Ajouter le zoom, le plein écran et le diaporama.
- [x] Modifier les droits Unix, afficher les volumes montés et restaurer depuis la corbeille.
- [x] Vérifier le binaire optimisé, les scénarios graphiques et l’installation de l’entrée de bureau dans une racine d’essai.

### Disponible en 0.3

#### Fiabilité et gros volumes

- [x] Fusionner les dossiers en conflit avec arbitrage fichier par fichier.
- [x] Préserver les ACL POSIX, les attributs étendus utilisateur et les liens physiques pendant les copies sur systèmes compatibles.
- [x] Conserver le journal et proposer la reprise des lots de copie et de déplacement à partir de l’élément interrompu.
- [x] Surveiller les sous-dossiers dépliés et les résultats de recherche sans relancer une analyse complète.
- [x] Charger progressivement les grands résultats et mesurer le premier lot sur un montage FTP de test en boucle locale.

#### Navigation et contenus

- [x] Ajouter des groupes repliables par type, date, étiquette ou répertoire.
- [x] Parcourir et extraire sélectivement les archives, créer des ZIP et 7z chiffrés et extraire les RAR et RAR5.
- [x] Ajouter les connexions SFTP et FTP, la gestion des montages et l’éjection.
- [x] Lire les balises EXIF, IPTC et XMP, éditer douze champs et suivre les renommages externes observés dans les volets.
- [x] Ajouter le son, le multipage PDF et une vue hexadécimale.

#### Personnalisation

- [x] Modifier les menus principaux, les menus déroulants visibles des opérations et les commandes communes du clic droit. Ajouter un panneau flottant interne et des profils de raccourcis.
- [x] Ajouter des préréglages nommés pour les recherches, les renommages et la synchronisation.
- [x] Définir une interface de scripts et de commandes internes documentée.
