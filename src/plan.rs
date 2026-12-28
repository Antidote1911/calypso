//! Place de chaque fichier et de chaque en-tête de groupe dans la liste, pour
//! toutes les vues. Les positions sont comptées dans le contenu, défilement compris.
use super::*;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use std::ops::Range;

/// Un groupe, ou toute la liste sans regroupement.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub header: Option<usize>,
    pub first: usize,
    pub count: usize,
    start: f32,
    len: f32,
}
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub cell: Vec2,
    /// Fichiers par ligne, ou par colonne dans la vue Liste.
    pub across: usize,
    /// La vue Liste se remplit de haut en bas et défile vers la droite.
    pub sideways: bool,
    head: f32,
    pub blocks: Vec<Block>,
    pub size: Vec2,
    /// Lignes visibles à la fois.
    page: usize,
}

impl Plan {
    pub fn new(
        cell: Vec2,
        room: Vec2,
        across: usize,
        sideways: bool,
        head: f32,
        tab: &Tab,
    ) -> Self {
        let grouped = !tab.headers.is_empty();
        let head = if grouped { head } else { 0. };
        let across = if sideways {
            // La barre de défilement passe sous la dernière ligne.
            ((room.y - head - 12.) / cell.y).floor().max(1.) as usize
        } else {
            across.max(1)
        };
        let depth = if sideways { cell.x } else { cell.y };
        let mut at = 0.;
        let mut first = 0;
        let mut block = |header: Option<usize>, count: usize| {
            let lines = count.div_ceil(across);
            let len = if sideways {
                lines.max(1) as f32 * depth
            } else {
                head + lines as f32 * depth
            };
            let out = Block {
                header,
                first,
                count,
                start: at,
                len,
            };
            at += len;
            first += count;
            out
        };
        let blocks: Vec<_> = if grouped {
            tab.headers
                .iter()
                .enumerate()
                .map(|(i, h)| block(Some(i), if h.folded { 0 } else { h.count }))
                .collect()
        } else {
            vec![block(None, tab.filtered.len())]
        };
        let size = if sideways {
            vec2(at, room.y)
        } else {
            vec2(cell.x * across as f32, at)
        };
        let page = ((if sideways { room.x } else { room.y }) / depth).floor() as usize;
        Self {
            cell,
            across,
            sideways,
            head,
            blocks,
            size,
            page: page.saturating_sub(1).max(1),
        }
    }
    fn block_of(&self, i: usize) -> Option<&Block> {
        let at = self.blocks.partition_point(|b| b.first + b.count <= i);
        self.blocks.get(at)
    }
    fn place(&self, b: &Block, i: usize) -> Pos2 {
        let k = i - b.first;
        let (line, rank) = ((k / self.across) as f32, (k % self.across) as f32);
        if self.sideways {
            pos2(b.start + line * self.cell.x, self.head + rank * self.cell.y)
        } else {
            pos2(rank * self.cell.x, b.start + self.head + line * self.cell.y)
        }
    }
    pub fn cell(&self, i: usize) -> Rect {
        let min = self.block_of(i).map_or(Pos2::ZERO, |b| self.place(b, i));
        Rect::from_min_size(min, self.cell)
    }
    pub fn header(&self, b: &Block) -> Rect {
        if self.sideways {
            Rect::from_min_size(pos2(b.start, 0.), vec2(b.len - 6., self.head))
        } else {
            Rect::from_min_size(pos2(0., b.start), vec2(self.size.x, self.head))
        }
    }
    /// Groupes touchés par une zone.
    pub fn shown(&self, r: Rect) -> &[Block] {
        let (from, to) = if self.sideways {
            (r.left(), r.right())
        } else {
            (r.top(), r.bottom())
        };
        let first = self.blocks.partition_point(|b| b.start + b.len <= from);
        let last = self.blocks.partition_point(|b| b.start < to);
        &self.blocks[first..last.max(first)]
    }
    /// Fichiers dont la case touche la zone, en suites croissantes.
    pub fn touched(&self, r: Rect) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = vec![];
        let span = |from: f32, to: f32, side: f32, count: usize| {
            let first = (from / side).floor().max(0.) as usize;
            let last = (to / side).ceil().max(0.) as usize;
            (first < last.min(count)).then(|| first..last.min(count))
        };
        for b in self.shown(r) {
            let lines = b.count.div_ceil(self.across);
            let (along, over) = if self.sideways {
                (
                    span(r.left() - b.start, r.right() - b.start, self.cell.x, lines),
                    span(
                        r.top() - self.head,
                        r.bottom() - self.head,
                        self.cell.y,
                        self.across,
                    ),
                )
            } else {
                let top = b.start + self.head;
                (
                    span(r.top() - top, r.bottom() - top, self.cell.y, lines),
                    span(r.left(), r.right(), self.cell.x, self.across),
                )
            };
            let (Some(along), Some(over)) = (along, over) else {
                continue;
            };
            let end = b.first + b.count;
            let mut push = |range: Range<usize>| {
                let range = range.start.min(end)..range.end.min(end);
                if range.is_empty() {
                    return;
                }
                match out.last_mut() {
                    Some(last) if last.end == range.start => last.end = range.end,
                    _ => out.push(range),
                }
            };
            if over.len() == self.across {
                push(b.first + along.start * self.across..b.first + along.end * self.across);
            } else {
                for line in along {
                    let start = b.first + line * self.across;
                    push(start + over.start..start + over.end);
                }
            }
        }
        out
    }
    /// Une ligne plus loin ou plus tôt, en gardant la même place dans la ligne.
    fn line(&self, i: usize, forward: bool) -> usize {
        let Some(at) = self.blocks.iter().position(|b| i < b.first + b.count) else {
            return i;
        };
        let b = &self.blocks[at];
        let (k, w) = (i - b.first, self.across);
        let rank = k % w;
        if forward {
            if k / w + 1 < b.count.div_ceil(w) {
                return b.first + (k + w).min(b.count - 1);
            }
            self.blocks[at + 1..]
                .iter()
                .find(|b| b.count > 0)
                .map_or(i, |b| b.first + rank.min(b.count - 1))
        } else {
            if k >= w {
                return i - w;
            }
            self.blocks[..at]
                .iter()
                .rev()
                .find(|b| b.count > 0)
                .map_or(i, |b| {
                    b.first + ((b.count - 1) / w * w + rank).min(b.count - 1)
                })
        }
    }
    /// Fichier atteint avec une flèche.
    pub fn arrow(&self, i: usize, key: Key, count: usize) -> usize {
        let forward = matches!(key, Key::ArrowDown | Key::ArrowRight);
        let along = matches!(key, Key::ArrowDown | Key::ArrowUp) != self.sideways;
        if along {
            self.line(i, forward)
        } else if forward {
            (i + 1).min(count.saturating_sub(1))
        } else {
            i.saturating_sub(1)
        }
    }
    pub fn leap(&self, mut i: usize, forward: bool) -> usize {
        for _ in 0..self.page.max(1) {
            i = self.line(i, forward);
        }
        i
    }
    /// Où poser des fichiers tirés : rang d'insertion et trait à dessiner.
    pub fn gap(&self, at: Pos2, count: usize) -> (usize, Rect) {
        if count == 0 {
            return (0, Rect::from_min_size(Pos2::ZERO, vec2(self.cell.x, 2.)));
        }
        let near = pos2(
            at.x.clamp(0., (self.size.x - 1.).max(0.)),
            at.y.clamp(0., (self.size.y - 1.).max(0.)),
        );
        let hit = self
            .touched(Rect::from_min_size(near, vec2(0.5, 0.5)))
            .first()
            .map(|r| r.start);
        let i = hit.unwrap_or(count - 1);
        let cell = self.cell(i);
        // Les cases se suivent de haut en bas en Détails et en Liste.
        let stacked = self.sideways || self.across == 1;
        let after = hit.is_none()
            || if stacked {
                at.y > cell.center().y
            } else {
                at.x > cell.center().x
            };
        let line = if stacked {
            let y = if after { cell.bottom() } else { cell.top() };
            Rect::from_min_size(pos2(cell.left(), y - 1.), vec2(cell.width(), 2.))
        } else {
            let x = if after { cell.right() } else { cell.left() };
            Rect::from_min_size(pos2(x - 1., cell.top()), vec2(2., cell.height()))
        };
        (i + usize::from(after), line)
    }
}

