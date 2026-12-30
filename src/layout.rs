//! 2D layouts (ported from lib/layout.ts) and 3D arrangements.

use std::collections::BTreeMap;

use glam::{Mat3, Quat, Vec2, Vec3, vec2, vec3};

use crate::media::{Item, natural_key, year_month};
use crate::similar::Sig;

pub const TILE_W: f32 = 240.0;
const GAP: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct R {
    pub min: Vec2,
    pub size: Vec2,
}

impl R {
    pub fn max(&self) -> Vec2 {
        self.min + self.size
    }
    pub fn center(&self) -> Vec2 {
        self.min + self.size * 0.5
    }
    pub fn union(self, o: R) -> R {
        let min = self.min.min(o.min);
        R { min, size: self.max().max(o.max()) - min }
    }
    pub fn overlaps(&self, o: &R) -> bool {
        self.min.cmple(o.max()).all() && o.min.cmple(self.max()).all()
    }
    pub fn contains(&self, p: Vec2) -> bool {
        self.min.cmple(p).all() && p.cmple(self.max()).all()
    }
}

pub struct Cluster {
    pub label: String,
    pub count: usize,
    pub rect: R,
}

#[derive(Default)]
pub struct Layout {
    /// one entry per item of the whole folder; None = not on this board
    pub pos: Vec<Option<R>>,
    pub clusters: Vec<Cluster>,
    /// what is on the board, in reading order
    pub order: Vec<usize>,
}

fn aspect(it: &Item) -> f32 {
    if it.w > 0 && it.h > 0 { it.h as f32 / it.w as f32 } else { 0.75 }
}

fn masonry(items: &[Item], list: &[usize], cols: usize) -> (Vec<R>, Vec2) {
    let mut col = vec![0.0f32; cols];
    let rects = list
        .iter()
        .map(|&i| {
            let c = (0..cols).fold(0, |b, c| if col[c] < col[b] { c } else { b });
            let h = (TILE_W * aspect(&items[i]).clamp(0.35, 2.4)).round();
            let r = R { min: vec2(c as f32 * (TILE_W + GAP), col[c]), size: vec2(TILE_W, h) };
            col[c] += h + GAP;
            r
        })
        .collect();
    let size = vec2(cols as f32 * (TILE_W + GAP) - GAP, col.iter().fold(0.0f32, |a, &b| a.max(b)) - GAP);
    (rects, size)
}

fn cols_for(n: usize, k: f32, max: usize) -> usize {
    (((n as f32).sqrt() * k).round() as usize).clamp(1, max)
}

/// One cluster per folder.
pub fn folders(items: &[Item]) -> Layout {
    let mut groups: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (i, it) in items.iter().enumerate() {
        groups.entry(natural_key(&it.folder)).or_default().push(i);
    }
    clusters(items, groups.into_values().map(|l| (items[l[0]].folder.clone(), l)).collect())
}

/// One cluster per month, newest first.
pub fn timeline(items: &[Item], list: Vec<usize>) -> Layout {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let mut groups: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for i in newest_first(items, list) {
        groups.entry(std::cmp::Reverse(year_month(items[i].when))).or_default().push(i);
    }
    clusters(items, groups.into_iter().map(|(k, l)| (format!("{} {}", MONTHS[k.0.1 as usize - 1], k.0.0), l)).collect())
}

/// Labelled groups, shelf-packed into a big rectangle.
pub fn clusters(items: &[Item], groups: Vec<(String, Vec<usize>)>) -> Layout {
    const HEAD: f32 = 100.0;
    const CG: f32 = 260.0;
    let boxes: Vec<_> = groups
        .into_iter()
        .map(|(label, list)| {
            let (rects, size) = masonry(items, &list, cols_for(list.len(), 1.2, 40));
            (list, rects, size, label)
        })
        .collect();
    let area: f32 = boxes.iter().map(|b| (b.2.x + CG) * (b.2.y + HEAD + CG)).sum();
    let row_w = boxes.iter().fold(area.sqrt() * 1.6, |m, b| m.max(b.2.x));

    let mut out = Layout { pos: vec![None; items.len()], ..Default::default() };
    let (mut at, mut row_h) = (Vec2::ZERO, 0.0f32);
    for (list, rects, size, label) in boxes {
        if at.x > 0.0 && at.x + size.x > row_w {
            at = vec2(0.0, at.y + row_h + CG);
            row_h = 0.0;
        }
        for (&i, r) in list.iter().zip(&rects) {
            out.pos[i] = Some(R { min: r.min + at + vec2(0.0, HEAD), size: r.size });
        }
        out.order.extend(&list);
        out.clusters.push(Cluster {
            label,
            count: list.len(),
            rect: R { min: at, size: size + vec2(0.0, HEAD) },
        });
        at.x += size.x + CG;
        row_h = row_h.max(size.y + HEAD);
    }
    out
}

