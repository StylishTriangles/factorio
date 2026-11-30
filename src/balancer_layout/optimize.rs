use super::{DIRECTIONS, EXPRESS_TUNNEL_SPAN, Kind, Layout, Tile};
use std::collections::HashMap;

// Cost of the ordinary straight-run packing pass that follows this search.
fn run_cost(length: usize) -> usize {
    let chunk = EXPRESS_TUNNEL_SPAN as usize + 1;
    let pair_cost = Kind::Input.cost();
    pair_cost * (length / chunk) + (Kind::Belt.cost() * (length % chunk)).min(pair_cost)
}

pub(super) fn extend_tunnels(
    layout: &mut Layout,
    straight: &mut HashMap<Tile, (usize, u8)>,
    keep: &mut [bool],
) {
    let endpoints: HashMap<_, _> = layout
        .parts
        .iter()
        .enumerate()
        .filter(|(_, part)| matches!(part.kind, Kind::Input | Kind::Output))
        .map(|(index, part)| ((part.x, part.y), index))
        .collect();
    for &(entry, exit) in &layout.tunnels {
        let span = entry.0.abs_diff(exit.0) + entry.1.abs_diff(exit.1);
        let spare = EXPRESS_TUNNEL_SPAN as usize - span as usize;
        if spare == 0 {
            continue;
        }
        let direction = layout.parts[endpoints[&entry]].direction;
        let (dx, dy) = DIRECTIONS[direction as usize];
        let offset = |(x, y): Tile, n: i32| (x + dx * n, y + dy * n);
        // Keep external ports fixed, including station-adapter endpoints.
        let interior = |(x, _): Tile| x > 0 && x < layout.width - 1;
        let available = |tile, step| {
            (1..)
                .map(|n| offset(tile, step * n))
                .take_while(|t| {
                    interior(*t) && straight.get(t).is_some_and(|&(_, d)| d == direction)
                })
                .count()
        };
        let before = if interior(entry)
            && layout
                .feeds
                .get(&entry)
                .is_some_and(|f| f.as_slice() == [direction])
        {
            available(entry, -1)
        } else {
            0
        };
        let after = if interior(exit) && !layout.feeds.contains_key(&exit) {
            available(exit, 1)
        } else {
            0
        };

        // Each candidate preserves the crossing and uses the same express pair.
        // On equal cost, prefer moving fewer tiles so adjacent pairs can use them.
        let mut best = (run_cost(before) + run_cost(after), 0, 0, 0);
        for left in 0..=before.min(spare) {
            for right in 0..=after.min(spare - left) {
                best = best.min((
                    run_cost(before - left) + run_cost(after - right),
                    left + right,
                    left,
                    right,
                ));
            }
        }
        let (_, _, left, right) = best;
        for (tile, step, count) in [(entry, -1, left), (exit, 1, right)] {
            if count == 0 {
                continue;
            }
            for n in 1..=count {
                let (index, _) = straight.remove(&offset(tile, step * n as i32)).unwrap();
                keep[index] = false;
            }
            let part = &mut layout.parts[endpoints[&tile]];
            (part.x, part.y) = offset(tile, step * count as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balancer_layout::{
        EAST, NORTH, Part, east_belts, index_tracks, push_belt, tunnel_straight_runs,
    };

    #[test]
    fn spend_spare_span_on_the_more_expensive_surface_run() {
        let mut layout = Layout {
            width: 20,
            height: 2,
            input_rows: vec![0],
            output_rows: vec![0],
            ..Layout::default()
        };
        east_belts(&mut layout.parts, 0, 11, 0);
        layout.parts.push(Part {
            x: 11,
            y: 0,
            kind: Kind::Input,
            direction: EAST,
        });
        layout.parts.push(Part {
            x: 15,
            y: 0,
            kind: Kind::Output,
            direction: EAST,
        });
        east_belts(&mut layout.parts, 16, 20, 0);
        index_tracks(&mut layout);
        tunnel_straight_runs(&mut layout, 1..19, true);
        // Ten belts to the left already pack into one pair. Spend reach on
        // the three belts to the right, and keep both outer port belts.
        assert_eq!(layout.parts.len(), 6);
        assert!(layout.tunnels.contains(&((11, 0), (18, 0))));
        assert!(layout.tunnels.contains(&((1, 0), (10, 0))));
    }

    #[test]
    fn keep_a_side_fed_entrance_in_place() {
        let mut layout = Layout {
            width: 10,
            height: 2,
            input_rows: vec![0],
            ..Layout::default()
        };
        east_belts(&mut layout.parts, 0, 4, 0);
        push_belt(&mut layout.parts, 4, 1, NORTH);
        layout.parts.push(Part {
            x: 4,
            y: 0,
            kind: Kind::Input,
            direction: EAST,
        });
        layout.parts.push(Part {
            x: 7,
            y: 0,
            kind: Kind::Output,
            direction: EAST,
        });
        east_belts(&mut layout.parts, 8, 10, 0);
        index_tracks(&mut layout);
        tunnel_straight_runs(&mut layout, 1..9, true);
        assert_eq!(layout.tunnels, vec![((4, 0), (8, 0))]);
        assert_eq!(layout.feeds[&(4, 0)].len(), 2);
    }
}
