use crate::columns::Shown;
use crate::{Column, GroupBy, LayoutMode};
use crate::{
    launchers::Launcher,
    thumbnails::{MAX, MIN},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    #[default]
    Details,
    Tiles,
    Thumbnails,
    /// Colonnes de noms, de haut en bas.
    List,
    Small,
    Large,
    /// Détails avec une miniature par ligne.
    Rich,
}
impl View {
    pub const ALL: [(Self, &'static str); 7] = [
        (Self::Details, "Détails"),
        (Self::Rich, "Détails avec miniatures"),
        (Self::List, "Liste"),
        (Self::Small, "Petites icônes"),
        (Self::Large, "Grandes icônes"),
        (Self::Tiles, "Mosaïques"),
        (Self::Thumbnails, "Miniatures"),
    ];
    pub fn label(self) -> &'static str {
        Self::ALL
            .into_iter()
            .find(|v| v.0 == self)
            .map_or("", |v| v.1)
    }
    /// Une ligne par fichier, avec des colonnes.
    pub fn rows(self) -> bool {
        matches!(self, Self::Details | Self::Rich)
    }
    /// Icône ou image au-dessus du nom.
    pub fn pictures(self) -> bool {
        matches!(self, Self::Thumbnails | Self::Large)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTab {
    pub path: PathBuf,
    pub sort: Column,
    pub reverse: bool,
    pub locked: bool,
    pub checks: bool,
    pub title: String,
    pub color: u8,
    pub roam: bool,
    pub partner: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub tabs: [Vec<SavedTab>; 2],
    pub current: [usize; 2],
    pub active: usize,
    pub mode: LayoutMode,
    pub hidden: bool,
    pub tree: bool,
    pub preview: bool,
    pub split: u16,
    /// Ancien masque, remplacé par `columns`.
    #[serde(skip_serializing)]
    pub disabled: [u8; 2],
    pub columns: [Vec<Shown>; 2],
    pub dual_tree: bool,
    pub tree_width: u16,
    pub preview_width: u16,
    pub views: [View; 2],
    pub sizes: [u16; 2],
    /// Taille de la fenêtre, et autres fenêtres de la disposition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<[u16; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<Workspace>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub label: usize,
    pub stars: u8,
    pub tags: String,
    pub note: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub general: crate::general::General,
    pub personal: crate::custom::Personal,
    pub sites: BTreeMap<String, crate::network::Site>,
    pub dark: bool,
    pub views: [View; 2],
    pub sizes: [u16; 2],
    /// Barres et menus. Absent : réglages d'origine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bars: Option<crate::bars::Setup>,
    /// Lus une dernière fois pour la reprise des réglages 0.3.
    #[serde(skip_serializing)]
    pub launchers: Vec<Launcher>,
    /// Jeux de barres enregistrés.
    pub bar_sets: BTreeMap<String, crate::bars::Setup>,
    /// Dossiers visités, le plus récent en premier.
    pub recents: Vec<PathBuf>,
    pub restore: bool,
    pub dual_tree: bool,
    pub session: Option<Workspace>,
    pub formats: BTreeMap<PathBuf, FolderFormat>,
    pub format_rules: Vec<crate::formats::Rule>,
    /// Ordre libre des fichiers, par dossier.
    pub orders: BTreeMap<PathBuf, Vec<String>>,
    pub favorites: Option<Vec<crate::places::Fav>>,
    pub pins: Vec<PathBuf>,
    pub aliases: BTreeMap<String, PathBuf>,
    pub pairs: Vec<crate::places::Pair>,
    pub visits: crate::places::Visits,
    pub layouts: BTreeMap<String, Workspace>,
    pub styles: BTreeMap<String, Workspace>,
    pub tab_groups: BTreeMap<String, crate::tabs::Group>,
    /// Préréglages de conversion ; le nom vide garde le dernier.
    pub recipes: BTreeMap<String, crate::recipe::Recipe>,
    /// Icône imposée à un dossier.
    pub folder_icons: BTreeMap<PathBuf, String>,
    pub collections: BTreeMap<String, Vec<PathBuf>>,
    /// Filtres tapés, le plus récent en premier.
    pub filters: Vec<String>,
    pub marks: BTreeMap<PathBuf, Mark>,
    pub labels: Vec<crate::labels::Label>,
    pub kinds: Vec<crate::kinds::Kind>,
    /// Types confiés au bureau même si Calypso sait les ouvrir lui-même.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub desktop_open: BTreeSet<String>,
    /// Gestionnaire par défaut avant Calypso, pour y revenir.
    pub manager_before: String,
    /// Code de la langue. Vide : le français.
    pub language: String,
    /// Fond de la liste, par dossier.
    pub folder_backs: BTreeMap<PathBuf, [u8; 3]>,
    pub shortcuts: BTreeMap<String, String>,
    #[serde(skip_serializing)]
    pub toolbar: Option<Vec<String>>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            general: Default::default(),
            personal: Default::default(),
            sites: Default::default(),
            dark: false,
            views: [View::Details; 2],
            sizes: [112; 2],
            bars: None,
            launchers: vec![],
            bar_sets: BTreeMap::new(),
            recents: vec![],
            restore: true,
            dual_tree: false,
            session: None,
            formats: BTreeMap::new(),
            format_rules: vec![],
            orders: BTreeMap::new(),
            favorites: None,
            pins: vec![],
            aliases: BTreeMap::new(),
            pairs: vec![],
            visits: BTreeMap::new(),
            layouts: BTreeMap::new(),
            styles: BTreeMap::new(),
            tab_groups: BTreeMap::new(),
            folder_icons: BTreeMap::new(),
            recipes: BTreeMap::new(),
            collections: BTreeMap::new(),
            filters: vec![],
            marks: BTreeMap::new(),
            labels: crate::labels::standard(),
            kinds: crate::kinds::standard(),
            desktop_open: BTreeSet::new(),
            manager_before: String::new(),
            language: String::new(),
            folder_backs: BTreeMap::new(),
            shortcuts: BTreeMap::new(),
            toolbar: None,
        }
    }
}
pub fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("calypso/preferences.json"))
}
impl Preferences {
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let mut settings: Self = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        settings.sizes = settings.sizes.map(|s| s.clamp(MIN, MAX));
        settings.general.slideshow_seconds = settings.general.slideshow_seconds.clamp(1, 60);
        settings.migrate(path)?;
        Ok(settings)
    }
    /// Réunit les quatre anciens réglages de barres. Le fichier d'origine est
    /// d'abord copié : sans copie, on ne touche à rien.
    fn migrate(&mut self, path: &Path) -> io::Result<()> {
        if self.bars.is_none() {
            self.bars = crate::bars::Legacy {
                toolbar: &self.toolbar,
                menus: &self.personal.menus,
                buttons: &self.personal.buttons,
                floating: self.personal.floating,
                launchers: &self.launchers,
            }
            .migrate();
            if self.bars.is_some() {
                let copy = path.with_extension("json.avant-0.4");
                if !copy.exists() {
                    fs::copy(path, copy)?;
                }
            }
        }
        self.toolbar = None;
        self.launchers.clear();
        self.personal.menus.clear();
        self.personal.buttons = None;
        self.personal.floating = false;
        Ok(())
    }
    /// Lecture simple, sans reprise des anciens réglages.
    pub fn peek(path: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    }
    /// Écrit nos changements par-dessus ceux des autres fenêtres. `base` est
    /// ce que cette fenêtre a lu ou écrit en dernier.
    pub fn save_changes(&self, path: &Path, base: &mut serde_json::Value) -> io::Result<()> {
        let ours = serde_json::to_value(self).map_err(io::Error::other)?;
        let theirs = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let merged = match &theirs {
            Some(theirs) if !base.is_null() && theirs != base => {
                crate::instances::merge(base, &ours, theirs)
            }
            _ => ours.clone(),
        };
        write(path, &merged)?;
        *base = ours;
        Ok(())
    }
    #[cfg(test)]
    pub fn save(&self, path: &Path) -> io::Result<()> {
        write(path, self)
    }
}
fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("Chemin de configuration invalide"))?;
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(tmp.as_file_mut(), value).map_err(io::Error::other)?;
        tmp.write_all(b"\n")?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderFormat {
    pub view: View,
    pub side: u16,
    pub sort: Column,
    pub reverse: bool,
    pub checks: bool,
    /// Ancien masque, remplacé par `columns`.
    #[serde(default, skip_serializing)]
    pub disabled: u8,
    #[serde(default)]
    pub columns: Vec<Shown>,
    #[serde(default)]
    pub then: Option<(Column, bool)>,
    #[serde(default)]
    pub grouping: GroupBy,
    #[serde(default)]
    pub group_reverse: bool,
    #[serde(default)]
    pub sieve: crate::sieve::Sieve,
}
impl Mark {
    pub fn filter_text(&self) -> String {
        let color = crate::labels::title(self.label);
        format!("{} {} {} {}", color, self.stars, self.tags, self.note).to_lowercase()
    }
}
