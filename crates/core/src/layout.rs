//! Placing the islands and making room for panels.

use crate::config::{Alignment, Bar, Island};
use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// A row of islands, centred as a whole.
pub fn row<K: Copy>(items: &[Item<K>], width: f32, gap: f32) -> Vec<Placed<K>> {
    let total = items.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let mut x = ((width - total) / 2.0).round();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(Placed { kind: i.kind, x, w: i.w });
        x += i.w + gap;
    }
    out
}

/// Place the measured islands without changing their saved order. A custom centre is a request:
/// the edges of the screen and the space needed by neighbours take precedence.
pub fn island_row(items: &mut [Item<Island>], bar: &Bar, width: f32, gap: f32, margin: f32) -> Vec<Placed<Island>> {
    let custom = bar.alignment == Alignment::Custom;
    if custom {
        items.sort_by_key(|i| bar.position(i.kind));
    }
    let mut placed = row(items, width, gap);
    if bar.alignment == Alignment::Bar || placed.is_empty() {
        return placed;
    }

    // Give the island closest to the middle first choice, preferring Apps in a tie.
    let target = |i| if custom { bar.position(i) } else { 50 };
    let anchor = items.iter().enumerate().min_by_key(|(_, i)| (target(i.kind).abs_diff(50), i.kind != Island::Apps)).unwrap().0;
    let first = placed[0].x;
    let end = placed.last().unwrap();
    let spare = width - 2.0 * margin - (end.x + end.w - first);
    if spare <= 0.0 {
        return placed;
    }
    // A packed row can slide by 'spare'. Its islands can move independently if the amount
    // of slide never decreases from one island to the next. Work outwards from the anchor.
    let offset = |p: &Placed<Island>| {
        let centre = width * target(p.kind) as f32 / 100.0;
        ((centre - p.w / 2.0).round() - (margin + p.x - first)).clamp(0.0, spare)
    };
    let shift = offset(&placed[anchor]);
    let mut left = shift;
    for p in placed[..anchor].iter_mut().rev() {
        if custom {
            left = left.min(offset(p));
        }
        p.x += margin - first + left;
    }
    let mut right = shift;
    for p in &mut placed[anchor..] {
        if custom {
            right = right.max(offset(p));
        }
        p.x += margin - first + right;
    }
    placed
}

/// One island of a row takes a different width and the others make room for it. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    // An opening panel keeps a packed row together, but must not pull distant islands towards it.
    let spaced = row.windows(2).any(|p| p[0].x + p[0].w + gap + 0.5 < p[1].x);
    let mut out = vec![new];
    let mut x = new.x;
    for p in row[..at].iter().rev() {
        x -= gap + p.w;
        if spaced {
            x = x.min(p.x);
        }
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for p in &row[at + 1..] {
        if spaced {
            x = x.max(p.x);
        }
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = row(&items, 1920.0, 8.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn centring_apps_balances_unequal_sides_without_changing_the_default() {
        use Island::*;
        let mut items = [Item { kind: Pill, w: 248.0 }, Item { kind: Apps, w: 494.0 }, Item { kind: Status, w: 416.0 }];
        let mut bar = Bar::default();
        let normal = row(&items, 2048.0, 8.0);
        assert_eq!(island_row(&mut items, &bar, 2048.0, 8.0, 8.0), normal);
        bar.alignment = Alignment::Apps;
        let p = island_row(&mut items, &bar, 2048.0, 8.0, 8.0);
        assert_eq!(p[1].x + p[1].w / 2.0, 1024.0);
        assert_eq!(p[0].x + p[0].w + 8.0, p[1].x);
        assert_eq!(p[1].x + p[1].w + 8.0, p[2].x);
        // Keep the entire row on a screen too narrow for equal amounts of room on both sides.
        let p = island_row(&mut items, &bar, 1220.0, 8.0, 8.0);
        assert!(p[0].x >= 8.0);
        assert_eq!(p[2].x + p[2].w, 1212.0);
    }

    #[test]
    fn custom_centres_scale_to_each_screen_and_cross_without_changing_the_saved_order() {
        use Island::*;
        let bar = Bar { order: vec![Pill, Apps, Status], alignment: Alignment::Custom, positions: [(Status, 0), (Pill, 100), (Apps, 35)].into(), ..Bar::default() };
        for width in [1280.0, 1536.0, 1920.0, 2560.0] {
            let mut items = [Item { kind: Pill, w: 160.0 }, Item { kind: Apps, w: 270.0 }, Item { kind: Status, w: 190.0 }];
            let p = island_row(&mut items, &bar, width, 8.0, 8.0);
            assert_eq!(p.iter().map(|p| p.kind).collect::<Vec<_>>(), [Status, Apps, Pill]);
            assert_eq!(p[0].x, 8.0);
            assert!((p[1].x + p[1].w / 2.0 - width * 0.35).abs() <= 0.5);
            assert_eq!(p[2].x + p[2].w, width - 8.0);
            let opened = grow(&p, Apps, 340.0, 0.5, width, 8.0, 8.0);
            assert_eq!((opened[0], opened[2]), (p[0], p[2]));
        }
        assert_eq!(bar.order, [Pill, Apps, Status]);
    }

    #[test]
    fn crowded_positions_keep_their_gaps_and_stable_ties() {
        use Island::*;
        let mut bar = Bar { alignment: Alignment::Custom, ..Bar::default() };
        for a in [0, 25, 50, 75, 100] {
            for b in [0, 25, 50, 75, 100] {
                for c in [0, 25, 50, 75, 100] {
                    bar.positions = [(Pill, a), (Apps, b), (Status, c)].into();
                    for width in [632.0, 672.5, 1920.0] {
                        let mut items = [Item { kind: Pill, w: 130.0 }, Item { kind: Apps, w: 250.0 }, Item { kind: Status, w: 220.0 }];
                        let p = island_row(&mut items, &bar, width, 8.0, 8.0);
                        assert!(p[0].x >= 8.0 && p[2].x + p[2].w <= width - 8.0, "{p:?}");
                        assert!(p.windows(2).all(|pair| pair[0].x + pair[0].w + 8.0 <= pair[1].x), "{p:?}");
                        if a == b && b == c {
                            assert_eq!((p[0].kind, p[1].kind, p[2].kind), (Pill, Apps, Status));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