/// Éléments de `a` absents de `b`. Les deux listes sont croissantes.
pub fn without(a: &[Range<usize>], b: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut out = vec![];
    let mut from = 0;
    for r in a {
        let mut start = r.start;
        while from < b.len() && b[from].end <= start {
            from += 1;
        }
        let mut k = from;
        while k < b.len() && b[k].start < r.end {
            if b[k].start > start {
                out.push(start..b[k].start);
            }
            start = start.max(b[k].end);
            k += 1;
        }
        if start < r.end {
            out.push(start..r.end);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Groupes de 5, 0 (replié) et 4 fichiers.
    fn tab() -> Tab {
        let mut tab = Tab::new("/essai".into());
        for (i, kind) in "AAAAABBCCCC".chars().enumerate() {
            let mut e = Entry::read(format!("/essai/f{i:02}").into());
            e.kind = kind.into();
            tab.list.rows.push(e);
        }
        tab.grouping = GroupBy::Kind;
        tab.folded.insert("B".into());
        tab.refilter();
        tab
    }
    #[test]
    fn touched_cells_match_every_cell_checked_alone() {
        let tab = tab();
        for (across, sideways) in [(1, false), (3, false), (1, true)] {
            let plan = Plan::new(vec2(50., 20.), vec2(200., 86.), across, sideways, 24., &tab);
            let count = tab.filtered.len();
            assert_eq!(count, 9);
            let mut seed = 11u32;
            for _ in 0..500 {
                let mut next = || {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    (seed >> 16) as f32 % 330.
                };
                let r = Rect::from_two_pos(pos2(next(), next()), pos2(next(), next()));
                let expected: Vec<usize> = (0..count)
                    .filter(|&i| {
                        let c = plan.cell(i);
                        r.right() > c.left()
                            && r.left() < c.right()
                            && r.bottom() > c.top()
                            && r.top() < c.bottom()
                    })
                    .collect();
                let found: Vec<usize> = plan.touched(r).into_iter().flatten().collect();
                assert_eq!(found, expected, "{across} {sideways} {r:?}");
            }
            for b in &plan.blocks {
                let head = plan.header(b);
                assert!((0..count).all(|i| !plan.cell(i).shrink(0.1).intersects(head)));
            }
        }
    }
    #[test]
    fn arrows_cross_groups_and_skip_folded_ones() {
        let tab = tab();
        let plan = Plan::new(vec2(50., 20.), vec2(200., 90.), 3, false, 24., &tab);
        // Lignes : 0 1 2 / 3 4 / (replié) / 5 6 7 / 8.
        assert_eq!(plan.arrow(1, Key::ArrowDown, 9), 4);
        assert_eq!(plan.arrow(2, Key::ArrowDown, 9), 4);
        assert_eq!(plan.arrow(4, Key::ArrowDown, 9), 6);
        assert_eq!(plan.arrow(6, Key::ArrowUp, 9), 4);
        assert_eq!(plan.arrow(7, Key::ArrowUp, 9), 4);
        assert_eq!(plan.arrow(8, Key::ArrowDown, 9), 8);
        assert_eq!(plan.arrow(8, Key::ArrowRight, 9), 8);
        assert_eq!(plan.arrow(0, Key::ArrowUp, 9), 0);
        let list = Plan::new(vec2(50., 20.), vec2(200., 86.), 1, true, 24., &tab);
        // Deux fichiers par colonne : droite avance d'une colonne.
        assert_eq!(list.across, 2);
        assert_eq!(list.arrow(0, Key::ArrowRight, 9), 2);
        assert_eq!(list.arrow(0, Key::ArrowDown, 9), 1);
        assert_eq!(Plan::default().arrow(3, Key::ArrowDown, 9), 3);
    }
    #[test]
    fn insertion_points() {
        let mut tab = tab();
        tab.grouping = GroupBy::None;
        tab.refilter();
        let count = tab.filtered.len();
        let plan = Plan::new(vec2(100., 20.), vec2(100., 90.), 1, false, 24., &tab);
        assert_eq!(plan.gap(pos2(5., 3.), count).0, 0);
        assert_eq!(plan.gap(pos2(5., 17.), count).0, 1);
        assert_eq!(plan.gap(pos2(5., 900.), count).0, count);
        let grid = Plan::new(vec2(100., 20.), vec2(300., 90.), 3, false, 24., &tab);
        assert_eq!(grid.gap(pos2(120., 30.), count).0, 4);
        assert_eq!(grid.gap(pos2(190., 30.), count).0, 5);
    }
    #[test]
    fn range_differences() {
        let list = |v: &[(usize, usize)]| v.iter().map(|&(a, b)| a..b).collect::<Vec<_>>();
        let (a, b) = (list(&[(0, 4), (6, 10)]), list(&[(2, 3), (5, 7), (9, 12)]));
        assert_eq!(without(&a, &b), list(&[(0, 2), (3, 4), (7, 9)]));
        assert_eq!(without(&b, &a), list(&[(5, 6), (10, 12)]));
        assert_eq!(without(&a, &[]), a);
        assert!(without(&a, &a).is_empty());
    }
}
