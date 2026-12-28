//! Rectangle de sélection. Les positions sont exprimées dans le contenu de la
//! liste, défilement compris : les lignes hors écran ne sont jamais dessinées.
use super::*;
use crate::plan::{Plan, without};
use eframe::egui::{Pos2, Rect, pos2};

const EDGE: f32 = 24.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Replace,
    Add,
    Invert,
}

type Ranges = Vec<std::ops::Range<usize>>;

pub struct Lasso {
    start: Pos2,
    end: Pos2,
    mode: Mode,
    base: BTreeSet<PathBuf>,
    path: PathBuf,
    /// Dernière zone appliquée, pour ne pas relire toute la liste à chaque image.
    applied: Option<Ranges>,
    /// Cases touchées dont ni l'icône ni le nom ne le sont.
    missed: BTreeSet<usize>,
    pub offset: f32,
    sideways: bool,
}

/// Zones visibles d'un fichier dans sa case.
pub type Boxes<'a> = &'a dyn Fn(Rect, &Entry) -> [Rect; 2];

impl Lasso {
    pub fn new(start: Pos2, mode: Mode, tab: &Tab, offset: f32) -> Self {
        Self {
            start,
            end: start,
            mode,
            base: tab.selection.paths.clone(),
            path: tab.path.clone(),
            applied: None,
            missed: BTreeSet::new(),
            offset,
            sideways: false,
        }
    }
    pub fn rect(&self) -> Rect {
        Rect::from_two_pos(self.start, self.end)
    }
    fn forward(&self, sideways: bool) -> bool {
        if sideways {
            self.start.x <= self.end.x
        } else {
            self.start.y <= self.end.y
        }
    }
    /// Vitesse de défilement, en points par seconde, près des bords du volet.
    pub fn speed(pointer: f32, top: f32, bottom: f32) -> f32 {
        let over = if pointer < top + EDGE {
            pointer - top - EDGE
        } else if pointer > bottom - EDGE {
            pointer - bottom + EDGE
        } else {
            0.
        };
        over.clamp(-100., 100.) * 14.
    }
}