/// Everything in one big masonry, newest first.
pub fn flow(items: &[Item]) -> Layout {
    wide(items, &newest_first(items, (0..items.len()).collect()))
}

fn newest_first(items: &[Item], mut list: Vec<usize>) -> Vec<usize> {
    list.sort_by_key(|&i| std::cmp::Reverse(items[i].when));
    list
}

/// Like flow, but running through the rainbow, with greys at the end.
pub fn colors(items: &[Item], mut list: Vec<usize>, sigs: &[Option<Sig>]) -> Layout {
    list.sort_by_key(|&i| sigs[i].as_ref().map_or((u32::MAX, 0), Sig::rainbow));
    wide(items, &list)
}

/// One big masonry in the given order.
pub fn wide(items: &[Item], list: &[usize]) -> Layout {
    place(items, list, cols_for(list.len(), 1.35, 400))
}

/// Tabs: fixed 6-column masonry in insertion order.
pub fn tab(items: &[Item], list: &[usize]) -> Layout {
    place(items, list, 6)
}

fn place(items: &[Item], list: &[usize], cols: usize) -> Layout {
    let mut out = Layout { pos: vec![None; items.len()], clusters: vec![], order: list.to_vec() };
    for (&i, r) in list.iter().zip(masonry(items, list, cols).0) {
        out.pos[i] = Some(r);
    }
    out
}

/* ------------------------------------------------------------------- 3D */

/// Where a tile is and how it is turned. x right, y down, z away from the viewer.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub pos: Vec3,
    pub rot: Quat,
    pub half: Vec2,
    pub alpha: f32,
}

impl Pose {
    /// Stands for a tile that has not been on the board yet.
    pub const GONE: Pose = Pose { pos: Vec3::ZERO, rot: Quat::IDENTITY, half: Vec2::ZERO, alpha: 0.0 };

