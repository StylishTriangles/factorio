use super::{
    DIRECTIONS, EAST, EXPRESS_TUNNEL_SPAN, Kind, Layout, Part, Tile, WEST, accepts_feed,
    index_tracks,
};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Free,
    Blocked,
    PinnedInput,
    PinnedOutput,
}

impl Cell {
    fn can_belt(self) -> bool {
        self == Self::Free
    }

    fn can_input(self) -> bool {
        matches!(self, Self::Free | Self::PinnedInput)
    }

    fn can_output(self) -> bool {
        matches!(self, Self::Free | Self::PinnedOutput)
    }
}

/// Remove interior columns that only contain straight horizontal pass-through
/// belts and horizontal tunnel spans with spare length.
pub(super) fn compact_columns(layout: &mut Layout, columns: Range<i32>) {
    if columns.start >= columns.end {
        return;
    }
    loop {
        let mut blocked = vec![false; layout.width as usize];
        for x in 0..layout.width {
            if !columns.contains(&x) || x == 0 || x == layout.width - 1 {
                blocked[x as usize] = true;
            }
        }
        let mut occupied = HashMap::with_capacity(layout.parts.len());
        for &part in &layout.parts {
            let x = part.x as usize;
            occupied.insert((part.x, part.y), part);
            match part.kind {
                Kind::Belt if matches!(part.direction, EAST | WEST) => {
                    let tile = (part.x, part.y);
                    let straight_feed = layout
                        .feeds
                        .get(&tile)
                        .is_some_and(|feeds| feeds.as_slice() == [part.direction]);
                    if !straight_feed {
                        blocked[x] = true;
                    }
                }
                Kind::Splitter => {
                    blocked[x] = true;
                    if part.direction.is_multiple_of(2) {
                        occupied.insert((part.x + 1, part.y), part);
                        if x + 1 < blocked.len() {
                            blocked[x + 1] = true;
                        }
                    } else {
                        occupied.insert((part.x, part.y + 1), part);
                    }
                }
                _ => {
                    blocked[x] = true;
                }
            }
        }
        // Never collapse an empty tile that an adjacent outlet feeds into if the
        // part sliding into its place would accept that feed. Parts that block
        // the feed (e.g. a perpendicular splitter side or an underground exit hood)
        // safely keep the outlet closed.
        for (&(fx, fy), dirs) in &layout.feeds {
            if !(0..layout.width).contains(&fx) || occupied.contains_key(&(fx, fy)) {
                continue;
            }
            for &dir in dirs {
                let (dx, dy) = DIRECTIONS[dir as usize];
                let neighbor = (fx + dx, fy + dy);
                if dy != 0
                    || occupied
                        .get(&neighbor)
                        .is_some_and(|&dst| accepts_feed(dst, dir))
                {
                    blocked[fx as usize] = true;
                }
            }
        }
        for &(entry, exit) in &layout.tunnels {
            if entry.1 == exit.1 {
                let lo = entry.0.min(exit.0);
                let hi = entry.0.max(exit.0);
                if hi - lo <= 2 {
                    for x in lo..=hi {
                        if (0..layout.width).contains(&x) {
                            blocked[x as usize] = true;
                        }
                    }
                }
            }
        }
        let Some(remove_x) = (0..layout.width).find(|&x| !blocked[x as usize]) else {
            break;
        };
        layout.parts.retain(|part| part.x != remove_x);
        for part in &mut layout.parts {
            if part.x > remove_x {
                part.x -= 1;
            }
        }
        layout.width -= 1;
        index_tracks(layout);
        if layout.width <= 2 {
            break;
        }
    }
}