impl Tab {
    pub fn drag_lasso(&mut self, end: Pos2, plan: &Plan, boxes: Option<Boxes>) {
        let Some(mut lasso) = self.lasso.take() else {
            return;
        };
        if lasso.path != self.path {
            return;
        }
        lasso.end = pos2(end.x, end.y.max(0.));
        lasso.sideways = plan.sideways;
        let area = plan.touched(lasso.rect());
        let missed = match boxes {
            Some(boxes) => self.missed(lasso.rect(), &area, plan, boxes),
            None => BTreeSet::new(),
        };
        if lasso.applied.as_ref() != Some(&area) || lasso.missed != missed {
            // Les cases écartées reviennent d'abord à l'état de la grille.
            if lasso.applied.is_some() {
                self.flip_lasso(&lasso, &lasso.missed);
            }
            self.apply_lasso(&lasso, &area);
            self.flip_lasso(&lasso, &missed);
            if let Some(i) = self.selection.anchor.filter(|i| missed.contains(i)) {
                let last = self.filtered.len();
                let near = if lasso.forward(plan.sideways) {
                    (i..last).find(|i| !missed.contains(i))
                } else {
                    (0..i).rev().find(|i| !missed.contains(i))
                };
                let near = near.filter(|&i| self.selection.paths.contains(&self.entry(i).path));
                self.selection.anchor = near;
                self.selection.cursor = near;
            }
            lasso.applied = Some(area);
            lasso.missed = missed;
        }
        self.lasso = Some(lasso);
    }
    /// Seules les cases du bord peuvent être touchées à côté de leur contenu.
    fn missed(&self, r: Rect, area: &Ranges, plan: &Plan, boxes: Boxes) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        for i in area.iter().cloned().flatten() {
            let cell = plan.cell(i);
            if r.contains_rect(cell) {
                continue;
            }
            let hit = |b: &Rect| {
                r.right() > b.left()
                    && r.left() < b.right()
                    && r.bottom() > b.top()
                    && r.top() < b.bottom()
            };
            if !boxes(cell, self.entry(i)).iter().any(hit) {
                out.insert(i);
            }
        }
        out
    }
    fn flip_lasso(&mut self, lasso: &Lasso, items: &BTreeSet<usize>) {
        for &i in items {
            let e = &self.list.rows[self.filtered[i]];
            if lasso.mode != Mode::Add || !lasso.base.contains(&e.path) {
                self.selection.toggle(e);
            }
        }
    }
    /// Ne modifie que les fichiers entrés dans le rectangle ou sortis de lui.
    fn apply_lasso(&mut self, lasso: &Lasso, area: &Ranges) {
        let old = match &lasso.applied {
            Some(old) => old.clone(),
            None => {
                self.selection = self.lasso_base(lasso);
                vec![]
            }
        };
        let mut selection = std::mem::take(&mut self.selection);
        for i in without(&old, area)
            .into_iter()
            .chain(without(area, &old))
            .flatten()
        {
            let e = &self.list.rows[self.filtered[i]];
            if lasso.mode != Mode::Add || !lasso.base.contains(&e.path) {
                selection.toggle(e);
            }
        }
        // Le point de départ sert d'ancre à un Maj + clic ultérieur.
        let near = if lasso.forward(lasso.sideways) {
            area.first().map(|r| r.start)
        } else {
            area.last().map(|r| r.end - 1)
        };
        selection.anchor = near;
        selection.cursor = near;
        self.selection = selection;
    }
    /// Sélection de départ, sans les fichiers disparus depuis.
    fn lasso_base(&self, lasso: &Lasso) -> Selection {
        let mut selection = Selection::default();
        if lasso.mode != Mode::Replace {
            for &i in &self.filtered {
                let e = &self.list.rows[i];
                if lasso.base.contains(&e.path) {
                    selection.add(e);
                }
            }
        }
        selection
    }
    /// Échap : revenir à la sélection d'avant le geste.
    pub fn cancel_lasso(&mut self) -> bool {
        let Some(lasso) = self.lasso.take() else {
            return false;
        };
        let mut selection = Selection::default();
        for (n, &i) in self.filtered.iter().enumerate() {
            let e = &self.list.rows[i];
            if lasso.base.contains(&e.path) {
                selection.add(e);
                selection.cursor.get_or_insert(n);
            }
        }
        selection.anchor = selection.cursor;
        self.selection = selection;
        true
    }
    pub fn refresh_lasso(&mut self) {
        if let Some(lasso) = &mut self.lasso {
            lasso.applied = None;
            lasso.missed.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    fn tab(count: usize) -> Tab {
        let mut tab = Tab::new("/essai".into());
        for i in 0..count {
            let mut e = Entry::read(format!("/essai/f{i:03}").into());
            e.bytes = 1;
            tab.list.rows.push(e);
        }
        tab.refilter();
        tab
    }
    fn names(tab: &Tab) -> Vec<String> {
        tab.selection.paths.iter().map(|p| name(p)).collect()
    }
    fn begin(tab: &mut Tab, x: f32, y: f32, mode: Mode) {
        tab.lasso = Some(Lasso::new(pos2(x, y), mode, tab, 0.));
    }
    /// Cases sans marge ; les en-têtes ont la hauteur d'une ligne.
    fn plan(tab: &Tab, w: f32, h: f32, across: usize) -> Plan {
        Plan::new(vec2(w, h), vec2(w, 400.), across, false, h, tab)
    }

    #[test]
    fn both_directions_shrink_and_offscreen_rows() {
        let mut t = tab(100);
        begin(&mut t, 250., 30., Mode::Replace);
        t.drag_lasso(pos2(200., 1990.), &plan(&t, 300., 20., 1), None);
        assert_eq!(t.selection.paths.len(), 99);
        assert_eq!(t.selection.bytes, 99);
        t.drag_lasso(pos2(200., 50.), &plan(&t, 300., 20., 1), None);
        assert_eq!(names(&t), ["f001", "f002"]);
        t.drag_lasso(pos2(200., -40.), &plan(&t, 300., 20., 1), None);
        assert_eq!(names(&t), ["f000", "f001"]);
        assert_eq!(t.selection.anchor, Some(1));
        t.drag_lasso(pos2(200., 9000.), &plan(&t, 300., 20., 1), None);
        assert_eq!(t.selection.paths.len(), 99);
    }

    #[test]
    fn modes_and_escape() {
        let mut t = tab(6);
        t.select(1, false, false);
        begin(&mut t, 10., 5., Mode::Invert);
        t.drag_lasso(pos2(20., 45.), &plan(&t, 300., 20., 1), None);
        assert_eq!(names(&t), ["f000", "f002"]);
        t.drag_lasso(pos2(20., 15.), &plan(&t, 300., 20., 1), None);
        assert_eq!(names(&t), ["f000", "f001"]);
        assert!(t.cancel_lasso());
        assert_eq!(names(&t), ["f001"]);
        assert!(!t.cancel_lasso());
        begin(&mut t, 10., 65., Mode::Add);
        t.drag_lasso(pos2(20., 70.), &plan(&t, 300., 20., 1), None);
        assert_eq!(names(&t), ["f001", "f003"]);
        t.lasso = None;
        begin(&mut t, 10., 200., Mode::Replace);
        t.drag_lasso(pos2(20., 300.), &plan(&t, 300., 20., 1), None);
        assert!(t.selection.paths.is_empty());
    }

    #[test]
    fn thumbnails_and_incomplete_last_row() {
        let mut t = tab(8);
        begin(&mut t, 110., 50., Mode::Replace);
        t.drag_lasso(pos2(115., 60.), &plan(&t, 100., 100., 3), None);
        assert_eq!(names(&t), ["f001"]);
        t.drag_lasso(pos2(150., 150.), &plan(&t, 100., 100., 3), None);
        assert_eq!(names(&t), ["f001", "f004"]);
        t.drag_lasso(pos2(900., 290.), &plan(&t, 100., 100., 3), None);
        assert_eq!(names(&t), ["f001", "f002", "f004", "f005", "f007"]);
    }

    #[test]
    fn empty_part_of_a_cell_selects_nothing() {
        // Icône de 40 points en haut, nom de 60 points en bas.
        let boxes = |cell: Rect, _: &Entry| {
            [
                Rect::from_min_size(cell.min + vec2(30., 10.), vec2(40., 40.)),
                Rect::from_min_size(cell.min + vec2(20., 75.), vec2(60., 20.)),
            ]
        };
        for mode in [Mode::Replace, Mode::Add, Mode::Invert] {
            let mut t = tab(9);
            t.select(4, false, false);
            begin(&mut t, 5., 5., mode);
            let mut seed = 3u32;
            for _ in 0..200 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let end = pos2((seed >> 8) as f32 % 320., (seed >> 16) as f32 % 320.);
                t.drag_lasso(end, &plan(&t, 100., 100., 3), Some(&boxes));
                let r = Rect::from_two_pos(pos2(5., 5.), end);
                let expected: BTreeSet<_> = (0..9)
                    .filter(|&i| {
                        let min = pos2((i % 3) as f32 * 100., (i / 3) as f32 * 100.);
                        let cell = Rect::from_min_size(min, vec2(100., 100.));
                        let hit = boxes(cell, t.entry(i)).iter().any(|b| {
                            r.right() > b.left()
                                && r.left() < b.right()
                                && r.bottom() > b.top()
                                && r.top() < b.bottom()
                        });
                        match mode {
                            Mode::Replace => hit,
                            Mode::Add => hit || i == 4,
                            Mode::Invert => hit != (i == 4),
                        }
                    })
                    .map(|i| t.entry(i).path.clone())
                    .collect();
                assert_eq!(t.selection.paths, expected, "{mode:?} {end:?}");
            }
        }
    }

    #[test]
    fn headers_folded_groups_and_navigation() {
        let mut t = tab(4);
        for (i, e) in t.list.rows.iter_mut().enumerate() {
            e.kind = if i < 2 { "A" } else { "B" }.into();
        }
        t.grouping = GroupBy::Kind;
        t.refilter();
        assert_eq!((t.headers[0].count, t.headers[1].count), (2, 2));
        begin(&mut t, 5., 1., Mode::Replace);
        t.drag_lasso(pos2(9., 85.), &plan(&t, 300., 20., 1), None);
        assert_eq!(names(&t), ["f000", "f001", "f002"]);
        t.folded.insert(t.headers[0].title.clone());
        t.refilter();
        t.drag_lasso(pos2(9., 45.), &plan(&t, 300., 20., 1), None);
        assert_eq!(names(&t), ["f002"]);
        t.path = "/ailleurs".into();
        t.drag_lasso(pos2(9., 65.), &plan(&t, 300., 20., 1), None);
        assert!(t.lasso.is_none());
        let mut empty = tab(0);
        begin(&mut empty, 5., 5., Mode::Replace);
        empty.drag_lasso(pos2(90., 90.), &plan(&empty, 300., 20., 1), None);
        assert!(empty.selection.paths.is_empty());
    }

    #[test]
    fn incremental_updates_match_a_full_pass() {
        for mode in [Mode::Replace, Mode::Add, Mode::Invert] {
            let mut t = tab(50);
            for i in [2, 9, 21, 22, 40] {
                t.select(i, true, false);
            }
            let base = t.selection.paths.clone();
            begin(&mut t, 210., 260., mode);
            let mut seed = 7u32;
            for _ in 0..200 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let end = pos2((seed >> 8) as f32 % 450., (seed >> 16) as f32 % 700.);
                t.drag_lasso(end, &plan(&t, 100., 50., 4), None);
                let r = t.lasso.as_ref().unwrap().rect();
                let expected: BTreeSet<_> = (0..50)
                    .filter(|&i| {
                        let min = pos2((i % 4) as f32 * 100., (i / 4) as f32 * 50.);
                        let cell = Rect::from_min_max(min, min + vec2(100., 50.));
                        let hit = r.right() > cell.left()
                            && r.left() < cell.right()
                            && r.bottom() > cell.top()
                            && r.top() < cell.bottom();
                        let was = base.contains(&t.entry(i).path);
                        match mode {
                            Mode::Replace => hit,
                            Mode::Add => hit || was,
                            Mode::Invert => hit != was,
                        }
                    })
                    .map(|i| t.entry(i).path.clone())
                    .collect();
                assert_eq!(t.selection.paths, expected, "{mode:?} {r:?}");
                assert_eq!(t.selection.bytes, expected.len() as u64);
            }
        }
    }

    #[test]
    fn edge_speed() {
        assert_eq!(Lasso::speed(200., 100., 400.), 0.);
        assert!(Lasso::speed(105., 100., 400.) < 0.);
        assert!(Lasso::speed(420., 100., 400.) > 0.);
    }
}
