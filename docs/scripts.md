# Scripts et commandes de Calypso

**Ctrl+F10** ouvre l’éditeur. Donner un nom au script puis choisir **Enregistrer**. **Exécuter** lance le texte visible, y compris les changements en cours. Un script enregistré est disponible dans les listes d’ajout des barres et des menus, sous la forme « Script · nom ».

## Actions du clic droit

Lors du premier lancement, Calypso enregistre les actions dans `personal.scripts` de `~/.config/calypso/preferences.json`. Les scripts **Ouvrir en root** et **Ouvrir ce dossier en root** utilisent respectivement `{fichier}` et `{source}`. Pour changer l’éditeur, ouvrir **Ctrl+F10 → Scripts → Éditer en root**, adapter le programme et ses arguments, puis enregistrer. Garder `{selection}` séparé des options pour transmettre chaque chemin en un seul argument.

Deux fichiers Bash complètent ces scripts dans `~/.config/calypso/scripts/` ou sous `$XDG_CONFIG_HOME/calypso/scripts/`. On peut les modifier avec un éditeur de texte.

- `administrateur.sh` lance le programme avec `sudo`. Il utilise `SUDO_ASKPASS` ou, sur Packarch, `rofi_askpass` si un mot de passe est demandé. L’éditeur par défaut est `/usr/bin/geany`.
- `monter-iso.sh` utilise `udisksctl`, `losetup`, `findmnt` et `gdbus`. Il écrit sur sa sortie standard le point de montage que la commande `open-tab` reçoit dans `{sortie}`.

**Définir comme fond d’écran** appelle directement `commande wallpaper`. Les fichiers et les scripts personnels existants sont conservés. Les lancements suivants respectent les modifications et les suppressions.

## Exemple pour les photographies

```text
# Afficher les JPEG du dossier actif
filtre *.jpg
commande Tout sélectionner
commande Aperçu
```

La commande **Aperçu** bascule le panneau. Le script l’ouvre s’il était fermé. Pour retrouver la liste entière, vider le filtre en haut à droite ou exécuter une ligne `filtre` sans argument.

## Instructions

| Ligne | Effet |
| --- | --- |
| `volet gauche` ou `volet droite` | Définir le volet source |
| `aller Images/Bretagne` | Ouvrir un chemin relatif au volet actif. Les chemins absolus sont aussi admis. Le texte après le premier espace forme le chemin entier. |
| `filtre *.png` | Filtrer les noms visibles. Une ligne `filtre` seule efface le filtre. |
| `commande Miniatures` | Exécuter une commande de l’interface avec son nom exact, accents compris |
| `commande Copier VERS=/tmp SI_CONFLIT=recent` | Exécuter une commande avec des arguments, sans dialogue |
| `commande @Mon script CLÉ=valeur` | Passer à un autre script, qui lit `{CLÉ}`. Le script en cours s’arrête là. |
| `exec programme argument` | Exécuter un programme avec des arguments séparés dans le dossier source |
| `essayer programme argument` | Comme `exec`, mais un échec n’arrête pas le script |
| `chaque programme {fichier}` | Un lancement par élément sélectionné |
| `soit nom valeur` | Garder une valeur, relue par `{nom}` |
| `message texte` | Afficher un message |
| `si test`, `sinon`, `fin` | Choisir la suite. Les blocs s’emboîtent. |
| `arrêter` | Terminer le script |

Tests de `si` : `sélection`, `fichier`, `dossier`, `existe chemin`, `a = b`, `a != b`, `a contient b`, `confirme Question ?`. `non` devant un test l’inverse.

```text
# Description: Copier les images vers un dossier choisi
si non sélection
message Sélectionnez des images
arrêter
fin
commande Copier VERS={dossier:Destination} SI_CONFLIT=deux
exec /usr/bin/du -sh {source}
message Taille : {sortie}
```

## Arguments des commandes

| Commande | Arguments |
| --- | --- |
| Copier, Déplacer | `VERS`, `NOM` (masque), `SI_CONFLIT` (demander, recent, existant, ignorer, deux, remplacer), `CONFIRMER` (oui, non) |
| Liens (`link`, `link-relative`, `link-hard`) | `VERS` |
| Renommer, Nouveau dossier, Nouveau fichier | `NOM` |
| Corbeille | `CONFIRMER` |
| Aller à un dossier (`go`), `open-tab` | `CHEMIN` |
| Filtrer | `MOTIF` |
| Sélection par motif (`select-pattern`) | `MOTIF`, `MODE` (remplacer, ajouter, retirer), `REGEX`, `CASSE`, `DOSSIERS` |
| Trier (`sort`) | `PAR`, `ORDRE` (croissant, décroissant) |
| Groupes (`group`) | `PAR` (type, date, étiquette, dossier, aucun) |
| `find`, `duplicates` | `MOTIF`, `SOUS_DOSSIERS`, et `TEXTE` pour `find` |