    pub fn mix(&self, to: &Pose, t: f32) -> Pose {
        Pose {
            pos: self.pos.lerp(to.pos, t),
            rot: self.rot.slerp(to.rot, t),
            half: self.half.lerp(to.half, t),
            alpha: self.alpha + (to.alpha - self.alpha) * t,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    Sphere,
    Helix,
    Wall,
    Cloud,
}

pub const SHAPES: [Shape; 4] = [Shape::Sphere, Shape::Helix, Shape::Wall, Shape::Cloud];

pub struct Arrangement {
    pub poses: Vec<Pose>,
    /// where the camera starts, looking along +z
    pub eye: Vec3,
    /// distance at which tiles fade into the background
    pub fog: f32,
    /// overall size, which sets the flying speed
    pub scale: f32,
}

/// Rotation of a tile that is read by someone looking along `dir`.
fn facing(dir: Vec3) -> Quat {
    let right = Vec3::Y.cross(dir).normalize_or(Vec3::X);
    Quat::from_mat3(&Mat3::from_cols(right, dir.cross(right), dir))
}

/// Repeatable random number in 0..1 (splitmix64).
fn rand(i: usize) -> f32 {
    let mut z = (i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

pub fn arrange(shape: Shape, items: &[Item], list: &[usize]) -> Arrangement {
    use std::f32::consts::{PI, TAU};
    const CELL: f32 = TILE_W;
    let n = list.len().max(1);
    let nf = n as f32;
    let fit = |i: usize, cell: f32| {
        let r = aspect(&items[i]).clamp(0.5, 2.0);
        (if r >= 1.0 { vec2(cell / r, cell) } else { vec2(cell, cell * r) }) * 0.5
    };
    let pose = |pos, rot, half| Pose { pos, rot, half, alpha: 1.0 };
    let each = |f: &dyn Fn(usize, usize) -> Pose| list.iter().enumerate().map(|(k, &i)| f(k, i)).collect::<Vec<_>>();
    match shape {
        Shape::Sphere => {
            let r = (CELL * (nf * 1.45 / (4.0 * PI)).sqrt()).max(520.0);
            let poses = each(&|k, i| {
                let y = 1.0 - 2.0 * (k as f32 + 0.5) / nf;
                let (s, c) = (k as f32 * 2.399_963_2).sin_cos();
                let d = vec3(s * (1.0 - y * y).sqrt(), y, c * (1.0 - y * y).sqrt());
                pose(d * r, facing(d), fit(i, CELL))
            });
            Arrangement { poses, eye: vec3(0.0, 0.0, -r * 0.35), fog: r * 3.2, scale: r }
        }
        Shape::Helix => {
            let per = (nf.sqrt() * 1.5).round().max(16.0);
            let r = per * CELL * 1.1 / TAU;
            let row = CELL * 1.08;
            let poses = each(&|k, i| {
                let turn = k as f32 / per;
                let (s, c) = (turn * TAU).sin_cos();
                let d = vec3(s, 0.0, -c);
                pose(d * r + Vec3::Y * (turn - nf / per * 0.5) * row, facing(-d), fit(i, CELL))
            });
            Arrangement { poses, eye: vec3(0.0, 0.0, -r * 3.6), fog: r * 9.0, scale: r }
        }
        Shape::Wall => {
            let rows = (nf / 5.0).sqrt().round().max(1.0) as usize;
            let cols = n.div_ceil(rows);
            let r = (cols as f32 * CELL * 1.08 / TAU).max(420.0);
            let poses = each(&|k, i| {
                let (row, col) = (k / cols, k % cols);
                let (s, c) = ((col as f32 + (row % 2) as f32 * 0.5) / cols as f32 * TAU).sin_cos();
                let d = vec3(s, 0.0, c);
                pose(d * r + Vec3::Y * (row as f32 - (rows as f32 - 1.0) * 0.5) * CELL * 1.08, facing(d), fit(i, CELL))
            });
            Arrangement { poses, eye: Vec3::ZERO, fog: r * 3.0, scale: r }
        }
        Shape::Cloud => {
            let s = (nf / 180.0).cbrt().max(0.6);
            let poses = each(&|k, i| {
                let p = vec3(rand(k * 4) - 0.5, rand(k * 4 + 1) - 0.5, rand(k * 4 + 2)) * vec3(4200.0, 2600.0, 9000.0) * s;
                pose(p, Quat::IDENTITY, fit(i, CELL * (0.8 + rand(k * 4 + 3) * 0.8)))
            });
            Arrangement { poses, eye: vec3(0.0, 0.0, -900.0), fog: 7000.0 * s, scale: 1800.0 * s }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(n: usize) -> Vec<Item> {
        (0..n)
            .map(|i| Item {
                id: format!("f{}/{i}.jpg", i % 3),
                name: format!("{i}.jpg"),
                folder: format!("f{}", i % 3),
                path: Default::default(),
                video: false,
                secs: 0.0,
                when: i as u64 * 86_400_000 * 10,
                w: 400,
                h: 200 + (i as u32 * 37) % 500,
                mtime: i as u64,
                size: 1,
            })
            .collect()
    }

    fn no_overlap(l: &Layout) {
        let r: Vec<R> = l.pos.iter().flatten().copied().collect();
        for (i, a) in r.iter().enumerate() {
            assert!(r[i + 1..].iter().all(|b| !a.overlaps(b)));
        }
    }

    #[test]
    fn layouts_place_everything_without_overlap() {
        let it = items(200);
        for l in [folders(&it), flow(&it), timeline(&it, (0..200).collect()), colors(&it, (0..200).collect(), &vec![None; 200])] {
            assert_eq!(l.pos.iter().flatten().count(), 200);
            no_overlap(&l);
        }
        let f = folders(&it);
        assert_eq!(f.clusters.len(), 3);
        for (i, p) in f.pos.iter().enumerate() {
            let c = f.clusters.iter().find(|c| c.label == it[i].folder).unwrap();
            assert!(c.rect.contains(p.unwrap().center()));
        }
    }

    #[test]
    fn tab_holds_only_its_items() {
        let l = tab(&items(10), &[7, 2]);
        assert_eq!(l.pos.iter().flatten().count(), 2);
        assert_eq!(l.pos[7].unwrap().min, Vec2::ZERO);
    }

    #[test]
    fn cloud_fills_its_box() {
        let it = items(400);
        let poses = arrange(Shape::Cloud, &it, &(0..400).collect::<Vec<_>>()).poses;
        // one tile in each eighth of the box at the very least
        let mid = poses.iter().map(|p| p.pos).sum::<Vec3>() / 400.0;
        let corners: std::collections::HashSet<u32> = poses.iter().map(|p| p.pos.cmpgt(mid).bitmask()).collect();
        assert_eq!(corners.len(), 8);
    }

    #[test]
    fn tiles_face_the_viewer_unmirrored() {
        let it = items(300);
        let all: Vec<usize> = (0..300).collect();
        for s in SHAPES {
            for p in arrange(s, &it, &all).poses {
                let m = Mat3::from_quat(p.rot);
                assert!(m.x_axis.cross(m.y_axis).dot(m.z_axis) > 0.99, "{s:?} mirrored");
                assert!(m.y_axis.y > -1e-3, "{s:?} upside down");
                if matches!(s, Shape::Sphere | Shape::Wall) {
                    assert!(m.z_axis.dot(p.pos) > 0.0, "{s:?} turned away");
                }
            }
        }
    }
}