/// Globally optimize every straight corridor of belts and underground tunnels
/// using a 1D dynamic program that merges adjacent tunnels, extends tunnels
/// into neighboring straight runs, and packs remaining straight runs.
pub(super) fn optimize_tracks(layout: &mut Layout, columns: Range<i32>) {
    let cols = columns;
    let interior = |(x, _): Tile| cols.contains(&x) && x > 0 && x < layout.width - 1;

    let mut underground = HashSet::new();
    for &((x, y), (end_x, end_y)) in &layout.tunnels {
        let axis = u8::from(y == end_y);
        for tile_x in x.min(end_x)..=x.max(end_x) {
            for tile_y in y.min(end_y)..=y.max(end_y) {
                underground.insert((tile_x, tile_y, axis));
            }
        }
    }

    let mut straight: HashMap<Tile, (usize, u8)> = HashMap::new();
    let mut endpoints: HashMap<Tile, usize> = HashMap::new();
    for (index, part) in layout.parts.iter().enumerate() {
        let tile = (part.x, part.y);
        match part.kind {
            Kind::Input | Kind::Output => {
                endpoints.insert(tile, index);
            }
            Kind::Belt => {
                let straight_feed = match layout.feeds.get(&tile) {
                    Some(feeds) => feeds.as_slice() == [part.direction],
                    None => {
                        part.x == 0
                            && part.direction == EAST
                            && layout.input_rows.binary_search(&part.y).is_ok()
                    }
                };
                if cols.contains(&part.x)
                    && straight_feed
                    && !underground.contains(&(part.x, part.y, part.direction % 2))
                {
                    straight.insert(tile, (index, part.direction));
                }
            }
            Kind::Splitter => {}
        }
    }

    // Index tunnels by their entry tile and exit tile for corridor assembly.
    let mut tunnel_by_entry: HashMap<Tile, (Tile, u8)> = HashMap::new();
    let mut tunnel_by_exit: HashMap<Tile, (Tile, u8)> = HashMap::new();
    for &(entry, exit) in &layout.tunnels {
        let dir = layout.parts[endpoints[&entry]].direction;
        tunnel_by_entry.insert(entry, (exit, dir));
        tunnel_by_exit.insert(exit, (entry, dir));
    }

    let can_move_entry = |entry: Tile, dir: u8| {
        interior(entry)
            && layout
                .feeds
                .get(&entry)
                .is_some_and(|feeds| feeds.as_slice() == [dir])
    };
    let can_move_exit = |exit: Tile| interior(exit) && !layout.feeds.contains_key(&exit);

    // Collect all starting tiles of maximal corridors.
    let mut visited_belt: HashSet<Tile> = HashSet::new();
    let mut visited_tunnel: HashSet<Tile> = HashSet::new();
    let mut keep = vec![true; layout.parts.len()];
    let mut replacements: Vec<Part> = Vec::new();

    // Helper: step backwards from a tile along `dir` to find corridor start.
    let process_corridor = |start_tile: Tile,
                            dir: u8,
                            visited_belt: &mut HashSet<Tile>,
                            visited_tunnel: &mut HashSet<Tile>,
                            keep: &mut [bool],
                            replacements: &mut Vec<Part>| {
        let (dx, dy) = DIRECTIONS[dir as usize];
        let step = |t: Tile, n: i32| (t.0 + dx * n, t.1 + dy * n);

        // Walk backward to the start of this corridor.
        let mut head = start_tile;
        loop {
            if let Some(&(entry, tdir)) = tunnel_by_exit.get(&head)
                && tdir == dir
            {
                if can_move_entry(entry, dir) {
                    let prev = step(entry, -1);
                    if straight.get(&prev).is_some_and(|&(_, d)| d == dir)
                        || tunnel_by_exit
                            .get(&prev)
                            .is_some_and(|&(_, d)| d == dir && can_move_exit(prev))
                    {
                        head = prev;
                        continue;
                    }
                }
                head = entry;
                break;
            }
            if straight.get(&head).is_some_and(|&(_, d)| d == dir) {
                let prev = step(head, -1);
                if straight.get(&prev).is_some_and(|&(_, d)| d == dir) {
                    head = prev;
                    continue;
                }
                if let Some(&(_, tdir)) = tunnel_by_exit.get(&prev)
                    && tdir == dir
                    && can_move_exit(prev)
                {
                    head = prev;
                    continue;
                }
            }
            if let Some(&(_, tdir)) = tunnel_by_entry.get(&head)
                && tdir == dir
                && can_move_entry(head, dir)
            {
                let prev = step(head, -1);
                if straight.get(&prev).is_some_and(|&(_, d)| d == dir) {
                    head = prev;
                    continue;
                }
                if let Some(&(_, prev_dir)) = tunnel_by_exit.get(&prev)
                    && prev_dir == dir
                    && can_move_exit(prev)
                {
                    head = prev;
                    continue;
                }
            }
            break;
        }

        // Walk forward from `head` to collect all tiles and cells of the corridor.
        let mut tiles: Vec<Tile> = Vec::new();
        let mut cells: Vec<Cell> = Vec::new();
        let mut existing_endpoints: HashSet<usize> = HashSet::new();
        let mut owned_parts: Vec<usize> = Vec::new();
        let mut cur = head;

        loop {
            if let Some(&(idx, d)) = straight.get(&cur)
                && d == dir
            {
                if !visited_belt.insert(cur) {
                    return;
                }
                tiles.push(cur);
                cells.push(Cell::Free);
                owned_parts.push(idx);
                cur = step(cur, 1);
                continue;
            }
            if let Some(&(exit, tdir)) = tunnel_by_entry.get(&cur)
                && tdir == dir
            {
                // Can only enter this tunnel mid-corridor if its entry is movable.
                if !tiles.is_empty() && !can_move_entry(cur, dir) {
                    break;
                }
                if !visited_tunnel.insert(cur) {
                    return;
                }
                let entry_idx = endpoints[&cur];
                let exit_idx = endpoints[&exit];
                owned_parts.push(entry_idx);
                owned_parts.push(exit_idx);

                let span = (exit.0 - cur.0).abs() + (exit.1 - cur.1).abs();
                let entry_pos = tiles.len();
                let exit_pos = entry_pos + span as usize;
                existing_endpoints.insert(entry_pos);
                existing_endpoints.insert(exit_pos);

                tiles.push(cur);
                cells.push(if can_move_entry(cur, dir) {
                    Cell::Free
                } else {
                    Cell::PinnedInput
                });
                for k in 1..span {
                    tiles.push(step(cur, k));
                    cells.push(Cell::Blocked);
                }
                tiles.push(exit);
                let exit_movable = can_move_exit(exit);
                cells.push(if exit_movable {
                    Cell::Free
                } else {
                    Cell::PinnedOutput
                });

                if !exit_movable {
                    break;
                }
                cur = step(exit, 1);
                continue;
            }
            break;
        }

        let len = cells.len();
        if len < 3 {
            return;
        }

        // DP over `0..=len`: minimize (cost, moved_endpoints, part_count).
        // `moved_endpoints` prefers leaving existing tunnel mouths unmoved on ties.
        const INF: usize = usize::MAX / 4;
        let mut dp = vec![(INF, INF, INF); len + 1];
        let mut choice: Vec<(usize, bool)> = vec![(0, false); len + 1]; // (prev, is_tunnel)
        dp[0] = (0, 0, 0);

        for i in 0..len {
            let (base_cost, base_moved, base_parts) = dp[i];
            if base_cost == INF {
                continue;
            }
            if cells[i].can_belt() {
                let moved = usize::from(existing_endpoints.contains(&i));
                let cand = (
                    base_cost + Kind::Belt.cost(),
                    base_moved + moved,
                    base_parts + 1,
                );
                if cand < dp[i + 1] {
                    dp[i + 1] = cand;
                    choice[i + 1] = (i, false);
                }
            }
            if cells[i].can_input() {
                let max_j = (i + EXPRESS_TUNNEL_SPAN as usize).min(len - 1);
                let mut internal_moved = 0;
                for j in (i + 1)..=max_j {
                    if j > i + 1 {
                        // Tile j - 1 is strictly inside (i, j).
                        if matches!(cells[j - 1], Cell::PinnedInput | Cell::PinnedOutput) {
                            break;
                        }
                        if existing_endpoints.contains(&(j - 1)) {
                            internal_moved += 1;
                        }
                        if cells[j].can_output() {
                            let ep_moved = internal_moved
                                + usize::from(!existing_endpoints.contains(&i))
                                + usize::from(!existing_endpoints.contains(&j));
                            let cand = (
                                base_cost + Kind::Input.cost(),
                                base_moved + ep_moved,
                                base_parts + 2,
                            );
                            if cand < dp[j + 1] {
                                dp[j + 1] = cand;
                                choice[j + 1] = (i, true);
                            }
                        }
                    }
                }
            }
        }

        if dp[len].0 == INF {
            return;
        }

        // Reconstruct optimal corridor parts.
        for idx in owned_parts {
            keep[idx] = false;
        }
        let mut pos = len;
        let mut rebuilt = Vec::new();
        while pos > 0 {
            let (prev, is_tunnel) = choice[pos];
            if is_tunnel {
                let (ex, ey) = tiles[prev];
                let (ox, oy) = tiles[pos - 1];
                rebuilt.push(Part {
                    x: ex,
                    y: ey,
                    kind: Kind::Input,
                    direction: dir,
                });
                rebuilt.push(Part {
                    x: ox,
                    y: oy,
                    kind: Kind::Output,
                    direction: dir,
                });
            } else {
                let (bx, by) = tiles[prev];
                rebuilt.push(Part {
                    x: bx,
                    y: by,
                    kind: Kind::Belt,
                    direction: dir,
                });
            }
            pos = prev;
        }
        replacements.extend(rebuilt);
    };

    // Process every tunnel first (so tunnel corridors are guaranteed discovered),
    // then every remaining straight belt.
    let tunnel_entries: Vec<_> = tunnel_by_entry
        .iter()
        .map(|(&entry, &(_, dir))| (entry, dir))
        .collect();
    for (entry, dir) in tunnel_entries {
        if !visited_tunnel.contains(&entry) {
            process_corridor(
                entry,
                dir,
                &mut visited_belt,
                &mut visited_tunnel,
                &mut keep,
                &mut replacements,
            );
        }
    }
    let belt_tiles: Vec<_> = straight
        .iter()
        .map(|(&tile, &(_, dir))| (tile, dir))
        .collect();
    for (tile, dir) in belt_tiles {
        if !visited_belt.contains(&tile) {
            process_corridor(
                tile,
                dir,
                &mut visited_belt,
                &mut visited_tunnel,
                &mut keep,
                &mut replacements,
            );
        }
    }

    let mut keep = keep.into_iter();
    layout.parts.retain(|_| keep.next().unwrap());
    layout.parts.extend(replacements);
    index_tracks(layout);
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

    #[test]
    fn merges_nearby_tunnels_into_a_single_pair() {
        let mut layout = Layout {
            width: 12,
            height: 2,
            input_rows: vec![0],
            output_rows: vec![0],
            ..Layout::default()
        };
        east_belts(&mut layout.parts, 0, 2, 0);
        layout.parts.extend([
            Part {
                x: 2,
                y: 0,
                kind: Kind::Input,
                direction: EAST,
            },
            Part {
                x: 4,
                y: 0,
                kind: Kind::Output,
                direction: EAST,
            },
            Part {
                x: 5,
                y: 0,
                kind: Kind::Belt,
                direction: EAST,
            },
            Part {
                x: 6,
                y: 0,
                kind: Kind::Input,
                direction: EAST,
            },
            Part {
                x: 8,
                y: 0,
                kind: Kind::Output,
                direction: EAST,
            },
        ]);
        east_belts(&mut layout.parts, 9, 12, 0);
        index_tracks(&mut layout);
        tunnel_straight_runs(&mut layout, 1..11, true);
        // Both crossings fit under one express tunnel spanning 1..=10 (span 9).
        assert_eq!(layout.tunnels, vec![((1, 0), (10, 0))]);
        assert_eq!(layout.parts.len(), 4);
    }

    #[test]
    fn compact_columns_preserves_unused_splitter_outlet_clearance() {
        let mut layout = Layout {
            width: 5,
            height: 2,
            input_rows: vec![0, 1],
            output_rows: vec![0],
            ..Layout::default()
        };
        push_belt(&mut layout.parts, 0, 0, EAST);
        push_belt(&mut layout.parts, 0, 1, EAST);
        layout.parts.push(Part {
            x: 1,
            y: 0,
            kind: Kind::Splitter,
            direction: EAST,
        });
        // Column 2 keeps row 1 empty so the unused splitter pin stays open.
        push_belt(&mut layout.parts, 2, 0, EAST);
        push_belt(&mut layout.parts, 3, 0, EAST);
        push_belt(&mut layout.parts, 3, 1, NORTH);
        push_belt(&mut layout.parts, 4, 0, EAST);
        index_tracks(&mut layout);
        compact_columns(&mut layout, 1..4);
        assert_eq!(layout.width, 5);
    }

    #[test]
    fn compact_columns_allows_blocking_unused_splitter_outlet_with_hood_or_splitter_side() {
        let mut layout = Layout {
            width: 6,
            height: 2,
            input_rows: vec![0, 1],
            output_rows: vec![0, 1],
            ..Layout::default()
        };
        // Row 1 tunnels under the eastbound splitter and exits at x=4 (`o>`).
        // Column 3 only has a pass-through belt on row 0 and empty space on row 1,
        // so collapsing column 3 places `o>`'s rear hood directly against the
        // unused bottom pin of the splitter at x=2 — blocked in Factorio.
        push_belt(&mut layout.parts, 0, 0, EAST);
        push_belt(&mut layout.parts, 1, 0, EAST);
        layout.parts.push(Part {
            x: 2,
            y: 0,
            kind: Kind::Splitter,
            direction: EAST,
        });
        push_belt(&mut layout.parts, 3, 0, EAST);
        push_belt(&mut layout.parts, 4, 0, EAST);
        push_belt(&mut layout.parts, 5, 0, EAST);

        push_belt(&mut layout.parts, 0, 1, EAST);
        layout.parts.push(Part {
            x: 1,
            y: 1,
            kind: Kind::Input,
            direction: EAST,
        });
        layout.parts.push(Part {
            x: 4,
            y: 1,
            kind: Kind::Output,
            direction: EAST,
        });
        push_belt(&mut layout.parts, 5, 1, EAST);

        index_tracks(&mut layout);
        compact_columns(&mut layout, 1..5);
        assert_eq!(layout.width, 5);
        assert!(!layout.feeds.contains_key(&(3, 1)));
    }
}