Le bouton **Insérer une commande** donne les noms valides. On peut aussi les afficher avec `./target/release/calypso --liste-commandes`. La deuxième colonne indique le raccourci par défaut, la troisième un identifiant stable, accepté aussi dans les scripts. Les raccourcis personnalisés ne changent pas les noms utilisés par les scripts.

Chaque ligne contient une instruction. Les lignes vides et celles qui commencent par `#` sont ignorées. La syntaxe entière est vérifiée avant le lancement. Un script accepte jusqu’à 256 instructions. Les commandes internes passent par les mêmes boîtes de dialogue que les boutons. L’interpréteur attend la fin des chargements du volet actif et de la file de travaux. Une opération en erreur arrête la suite.

## Programmes externes

```text
exec zenity --info --text "Préparation de la sélection"
exec /home/camille/bin/classer.py {destination} {selection}
commande Actualiser
```

Adapter les chemins et les programmes à la machine. Le deuxième exemple suppose que le programme de classement est déjà présent et exécutable. Les guillemets servent à regrouper les mots d’un argument. Une variable peut être mêlée à du texte, comme `{nom}.png`.

| Argument | Valeur transmise |
| --- | --- |
| `{source}` | Dossier actif |
| `{destination}` | Dossier du volet opposé |
| `{fichier}` | Premier élément sélectionné |
| `{selection}` | Un argument par chemin sélectionné dans l’ordre visible. Un enfant déjà inclus par son dossier est omis. |
| `{nom}`, `{extension}`, `{nomcomplet}` | Parties du nom du premier élément |
| `{nombre}` | Nombre d’éléments sélectionnés |
| `{date}`, `{heure}`, `{date:%Y}` | Date du jour, heure, ou format choisi |
| `{presse-papiers}` | Texte du presse-papiers |
| `{saisie:Question|défaut}` | Réponse demandée à l’écran |
| `{dossier:Question}` | Dossier demandé à l’écran |
| `{sortie}`, `{code}` | Sortie et code de retour du dernier programme |

Le programme reçoit aussi les variables d’environnement `CALYPSO_SOURCE` et `CALYPSO_DESTINATION`. Une sélection requise et vide interrompt le script. Les espaces, apostrophes et signes dollar présents dans les noms de fichiers restent dans leurs arguments. Calypso n’interprète ni les tubes ni les redirections. On peut appeler explicitement un script Python, Bash ou tout autre exécutable de confiance.

Un programme externe s’exécute avec les droits de l’utilisateur. Ses propres modifications ne bénéficient pas des confirmations ni de l’annulation de Calypso. Vérifier le texte avant de l’exécuter. Le processus est suivi dans **Ctrl+J**. Un code de sortie non nul arrête la séquence, sauf avec `essayer`. La sortie est ajoutée au journal, 4 000 caractères au plus. L’arrêt demandé vise le processus lancé, sans garantie sur les programmes qu’il a lui-même démarrés.

Les scripts sont enregistrés dans la section `personal.scripts` des préférences en clair. N’y conserver aucun secret. Ils ne partent seuls que si l’onglet **Événements** l’autorise : au démarrage, à l’ouverture d’un dossier ou d’un onglet, à la fin d’un transfert. Cette option est désactivée au départ.

Un script peut avoir un raccourci dans **Préférences → Raccourcis**.

## Programmes en Rhai

Un script dont la première ligne commence par `//!` est un programme [Rhai](https://rhai.rs/book/). **Ctrl+F10 → Nouveau → Programme Rhai** donne un exemple complet. **Ctrl+Espace** complète le mot en cours.

```rhai
//! Description : Ranger la sélection dans un sous-dossier
fn champs() {
    [#{nom: "dossier", titre: "Nom du sous-dossier", type: "texte", valeur: "Tri"}]
}
fn executer(f) {
    commande("Déplacer VERS=" + cite(dossier() + "/" + f.dossier));
}
```

- `champs()` décrit un formulaire : `texte`, `nombre`, `case` ou `choix` (avec `choix: ["a", "b"]`). `executer(f)` reçoit les réponses. Sans ces fonctions, le programme s’exécute de haut en bas.
- `fichiers()` rend la sélection. Chaque fichier a `nom`, `base`, `extension`, `chemin`, `taille`, `dossier` et `date`. `dossier()` et `autre_dossier()` donnent les deux volets.
- `commande("…")` ajoute une ligne de script ordinaire. Toutes partent à la fin, avec leurs confirmations habituelles. `cite(…)` protège un nom.
- `lis(chemin)` rend au plus 60 Ko d’un fichier, `liste(chemin)` le contenu d’un dossier.
- `colonne(f)` calcule une colonne de la liste. Cocher une des trois colonnes dans l’éditeur, puis l’ajouter par un clic droit sur les titres.

**Droits.** Un programme ne peut rien lire ni lancer par défaut. **Lire des fichiers** ouvre `lis` et `liste` ; **Agir** ouvre `commande`, donc aussi `exec`. Ces droits valent pour le texte enregistré : le modifier les retire. Rhai n’a aucun accès direct au réseau ni aux fichiers, et une boucle sans fin est arrêtée. Une colonne n’a jamais le droit d’agir.
