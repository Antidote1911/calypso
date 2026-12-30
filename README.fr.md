# Calypso · Guide détaillé

[Prise en main en anglais](README.md) · [Guide technique en anglais](README-technical.md) · [Scripts et commandes](docs/scripts.md) · [Suivi du développement](TODO.md)

Calypso est un gestionnaire de fichiers Linux à deux volets, écrit en Rust avec egui et eframe. Sa disposition reprend le [Lister de Directory Opus 13](https://docs.dopus.com/doku.php?id=basic_concepts:the_lister). La barre de chemin bleue désigne la source. L’autre volet est la destination par défaut.

## Lancement

Pour démarrer sans compiler, télécharger l’[AppImage Linux](https://github.com/Antidote1911/calypso/releases/latest), autoriser son exécution dans ses propriétés puis double-cliquer sur le fichier. **F1** indique la version.

Depuis le répertoire du projet, lancer le binaire optimisé. Les deux chemins sont facultatifs.

```sh
./target/release/calypso
./target/release/calypso "$HOME/Images" "$HOME/Documents"
```

Sans argument, Calypso restaure ses onglets de dossiers et la disposition précédente. Passer un chemin ouvre une nouvelle session à cet emplacement. La session active est enregistrée pour le prochain démarrage. On peut désactiver la restauration dans **Paramètres**. Les onglets de recherche et de doublons sont temporaires.

Pour compiler à partir des sources, utiliser une chaîne Rust stable récente avec un environnement Linux compatible OpenGL, Wayland ou X11. La compilation reste dans le répertoire `target/` de Calypso.

```sh
cargo build --release --locked
```

`make dist` regroupe le binaire, les sources et la documentation dans une archive sous `target/`. Après décompression, lancer `./target/release/calypso` depuis le dossier extrait.

L’installation est facultative. `make install` copie le binaire dans `~/.local/bin`, le lanceur de bureau et son icône dans `~/.local/share`. Le lanceur suppose que `~/.local/bin` figure dans le PATH de la session graphique. La commande ne change pas le gestionnaire de fichiers par défaut. Pour préparer un paquet, utiliser `make install DESTDIR="$PWD/target/paquet" PREFIX=/usr`.

Calypso ne nécessite pas Qt, KDE Frameworks ou le bureau Plasma. Les utilitaires suivants activent les fonctions correspondantes.

| Utilitaire | Utilisation |
| --- | --- |
| `xdg-open` et `xdg-terminal-exec` | Liens, fichiers sans application par défaut et terminal |
| `gio` | Application par défaut des fichiers, lanceurs issus des fichiers .desktop et opérations sur les volumes |
| GVFS avec ses modules FTP et SFTP, FUSE, `ssh` et `timeout` | Montages dans les deux volets |
| `ffmpeg` et `ffprobe` | Miniatures et lecture vidéo |
| `ffplay` | Son de l’aperçu et fichiers audio |
| `file` et `getent` | Type MIME et noms du propriétaire et du groupe dans les propriétés |
| `pdftoppm` et `pdfinfo` de Poppler | Rendu et pagination PDF |
| [7-Zip](https://www.7-zip.org/) avec la commande `7z` | Archives 7z, décompression RAR, chiffrement 7z et ZIP |
| [ExifTool](https://exiftool.org/) | Lecture et écriture de métadonnées intégrées |
| `avifdec`, `heif-convert`, `djxl`, `dcraw_emu` ou `magick` | Images AVIF, HEIC, JPEG XL, RAW et PSD |
| LibreOffice | Aperçu des documents bureautiques |
| `bsdtar`, `xorriso`, `unrar`, `rar` | Autres archives, ISO ; `rar` pour en créer |
| `secret-tool` et `ssh-add` | Mot de passe dans le trousseau, clé SSH |
| `plocate` | Recherche par index |
| `lp` (CUPS) | Impression |

### Exécution en administrateur

Quand Calypso s’exécute en tant que **root**, un bandeau rouge **MODE ADMINISTRATEUR (ROOT)** apparaît en haut de la fenêtre, y compris dans la visionneuse. Le titre porte aussi la mention **[ROOT]**. Calypso vérifie les droits effectifs du processus, quel que soit le lanceur utilisé. Les programmes ouverts depuis cette fenêtre peuvent hériter des droits administrateur.

Sur Packarch, si le paquet est installé et que `sudo calypso` fonctionne dans la session graphique, on peut réserver le clic droit d’un lanceur Waybar à ce mode. Dans le module `custom` du lanceur, ces deux actions utilisent le binaire installé. Le script `rofi_askpass` de Packarch demande le mot de passe si nécessaire.

```json
{
  "on-click": "/usr/bin/calypso",
  "on-click-right": "SUDO_ASKPASS=\"$HOME/.config/packarch/scripts/rofi_askpass\" /usr/bin/sudo -A -H -- /usr/bin/calypso"
}
```

## Navigation et personnalisation

- Paramètres → Configuration générale ou **Ctrl+Alt+P** ouvre les réglages de démarrage, de thème, d’affichage des deux volets, de transfert et de lecture. La fenêtre est rangée en pages, avec une recherche. Les couleurs, la police, la taille du texte, la hauteur des lignes et l’échelle se règlent dans **Couleurs** et **Texte et densité**. **Sauvegarde** exporte ou restaure les réglages. **Appliquer** enregistre les choix. **Annuler** ferme la fenêtre sans les modifier. La restauration de session et les présentations mémorisées par dossier restent prioritaires à l’ouverture.
- À chaque changement de dossier, l’arbre déplie le dossier courant et ses parents, puis replie les autres branches. Les branches ouvertes ou fermées à la main restent en l’état jusqu’au prochain changement de dossier. Pour désactiver ce suivi, décochez **Suivre le dossier actif** dans **Ctrl+Alt+P → Démarrage et volets**.
- Dans **Lister**, choisir un volet, deux volets côte à côte ou superposés, et un arbre partagé ou un arbre par volet. Dans une fenêtre étroite, la disposition s’adapte à la place disponible.
- Dans **Outils → Lier la navigation**, définir les deux dossiers actuels comme racines. Entrer dans un sous-dossier ouvre son équivalent dans l’autre volet s’il existe. Sortir de la racine désactive le lien.
- Cliquer sur le triangle d’un dossier en vue Détails pour déplier son contenu. Un double-clic ouvre le dossier. Un clic du milieu ouvre un dossier dans un nouvel onglet. Le clic droit sur un onglet permet de le verrouiller, de le dupliquer ou de fermer les autres.
- Un double-clic ou **Entrée** ouvre un fichier `.sh` avec l’application par défaut du bureau, même quand il est exécutable. Pour lancer le script, utiliser le clic droit → **Ouvrir → Exécuter**. Il doit avoir le droit d’exécution et indiquer son interpréteur avec `#!`.
- Les programmes Linux, les AppImages et les autres scripts exécutables avec interpréteur se lancent dans leur dossier. Les lanceurs `.desktop` exécutables passent par `gio launch`. Le clic droit → **Ouvrir** permet de choisir une autre application pour cette fois.
- Cliquer sur un en-tête pour trier. Le clic droit permet de masquer des colonnes et d’enregistrer la présentation de ce dossier. Le menu **Dossier** donne aussi accès aux deux vues à plat et au mode cases à cocher.
- Le menu **Favoris** sert à ajouter, retirer et réordonner les dossiers. **Paramètres → Dispositions enregistrées** conserve les deux groupes d’onglets, les vues, le tri et la disposition sous un nom.
- **Paramètres → Commandes et raccourcis** donne plusieurs combinaisons à une commande ou à un script. Cliquer sur **+** puis taper la combinaison. Un clic sur une combinaison permet de la désactiver, de la retirer ou de la prolonger en suite de touches. Les conflits sont listés en haut. Les boutons des barres se règlent avec **Ctrl+F9**.

## Lanceurs d’applications

Cliquer sur **+ Lanceur** dans la barre des favoris. On peut aussi passer par **Paramètres → Lanceurs d’applications** ou faire un clic droit sur une zone libre de la barre souhaitée.

1. Choisir la barre Menus, Opérations ou Favoris.
2. Sélectionner une entrée dans **Applications installées** ou renseigner un nom et une commande, par exemple `firefox --new-window`. Pour un chemin avec des espaces, placer le nom de l’exécutable entre guillemets.
3. Choisir ce que reçoit le programme au lancement. **Dossier actif** transmet le répertoire courant. **Sélection** ajoute chaque chemin sélectionné comme argument distinct. **Rien** lance simplement le programme.
4. Activer au besoin **Afficher uniquement l’icône**, puis enregistrer.

Un clic droit sur un lanceur ouvre son éditeur. On peut changer de barre, modifier sa position avec **À gauche** ou **À droite**, puis enregistrer. **Retirer** supprime le raccourci de Calypso et laisse l’application installée.

Les réglages de barres de la version 0.3 sont repris au premier lancement. L’ancien fichier est d’abord copié à côté, sous le nom `preferences.json.avant-0.4`.

Les applications sont recherchées dans les dossiers XDG `applications`. Les fichiers `.desktop` sont lancés avec `gio launch`. Une commande manuelle utilise directement un exécutable du PATH ou un chemin absolu. Les opérateurs du shell et les variables d’environnement ne sont pas interprétés.

## Menus, scripts et préréglages

- **Ctrl+F10** ouvre **Scripts, barres et menus**. Le [guide des scripts](docs/scripts.md) présente la syntaxe, les commandes internes, le lancement de programmes et les arguments de sélection.
- **Ctrl+F9**, le clic droit sur une barre ou **Paramètres → Personnaliser les barres** rendent les barres modifiables sur place. Glisser un élément le déplace, **Ctrl** le duplique, le lâcher hors des barres et des fenêtres le retire. Un menu se déplie d’un clic, ou au survol pendant un glisser. **Contenu d’origine** redonne un élément supprimé. **Ctrl+Z** et **Ctrl+Y** défont et refont. Rien n’est enregistré avant **OK**.
- L’onglet **Barres et menus** permet de retirer, réordonner ou ajouter des commandes, des scripts et des séparateurs. Il propose les quatre barres, tous leurs menus et les actions communes du clic droit sur un fichier. **Afficher cette barre** la montre ou la masque. **Rétablir cette liste** restaure le contenu initial et garde les lanceurs. Les actions qui dépendent du type de fichier restent automatiques.
- **Ctrl+F12** affiche ou masque la barre flottante. **Ctrl+F9** règle son contenu et ses options : fenêtre séparée, en colonne, repliée hors du pointeur.
- **Profils de raccourcis** enregistre un jeu de raccourcis et permet d’en rappeler un autre. Le bouton **Préréglages** conserve séparément les critères de recherche, les règles de renommage ou les options de synchronisation. Les dossiers d’une paire peuvent être mémorisés dans une disposition.
- **Ctrl+G** regroupe la liste par type, date, taille, première lettre ou n’importe quelle colonne, dans toutes les vues. Cliquer sur un titre de groupe sélectionne ses fichiers. Cliquer sur sa flèche le replie, et ses éléments quittent alors la sélection.
- **Vue → Ordre libre** permet de ranger les fichiers en les tirant. Le milieu d’un dossier reçoit les fichiers, ses bords les rangent à côté. L’ordre est enregistré par dossier.
- **Dossier → Format de dossier…** enregistre vue, colonnes, tri, groupes et filtre pour ce dossier, ses sous-dossiers, un motif, un type de contenu ou tous les dossiers. La règle la plus précise l’emporte. **Verrouiller le format** garde la présentation d’un onglet en changeant de dossier. La mémorisation automatique s’active dans **Préférences → Listes et miniatures**.
- Le clic droit sur la barre d’état choisit ses champs : durée, extensions, camembert des types, origine du format.

### Actions personnalisées du clic droit

Au premier lancement de cette version, Calypso ajoute les actions suivantes au profil de l’utilisateur. **Ctrl+F10 → Scripts** permet de les modifier. **Barres et menus** permet de les déplacer ou de les retirer du menu **Fichier** ou **Fond de liste**.

| Clic droit sur | Action | Résultat |
| --- | --- | --- |
| Une image ISO | Monter l’ISO | Monte le fichier en lecture seule avec UDisks et ouvre le volume dans un nouvel onglet. Pour le démonter, utiliser **Outils → Réseau et volumes**. |
| Un dossier ou le fond de liste | Ouvrir en root | Ouvre le dossier choisi ou le dossier courant dans une nouvelle fenêtre de `/usr/bin/calypso`, avec le bandeau rouge. |
| Une image | Définir comme fond d’écran | Utilise la même commande que la visionneuse, avec le script du bureau Packarch s’il est disponible. |
| Un ou plusieurs fichiers texte, de code ou de configuration | Éditer en root | Ouvre les fichiers dans une nouvelle instance de Geany avec `sudo`. |

Les scripts et leurs réglages sont conservés dans le [profil utilisateur](docs/scripts.md#actions-du-clic-droit). Une action supprimée ne revient pas au prochain démarrage.

## Types de fichiers, bureau et langue

- **Paramètres → Types de fichiers** définit des familles et ce que font leurs clics, leur menu et le dépôt.
- **Paramètres → Intégration au bureau** choisit Calypso comme gestionnaire par défaut et lance la **veille** : une icône de notification, la réponse à « Ouvrir le dossier » des autres applications et, si le bureau le permet, un raccourci global. Rien n’est actif au départ. `calypso --veille` la lance seule.
- **Fichier** propose les sommes de contrôle, la liste d’un dossier en HTML, texte ou CSV, le découpage et la jonction, les dossiers vides et les plus gros fichiers.
- **Préférences → Démarrage et volets → Langue** passe l’interface en anglais. Quelques phrases restent en français. **Créer une traduction ici** écrit un modèle pour une autre langue, à placer dans `~/.config/calypso/langues`.

## Réseau et volumes

**Outils → Réseau et volumes** ou **Ctrl+Maj+R** ouvre le carnet de sites. Choisir SFTP, FTPS, FTP, SMB ou WebDAV, puis saisir un hôte DNS ou IPv4, le compte, éventuellement le port et le dossier. Avec le port 0, le client utilise le port standard. Enregistrer un site mémorise ces informations dans les préférences ; **Rangé dans** le place dans un dossier du carnet. Calypso n’écrit pas le mot de passe : **Garder dans le trousseau** le confie au bureau. Une connexion perdue est refaite avec ce mot de passe. Le journal de connexion est dans la même fenêtre, avec les téléphones reconnus par GVFS.

Privilégier SFTP. Pour un nouvel hôte, Calypso montre l’empreinte et attend un accord explicite. Un agent SSH peut fournir la clé de l’utilisateur. FTP envoie les identifiants et les données en clair. Laisser le nom d’utilisateur vide pour un accès FTP anonyme.

La connexion passe par [GIO](https://man.archlinux.org/man/gio.1.en) et GVFS. Le point de montage sous `$XDG_RUNTIME_DIR/gvfs` s’ouvre dans le volet source. Les opérations dépendent des droits et des capacités du serveur. **Actualiser** relit la liste des volumes. **Monter** accepte un chemin de périphérique comme `/dev/sdb1`. Les boutons de démontage et d’éjection demandent l’opération au bureau sans la forcer.

Les partages NFS montés par Linux, y compris à la demande avec `autofs`, restent dans **Volumes**. Si la lecture du dossier ne progresse plus pendant cinq secondes, le volet signale que le partage ne répond pas. On peut continuer à naviguer ou réessayer avec **Ctrl+R** une fois le réseau disponible.

## Propriétés

Pour changer l’application par défaut, sélectionner un fichier et ouvrir **Alt+Entrée → Général → Ouvrir avec → Modifier…**. Cliquer sur une application l’associe à tous les fichiers de ce type MIME, sans ouvrir le fichier. On peut rechercher son nom ou cocher **Toutes les applications**. Par exemple, choisir **Geany** sur un fichier `.sh` modifie l’association du bureau pour `text/x-shellscript`.

Ce choix s’applique aussi aux images et aux archives que Calypso ouvre habituellement lui-même. **Ouvrir ce type dans Calypso** rétablit l’ouverture intégrée sans changer l’application du bureau. Les actions de double-clic configurées dans **Paramètres → Types de fichiers** restent prioritaires.

**Alt+Entrée** ou **Fichier → Propriétés** ouvre les propriétés de la sélection. Sans sélection, la fenêtre décrit le dossier courant. **Général** indique le chemin, le type, les tailles logique et sur disque, les dates disponibles et, selon le fichier, la cible du lien, les dimensions, le codec et la durée. **Droits d’accès** permet de modifier les permissions d’un fichier ou dossier ordinaire. **Détails** présente notamment le propriétaire, le groupe, l’inode, les attributs étendus et l’espace disponible.

Pour les dossiers et les sélections multiples, le calcul inclut les sous-dossiers et les fichiers cachés. Il ne suit pas les liens symboliques. Les liens physiques vers un même fichier comptent une seule fois dans la taille sur disque. Un avertissement signale un total partiel. Fermer la fenêtre arrête le calcul. L’onglet **Sélection** liste les chemins des éléments retenus.

## Miniatures et aperçu

Déplacer le **curseur au bas d’un volet** pour passer en vue Miniatures et régler leur taille de 48 à 256 pixels. Chaque volet a son propre réglage. Un double-clic sur le curseur rétablit 112 pixels. Les miniatures visibles sont générées à la demande avec deux tâches simultanées, un cache en mémoire de 64 Mio et le cache `~/.cache/thumbnails` commun aux applications du bureau. **Préférences → Listes et miniatures** règle le nombre de lignes du nom, le remplissage, l’aperçu des dossiers, ce cache et les bulles.

Sélectionner un fichier puis appuyer sur **F3**. Le volet d’aperçu affiche les images, le début des textes et une image fixe des vidéos. **Espace** ou un clic sur la vidéo démarre la lecture avec le son ou la met en pause. Le bouton **Son** coupe ou réactive la piste audio de la vidéo quand le volet est assez large. Le curseur sous la vidéo sert à changer de position.

- Les formats d’image pris en charge incluent JPEG, PNG, WebP, BMP, GIF, ICO, TIFF et SVG. Les GIF, APNG et WebP animés sont lus dans la visionneuse. Les SVG sont rendus sans ressources externes.
- Les vidéos locales utilisent les commandes `ffmpeg` et `ffprobe`. **Mosaïques** et **Miniatures** affichent une image du film. Si le début est noir, Calypso essaie deux autres positions. **Ctrl+R** relance les aperçus en échec. La lecture dépend des décodeurs installés et se limite à 15 images par seconde et 800 pixels sur le plus grand côté. Le son utilise un processus FFplay séparé. Un décalage est possible sur une machine chargée. Les fichiers MP3, FLAC, WAV, M4A, AAC, Opus et Ogg bénéficient des commandes de lecture et de déplacement.
- Le thème, les barres, les menus, les lanceurs, la vue et la taille des miniatures de chaque volet sont enregistrés dans `$XDG_CONFIG_HOME/calypso/preferences.json`, par défaut `~/.config/calypso/preferences.json`.

Les flèches et le champ **Page** en haut de l’aperçu permettent de parcourir un PDF multipage. **Ctrl+Maj+H** affiche un fichier en hexadécimal et ASCII, par blocs de 4 Kio. L’aperçu texte lit les 24 premiers Kio. Les inventaires d’archives montrent jusqu’à 500 entrées. Pour les TAR compressés, la lecture de l’inventaire s’arrête aussi après environ 64 Mio de données décompressées. Les boutons de zoom s’appliquent à l’aperçu décodé. Le clic droit → **Ouvrir** propose l’application par défaut, la visionneuse de Calypso, les autres applications du même type et **Autre application…**. Double-cliquer sur une image l’ouvre dans la visionneuse de Calypso ; **Préférences → Aperçu et lecture** permet de revenir à l’application du bureau, ou d’ouvrir directement en plein écran. Molette pour zoomer, tirer pour déplacer, bouton central pour la taille réelle, **R** pour pivoter l’affichage, **0** pour ajuster, **1** pour la taille réelle, double-clic ou Échap pour fermer. Le fichier n’est jamais modifié. Les images, vidéos et PDF du dossier sont en miniatures à gauche : cliquer pour les ouvrir, tirer le bord pour les agrandir, **T** pour les masquer. Le curseur en bas à droite règle le zoom. **F11** ouvre la visionneuse en plein écran. **F10** lance le diaporama avec un délai de quatre secondes par défaut, réglable de 1 à 60 secondes dans **Configuration générale**. Utiliser les flèches pour parcourir les médias, Espace pour suspendre et Échap pour revenir aux listes.

## Métadonnées intégrées

Sélectionner une image puis choisir **Édition → Métadonnées** ou **Ctrl+Maj+M**. Le volet travaille sur plusieurs fichiers à la fois et modifie aussi les balises de la musique. Il montre les balises EXIF, IPTC et XMP et permet de modifier douze champs, dont l’auteur, la date de prise de vue, la ville, le titre, la description et la note. Séparer les mots-clés XMP par un point-virgule et une espace.

**Écrire et vérifier** travaille sur une copie temporaire, relit les valeurs modifiées et vérifie que l’original n’a pas changé. En cas de succès, la version initiale est conservée à côté du fichier, avec la mention « avant Calypso ». La prise en charge des balises varie selon le format. Les étiquettes et notes de **Ctrl+E** restent propres à Calypso.

## Recherche, doublons et collections

**Ctrl+Alt+P**, section **Icônes**, choisit les icônes des fichiers et celles des barres : thème du système, icônes de Calypso ou un autre thème installé. **F5** relit les thèmes.

Tirer un **rectangle** depuis une zone vide ou depuis les colonnes Taille, Type, Modifié et Droits sélectionne les fichiers touchés. **Ctrl** inverse leur état, **Maj** les ajoute, **Échap** annule le geste. La liste défile près des bords. Tirer l’icône ou le nom déplace le fichier.

Le menu **Filtre**, ou la loupe du champ de filtre, ne montre que certains types de fichiers, extensions, dates ou tailles. Il reste actif d’un dossier à l’autre dans l’onglet, sauf les extensions. Une pastille bleue en bas du volet le rappelle ; cliquer dessus montre tout.

**Ctrl+F** filtre la liste courante. Il accepte un fragment de nom ou un masque comme `*.png`. **Ctrl+E** attribue une couleur, une note, des mots-clés et une description à la sélection. Filtrer avec `#rouge`, `#5` ou `#vacances` pour retrouver ces annotations. Elles sont associées aux chemins dans les préférences locales.

Dans **Outils → Rechercher**, saisir par exemple `*.jpg;*.png`, puis choisir la récursivité, la casse, les fichiers cachés, la taille et la date. La recherche de contenu lit le texte littéral dans les fichiers ordinaires. Les résultats s’ouvrent dans un onglet. **Ctrl+Entrée** montre l’original dans son dossier. Les parcours récursifs ne descendent pas dans les liens symboliques et sont limités à 200 000 résultats candidats.

La recherche de doublons regroupe les fichiers de même taille puis compare leurs empreintes BLAKE3. Plusieurs liens physiques vers un même fichier comptent une seule fois. **Sélectionner sauf un par groupe** conserve la première ligne visible de chaque groupe dans l’ordre actuel. Vérifier la sélection avant d’utiliser Suppr.

**Fichier → Collections** crée une liste de références à partir de la sélection, ou de la vue entière quand la sélection est vide. **Détacher** enlève les références de la collection. **Corbeille** agit sur les fichiers originaux. Quand le départ et l’arrivée d’un renommage externe sont observés ensemble, Calypso suit les favoris, les collections et les annotations. Un déplacement hors des dossiers surveillés peut laisser une référence manquante.

## Transferts et restauration

**F5** copie et **F6** déplace vers le dossier de l’autre volet. **Ctrl+C**, **Ctrl+X** et **Ctrl+V** permettent aussi de travailler dans un seul volet. Le presse-papiers de fichiers du bureau est utilisé lorsqu’il est disponible. L’intention de couper reste propre à Calypso. Un glisser-déposer interne copie par défaut. Maintenir Maj au dépôt pour déplacer. Le dépôt de fichiers locaux venant d’une autre application lance une copie.

Par défaut, le collage, les commandes de copie et de déplacement et le glisser-déposer lancent le transfert directement. **Paramètres → Configuration générale** permet de réactiver la confirmation et de choisir si le panneau des transferts s’ouvre automatiquement. La corbeille, la synchronisation et la reprise d’un lot interrompu conservent leur confirmation.

Transferts ou **Ctrl+J** affiche le fichier en cours, la destination, le pourcentage, le volume copié, le débit moyen, la file d’attente et le journal. Pour une copie, Calypso estime la taille du lot en arrière-plan, puis fait avancer la barre au fil des octets écrits. Les déplacements sur un même volume avancent par élément. Le pourcentage en bas du volet actif permet de rouvrir le panneau. **Pause**, **Reprendre** et **Arrêter** agissent sur le lot en cours. **Retirer** supprime un lot en attente. Les éléments déjà terminés restent en place.

En cas de conflit, on peut ignorer l’élément, conserver les deux ou, pour des fichiers ordinaires distincts, remplacer avec une sauvegarde nommée « avant Calypso ». Ces choix peuvent s’appliquer au reste du lot. **Fusionner** entre dans les deux dossiers et traite les conflits internes séparément.

Le journal conserve les 150 dernières opérations dans `transferts.json`, à côté des préférences. Au redémarrage, **Ctrl+J → Reprendre** présente les copies et déplacements interrompus. Vérifier les chemins puis confirmer. La reprise repart du premier élément de premier niveau encore en attente. Un fichier d’au moins 128 Mio copié directement reprend là où il s’était arrêté ; dans un dossier copié, le fichier en cours repart du début. Après une coupure brutale, un élément déjà terminé peut provoquer de nouveau un conflit.

Les copies préservent les liens symboliques, les permissions ordinaires et les dates de modification des fichiers réguliers. Sur les systèmes compatibles, elles conservent aussi les attributs `user.*`, les ACL POSIX d’accès et par défaut et les liens physiques entre fichiers du même lot. Les attributs privilégiés et les propriétaires ne sont pas recopiés. Pour changer de volume, Calypso copie, vérifie les contenus puis demande la mise à la corbeille de la source. Une vérification ou une mise à la corbeille impossible peut donc laisser deux copies.

**Ctrl+Z** propose d’annuler le dernier renommage ou déplacement local compatible de la session, dans la limite de 40 lots. L’annulation refuse une destination occupée ou une identité de fichier différente. **Fichier → Ouvrir la corbeille** permet de restaurer des éléments à leur emplacement d’origine.

## Renommage en série

Sélectionner des éléments puis appuyer sur **Ctrl+M** ou sur **F2** avec plusieurs éléments. Le modèle `Vacances-{n}` produit `Vacances-001.png`, `Vacances-002.png` et ainsi de suite si l’extension est conservée. `{nom}` représente le nom après remplacement. Le mode expression régulière accepte les captures comme `$1`. Décocher les lignes à exclure. Les noms invalides, déjà pris ou proposés plusieurs fois bloquent la validation.

## Comparaison et synchronisation

1. Ouvrir deux dossiers distincts, sans relation parent-enfant. Le bouton **Comparer** ouvre le panneau Synchroniser. **Outils → Comparer les noms** reste disponible pour la sélection rapide des noms absents.
2. Choisir le sens de copie ou cocher **Deux sens**. **Comparer le contenu** parcourt les sous-dossiers et calcule les empreintes des fichiers. Les liens symboliques et les fichiers spéciaux sont ignorés.
3. Vérifier les lignes proposées. Par défaut, seuls les éléments absents sont cochés. Pour les fichiers différents en mode bidirectionnel, la flèche privilégie la version la plus récente. Cliquer sur la flèche pour inverser le sens d’un fichier.
4. Cliquer sur **Synchroniser**, vérifier le nombre d’éléments dans chaque sens, puis confirmer. Les versions remplacées sont sauvegardées. Le mode miroir peut supprimer les éléments absents de la source. Vérifier les suppressions proposées avant de valider. Si une source ou une destination a changé depuis la comparaison, le lot s’arrête à l’élément concerné.

## Archives, conversion et export

- **Fichier → Créer une archive** propose ZIP, TAR, TAR.GZ et 7z. Pour chiffrer un ZIP ou un 7z en AES-256, entrer un mot de passe. Le format 7z chiffre aussi les noms. Le moteur externe utilisé pour le 7z et les ZIP chiffrés demande des éléments issus du même dossier. Le mot de passe est transmis à 7-Zip par son entrée standard.
- Double-cliquer sur une archive ou utiliser **Ctrl+Maj+A** pour parcourir son contenu. Entrer un mot de passe puis cliquer sur **Relire** si le catalogue est chiffré. Double-cliquer sur un dossier pour le parcourir. Sélectionner un fichier ou un sous-dossier puis **Extraire la sélection** conserve son chemin relatif. Le menu contextuel propose aussi l’ouverture dans l’application système.
- **Extraire une archive** crée un nouveau dossier. L’extraction est limitée à 16 Gio. Les liens ne sont pas recréés. Les RAR et RAR5 sont accessibles en lecture et extraction avec une version de 7-Zip qui le permet. La création d’un RAR nécessite la commande `rar`.
- **Outils → Convertir les images** crée des copies JPEG, PNG ou WebP, avec un côté maximal réglable. Les animations et les métadonnées ne sont pas reprises.
- **Fichier → Exporter la liste en CSV** exporte les lignes visibles dans l’ordre du tri, avec chemin, nom, taille, type, date et droits.
- **Fichier → Droits d’accès** modifie les bits de lecture, écriture et exécution d’un seul élément. Les changements ne sont pas récursifs.

## Raccourcis par défaut

| Raccourci | Action |
| --- | --- |
| Tab, Ctrl+Tab, Ctrl+Maj+Tab | Changer de volet, onglet suivant, onglet précédent |
| Ctrl+T, Ctrl+W, Ctrl+Maj+T | Nouvel onglet, fermer, rouvrir |
| Ctrl+L, Alt+←, Alt+→, Alt+↑ | Saisir un chemin, revenir, avancer, remonter |
| Ctrl+H, Ctrl+R, F8 | Fichiers cachés, actualiser, arbre |
| Ctrl+1, 2, 3, 5, 7, 8 | Détails, mosaïques, miniatures, petites icônes, détails avec miniatures, liste |
| Ctrl+Maj+V, Ctrl+Maj+C | Vue à plat des fichiers, cases à cocher |
| Ctrl+A, Ctrl+I, Ctrl+K | Tout sélectionner, inverser, calculer les tailles de dossiers |
| Ctrl+F, Ctrl+Maj+F, Ctrl+Maj+D | Filtrer, rechercher, trouver les doublons |
| Ctrl+Maj+S, Ctrl+J | Synchronisation, transferts et journal |
| Ctrl+D, Ctrl+B, Ctrl+Maj+L | Favori, collections, dispositions |
| F2, Ctrl+M, F7, Ctrl+N | Renommer, renommer en série, nouveau dossier, nouveau fichier |
| F3, F4, F10, F11 | Aperçu, double volet, diaporama, visionneuse |
| F5, F6, Suppr, Alt+Entrée | Copier, déplacer, corbeille, propriétés |
| Ctrl+Maj+Z, Ctrl+Maj+E | Créer une archive, extraire une archive |
| Ctrl+G, Ctrl+Maj+A | Groupes, navigateur d’archives |
| Ctrl+Maj+R | Réseau et volumes |
| Ctrl+Maj+M, Ctrl+Maj+H | Métadonnées, hexadécimal |
| Ctrl+F9 | Personnaliser les barres |
| Ctrl+F10, Ctrl+F12 | Scripts, barres et menus, barre flottante |
| Ctrl+Alt+P | Configuration générale |

## Vérification

`make check` lance le contrôle de formatage, Clippy et les tests Rust. Les tests de vidéo, de PDF et de déplacement entre volumes utilisent respectivement FFmpeg, Poppler et un système de fichiers distinct dans `/dev/shm` quand ils sont disponibles. La corbeille de test utilise un HOME et un dossier XDG temporaires. Les essais d’archives chiffrées et d’édition de métadonnées utilisent 7-Zip et ExifTool lorsqu’ils sont présents.

`make check-network` lance les essais FTP et SFTP sur la boucle locale avec deux sessions D-Bus privées, des ports temporaires et des données de démonstration. Il nécessite Python, pyftpdlib, Paramiko, OpenSSH, D-Bus et GVFS avec FUSE. Les répertoires d’essai restent sous `target/essais`.

L’affichage progressif commence après 256 résultats ou environ 250 ms de lecture. Les doublons sont affichés après comparaison des empreintes. Inotify suit les dossiers visibles, les sous-dossiers dépliés et jusqu’à 4 096 sous-dossiers par recherche ou vue à plat. Un changement ordinaire actualise les entrées concernées. En cas de débordement, une nouvelle analyse peut être nécessaire. Pour les montages réseau ou automatiques, les doublons et les dossiers hors surveillance, utiliser **Ctrl+R**.

Les [limites connues et les travaux en cours](TODO.md) sont suivis séparément.
