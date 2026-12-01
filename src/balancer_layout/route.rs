// Dense wire router for arbitrary row permutations and bijections.
use super::{EAST, EXPRESS_TUNNEL_SPAN, Kind, NORTH, Part, SOUTH, dense::connect_row, push_belt};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
struct Move {
    from: i32,
    to: i32,
    dep: Option<usize>,
}

/// Emit the vertical shaft for a move `(from -> to)` at column `x`, returning
/// the surface rows blocked on column `x`.
fn emit_vertical_move(parts: &mut Vec<Part>, x: i32, from: i32, to: i32) {
    let step = (to - from).signum();
    let heading = if step > 0 { SOUTH } else { NORTH };
    push_belt(parts, x, from, heading);
    let mut cur = from + step;
    let end = to - step;
    while (end - cur) * step >= 0 {
        let rem = (end - cur).abs();
        if rem == 0 {
            push_belt(parts, x, cur, heading);
            break;
        }
        if rem == 1 {
            push_belt(parts, x, cur, heading);
            push_belt(parts, x, end, heading);
            break;
        }
        let span = rem.min(EXPRESS_TUNNEL_SPAN);
        parts.push(Part {
            x,
            y: cur,
            kind: Kind::Input,
            direction: heading,
        });
        parts.push(Part {
            x,
            y: cur + step * span,
            kind: Kind::Output,
            direction: heading,
        });
        cur += step * (span + 1);
    }
    push_belt(parts, x, to, EAST);
}

fn vertical_surface_rows(from: i32, to: i32) -> Vec<i32> {
    let mut rows = vec![from];
    let step = (to - from).signum();
    let mut cur = from + step;
    let end = to - step;
    while (end - cur) * step >= 0 {
        let rem = (end - cur).abs();
        if rem == 0 {
            rows.push(cur);
            break;
        }
        if rem == 1 {
            rows.push(cur);
            rows.push(end);
            break;
        }
        let span = rem.min(EXPRESS_TUNNEL_SPAN);
        rows.push(cur);
        rows.push(cur + step * span);
        cur += step * (span + 1);
    }
    rows.push(to);
    rows
}

fn segment_connectable(blocked: &[bool], first: i32, last: i32) -> bool {
    if first >= last {
        return true;
    }
    let mut blocks = (first..last)
        .filter(|&x| (x as usize) < blocked.len() && blocked[x as usize])
        .peekable();
    let mut next = first;
    while let Some(block) = blocks.next() {
        let entry = block - 1;
        let mut exit = block + 1;
        while let Some(block) = blocks.next_if(|&block| block <= exit + 1) {
            exit = block + 1;
        }
        if entry < next || exit >= last || exit - entry > EXPRESS_TUNNEL_SPAN {
            return false;
        }
        next = exit + 1;
    }
    true
}

/// Fast local check: assuming `blocked` was already connectable on `[first, last)`
/// before setting `blocked[col] = true`, verify `[first, last)` remains connectable.
fn segment_connectable_at(blocked: &[bool], first: i32, last: i32, col: i32) -> bool {
    if first >= last {
        return true;
    }
    if col < first || col >= last {
        return true;
    }
    let is_blocked = |x: i32| (x as usize) < blocked.len() && blocked[x as usize];
    // Expand left and right from `col` across any cluster connected with gap <= 1.
    let mut lo = col;
    while lo > first {
        if is_blocked(lo - 1) {
            lo -= 1;
        } else if lo - 2 >= first && is_blocked(lo - 2) {
            lo -= 2;
        } else {
            break;
        }
    }
    let mut hi = col;
    while hi + 1 < last {
        if is_blocked(hi + 1) {
            hi += 1;
        } else if hi + 2 < last && is_blocked(hi + 2) {
            hi += 2;
        } else {
            break;
        }
    }
    let entry = lo - 1;
    let exit = hi + 1;
    entry >= first && exit < last && exit - entry <= EXPRESS_TUNNEL_SPAN
}

/// Route `wires` (`(from_y, to_y)` pairs with distinct `from_y` and distinct
/// `to_y` in `0..height`) from column `0` to column `width - 1`.
/// Returns `(width, parts, out_height)` where `out_height` is `height` when no
/// spare row is needed, or `height + 1` when one temporary row breaks cycles.
pub(super) fn route_wires(height: i32, wires: &[(i32, i32)]) -> Option<(i32, Vec<Part>, i32)> {
    if wires.is_empty() {
        return Some((1, Vec::new(), height));
    }

    let mut fixed = HashSet::new();
    let mut src_to_dst: HashMap<i32, i32> = HashMap::new();
    let mut dst_rows: HashSet<i32> = HashSet::new();
    let mut used_rows: HashSet<i32> = HashSet::new();
    for &(from, to) in wires {
        used_rows.insert(from);
        used_rows.insert(to);
        if from == to {
            fixed.insert(from);
        } else {
            src_to_dst.insert(from, to);
            dst_rows.insert(to);
        }
    }

    if src_to_dst.is_empty() {
        let mut parts = Vec::with_capacity(wires.len());
        for &(y, _) in wires {
            push_belt(&mut parts, 0, y, EAST);
        }
        return Some((1, parts, height));
    }

    let mut moves: Vec<Move> = Vec::new();
    let mut visited: HashSet<i32> = HashSet::new();

    // 1. Decompose chains (start at rows with in-degree 0).
    let mut starts: Vec<i32> = src_to_dst
        .keys()
        .copied()
        .filter(|r| !dst_rows.contains(r))
        .collect();
    starts.sort_unstable();
    for start in starts {
        let mut chain = Vec::new();
        let mut cur = start;
        while let Some(&next) = src_to_dst.get(&cur) {
            visited.insert(cur);
            chain.push((cur, next));
            cur = next;
        }
        let mut dep = None;
        for (from, to) in chain.into_iter().rev() {
            let idx = moves.len();
            moves.push(Move { from, to, dep });
            dep = Some(idx);
        }
    }

    // 2. Decompose cycles using a single temporary row (reusing a free row if available).
    let mut remaining: Vec<i32> = src_to_dst
        .keys()
        .copied()
        .filter(|r| !visited.contains(r))
        .collect();
    remaining.sort_unstable();

    let mut out_height = height;
    let tmp_row = if remaining.is_empty() {
        None
    } else if let Some(free) = (0..height).find(|r| !used_rows.contains(r)) {
        Some(free)
    } else {
        out_height = height + 1;
        Some(height)
    };

    let mut tmp_cycles: Vec<(usize, usize)> = Vec::new(); // (write_idx, read_idx)
    let mut last_tmp_read: Option<usize> = None;
    for start in remaining {
        if visited.contains(&start) {
            continue;
        }
        let mut cycle = Vec::new();
        let mut cur = start;
        while !visited.contains(&cur) {
            visited.insert(cur);
            let next = src_to_dst[&cur];
            cycle.push((cur, next));
            cur = next;
        }
        let tmp = tmp_row.unwrap();
        let last_edge = cycle.pop().unwrap();
        let write_idx = moves.len();
        moves.push(Move {
            from: last_edge.0,
            to: tmp,
            dep: last_tmp_read,
        });
        let mut dep = Some(write_idx);
        for (from, to) in cycle.into_iter().rev() {
            let idx = moves.len();
            moves.push(Move { from, to, dep });
            dep = Some(idx);
        }
        let read_idx = moves.len();
        moves.push(Move {
            from: tmp,
            to: last_edge.1,
            dep,
        });
        tmp_cycles.push((write_idx, read_idx));
        last_tmp_read = Some(read_idx);
    }

    // Precompute surface rows for each move.
    let surface: Vec<Vec<i32>> = moves
        .iter()
        .map(|m| vertical_surface_rows(m.from, m.to))
        .collect();

    // Track column assignments, per-column vertical intervals, and per-row blocked tiles.
    let mut cols: Vec<i32> = vec![0; moves.len()];
    let mut col_intervals: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut blocked: Vec<Vec<bool>> = vec![Vec::new(); out_height as usize];
    // For each row, track placed incoming/outgoing endpoints so we validate segments.
    let mut row_leave: Vec<Option<i32>> = vec![None; out_height as usize];
    let mut row_arrive: Vec<Option<i32>> = vec![None; out_height as usize];
    let mut placed_tmp: Vec<(i32, Option<i32>)> = Vec::new();

    let mut max_col: i32 = 0;

    for (idx, m) in moves.iter().enumerate() {
        let mut min_c = match m.dep {
            Some(d) => cols[d] + 1,
            None => 1,
        };
        // If another move already left `m.to` or arrived at `m.from`, respect order.
        if Some(m.to) != tmp_row
            && let Some(leave_c) = row_leave[m.to as usize]
        {
            min_c = min_c.max(leave_c + 1);
        }

        let span = (m.from.min(m.to), m.from.max(m.to));
        let mut c = min_c;
        let max_try = max_col + 64;
        loop {
            if c > max_try {
                return None;
            }
            let cu = c as usize;
            if col_intervals.len() <= cu {
                col_intervals.resize(cu + 1, Vec::new());
            }
            let vert_ok = col_intervals[cu]
                .iter()
                .all(|&(lo, hi)| span.1 < lo || span.0 > hi);
            if !vert_ok {
                c += 1;
                continue;
            }

            // Temporarily test blocking `surface[idx]` at column `c` and verify
            // every affected row remains `connect_row`-valid.
            let test_width = max_col.max(c) + 2;
            let mut ok = true;

            // Check `m.from` incoming segment (or tmp internal segment).
            if Some(m.from) == tmp_row {
                let (enter_c, _) = *placed_tmp.last().unwrap();
                if c <= enter_c {
                    ok = false;
                } else {
                    let row_b = &blocked[m.from as usize];
                    if !segment_connectable(row_b, enter_c + 1, c) {
                        ok = false;
                    }
                }
            } else {
                let row_b = &blocked[m.from as usize];
                if !segment_connectable(row_b, 0, c) {
                    ok = false;
                }
            }

            // Check `m.to` outgoing segment if non-tmp.
            if ok && Some(m.to) != tmp_row {
                let row_b = &blocked[m.to as usize];
                if !segment_connectable(row_b, c + 1, test_width) {
                    ok = false;
                }
            }

            // Check every row touched by `surface[idx]` (excluding `m.from` and `m.to` themselves
            // for their own start/end, checking existing segments on all touched rows).
            if ok {
                for &r in &surface[idx] {
                    let ru = r as usize;
                    let row_b = &mut blocked[ru];
                    if row_b.len() <= test_width as usize {
                        row_b.resize(test_width as usize + 1, false);
                    }
                    if row_b[cu] {
                        ok = false;
                        break;
                    }
                    row_b[cu] = true;

                    let mut row_ok = true;
                    if fixed.contains(&r) {
                        row_ok = segment_connectable_at(row_b, 0, test_width, c);
                    } else if Some(r) == tmp_row {
                        for &(ec, lc) in &placed_tmp {
                            if let Some(lc) = lc {
                                if !segment_connectable_at(row_b, ec + 1, lc, c) {
                                    row_ok = false;
                                    break;
                                }
                            } else if r != m.from
                                && Some(r) != Some(m.to)
                                && c > ec
                                && !segment_connectable_at(row_b, ec + 1, test_width, c)
                            {
                                row_ok = false;
                                break;
                            }
                        }
                    } else {
                        if let Some(lc) = row_leave[ru] {
                            if !segment_connectable_at(row_b, 0, lc, c) {
                                row_ok = false;
                            }
                        } else if r != m.from
                            && src_to_dst.contains_key(&r)
                            && !segment_connectable_at(row_b, 0, test_width, c)
                        {
                            row_ok = false;
                        }
                        if row_ok {
                            if let Some(ac) = row_arrive[ru] {
                                if !segment_connectable_at(row_b, ac + 1, test_width, c) {
                                    row_ok = false;
                                }
                            } else if r != m.to
                                && dst_rows.contains(&r)
                                && !segment_connectable_at(row_b, 0, test_width, c)
                            {
                                row_ok = false;
                            }
                        }
                    }
                    row_b[cu] = false;
                    if !row_ok {
                        ok = false;
                        break;
                    }
                }
            }

            if ok {
                break;
            }
            c += 1;
        }

        cols[idx] = c;
        max_col = max_col.max(c);
        col_intervals[c as usize].push(span);
        for &r in &surface[idx] {
            let row_b = &mut blocked[r as usize];
            if row_b.len() <= c as usize {
                row_b.resize(c as usize + 1, false);
            }
            row_b[c as usize] = true;
        }
        if Some(m.to) == tmp_row {
            placed_tmp.push((c, None));
        } else {
            row_arrive[m.to as usize] = Some(c);
        }
        if Some(m.from) == tmp_row {
            placed_tmp.last_mut().unwrap().1 = Some(c);
        } else {
            row_leave[m.from as usize] = Some(c);
        }
    }

    let width = max_col + 2;
    for row_b in &mut blocked {
        row_b.resize(width as usize, false);
    }

    let mut parts = Vec::new();
    for (idx, m) in moves.iter().enumerate() {
        emit_vertical_move(&mut parts, cols[idx], m.from, m.to);
    }
    for r in 0..out_height {
        let ru = r as usize;
        if fixed.contains(&r) {
            connect_row(&mut parts, &blocked[ru], 0, width, r)?;
        } else if Some(r) == tmp_row {
            for &(w_idx, r_idx) in &tmp_cycles {
                connect_row(&mut parts, &blocked[ru], cols[w_idx] + 1, cols[r_idx], r)?;
            }
        } else {
            if let Some(lc) = row_leave[ru] {
                connect_row(&mut parts, &blocked[ru], 0, lc, r)?;
            }
            if let Some(ac) = row_arrive[ru] {
                connect_row(&mut parts, &blocked[ru], ac + 1, width, r)?;
            }
        }
    }

    Some((width, parts, out_height))
}

/// Inline permutation router (`out_height == height`, zero extra rows) for
/// permutations where rows `0` and `height - 1` are fixed points (`0 -> 0` and
/// `height - 1 -> height - 1`). Uses underground tunnels on those two outer
/// rows as temporary surface lanes to execute 2-cycles (decomposing general
/// permutations into at most two involutions).
pub(super) fn route_permutation_inline(height: i32, perm: &[i32]) -> Option<(i32, Vec<Part>)> {
    if height < 4
        || perm.len() != height as usize
        || perm[0] != 0
        || perm[(height - 1) as usize] != height - 1
    {
        return None;
    }
    // Decompose `perm` into at most two involutions (lists of disjoint swaps).
    let mut visited = vec![false; height as usize];
    let mut inv1: Vec<(i32, i32)> = Vec::new();
    let mut inv2: Vec<(i32, i32)> = Vec::new();
    for start in 0..height as usize {
        if visited[start] {
            continue;
        }
        let mut cycle = Vec::new();
        let mut cur = start;
        while !visited[cur] {
            visited[cur] = true;
            cycle.push(cur as i32);
            cur = perm[cur] as usize;
        }
        let len = cycle.len();
        if len == 2 {
            inv1.push((cycle[0].min(cycle[1]), cycle[0].max(cycle[1])));
        } else if len > 2 {
            // Product of inv1 then inv2 equals the cycle (c[i] -> c[(i+1)%len]):
            // inv1: (c[0], c[len-1]), (c[1], c[len-2]), ...
            // inv2: (c[1], c[len-1]), (c[2], c[len-2]), ...
            let mut l = 0;
            let mut r = len - 1;
            while l < r {
                inv1.push((cycle[l].min(cycle[r]), cycle[l].max(cycle[r])));
                l += 1;
                r -= 1;
            }
            let mut l = 1;
            let mut r = len - 1;
            while l < r {
                inv2.push((cycle[l].min(cycle[r]), cycle[l].max(cycle[r])));
                l += 1;
                r -= 1;
            }
        }
    }

    let stages: Vec<&[(i32, i32)]> = [inv1.as_slice(), inv2.as_slice()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if stages.is_empty() {
        let parts = (0..height)
            .map(|y| Part {
                x: 0,
                y,
                kind: Kind::Belt,
                direction: EAST,
            })
            .collect();
        return Some((1, parts));
    }

    let mut total_width = 0;
    let mut all_parts = Vec::new();
    for (stage_idx, swaps) in stages.into_iter().enumerate() {
        let (w, stage_parts) = route_involution_inline(height, swaps)?;
        let offset = if stage_idx == 0 {
            0
        } else {
            // Share boundary column if possible? Keep clean offset = total_width.
            total_width
        };
        all_parts.extend(stage_parts.into_iter().map(|mut p| {
            p.x += offset;
            p
        }));
        total_width = offset + w;
    }
    Some((total_width, all_parts))
}

fn route_involution_inline(height: i32, swaps: &[(i32, i32)]) -> Option<(i32, Vec<Part>)> {
    // Alternate swaps between top fixed row `0` and bottom fixed row `height - 1`.
    // Each swap `(a, b)` on outer row `f` uses 7 columns `[x0 ..= x0 + 6]`:
    //   x0:     Input(EAST) on row `f`
    //   x0 + 1: vertical `a -> f` (ends Belt(EAST) at `(x0 + 1, f)`)
    //   x0 + 2: Belt(EAST) at `(x0 + 2, f)`
    //   x0 + 3: vertical `b -> a` (never touches row `f` since `0 < a < b < height - 1`)
    //   x0 + 4: Belt(EAST) at `(x0 + 4, f)`
    //   x0 + 5: vertical `f -> b` (starts Belt(SOUTH/NORTH) at `(x0 + 5, f)`)
    //   x0 + 6: Output(EAST) on row `f`
    let top = 0;
    let bot = height - 1;
    let mut sorted = swaps.to_vec();
    sorted.sort_unstable();

    let mut placed: Vec<(i32, i32, i32, i32)> = Vec::with_capacity(sorted.len()); // (a, b, f, x0)
    let mut col_intervals: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut blocked: Vec<Vec<bool>> = vec![Vec::new(); height as usize];
    let mut row_gap: Vec<Option<(i32, i32)>> = vec![None; height as usize]; // (leave_x, arrive_x)
    let mut outer_busy: [Vec<(i32, i32)>; 2] = [Vec::new(), Vec::new()];
    let mut max_col = 0;

    for (idx, &(a, b)) in sorted.iter().enumerate() {
        let f_slot = idx % 2;
        let f = if f_slot == 0 { top } else { bot };
        let s1 = vertical_surface_rows(a, f);
        let s2 = vertical_surface_rows(b, a);
        let s3 = vertical_surface_rows(f, b);
        let v1 = (a.min(f), a.max(f));
        let v2 = (a.min(b), a.max(b));
        let v3 = (f.min(b), f.max(b));

        let mut x0 = 1;
        let max_try = max_col + 64;
        loop {
            if x0 > max_try {
                return None;
            }
            let outer_ok = outer_busy[f_slot]
                .iter()
                .all(|&(lo, hi)| x0 + 6 < lo || x0 > hi);
            if !outer_ok {
                x0 += 1;
                continue;
            }
            let c1 = (x0 + 1) as usize;
            let c2 = (x0 + 3) as usize;
            let c3 = (x0 + 5) as usize;
            if col_intervals.len() <= c3 {
                col_intervals.resize(c3 + 1, Vec::new());
            }
            let vert_ok = col_intervals[c1]
                .iter()
                .all(|&(lo, hi)| v1.1 < lo || v1.0 > hi)
                && col_intervals[c2]
                    .iter()
                    .all(|&(lo, hi)| v2.1 < lo || v2.0 > hi)
                && col_intervals[c3]
                    .iter()
                    .all(|&(lo, hi)| v3.1 < lo || v3.0 > hi);
            if !vert_ok {
                x0 += 1;
                continue;
            }

            let test_width = max_col.max(x0 + 6) + 2;
            let mut added: Vec<(usize, usize)> = Vec::new();
            let mut ok = true;
            for (c, rows) in [(c1, &s1), (c2, &s2), (c3, &s3)] {
                for &r in rows {
                    if r == f {
                        continue;
                    }
                    let ru = r as usize;
                    if blocked[ru].len() <= test_width as usize {
                        blocked[ru].resize(test_width as usize + 1, false);
                    }
                    if blocked[ru][c] {
                        ok = false;
                        break;
                    }
                    blocked[ru][c] = true;
                    added.push((ru, c));
                }
                if !ok {
                    break;
                }
            }

            if ok {
                let mut touched: HashSet<i32> = HashSet::new();
                touched.insert(a);
                touched.insert(b);
                for rows in [&s1, &s2, &s3] {
                    for &r in rows {
                        if r != f {
                            touched.insert(r);
                        }
                    }
                }
                for r in touched {
                    let ru = r as usize;
                    if blocked[ru].len() <= test_width as usize {
                        blocked[ru].resize(test_width as usize + 1, false);
                    }
                    let (leave, arrive) = if r == a {
                        (Some(x0 + 1), Some(x0 + 3))
                    } else if r == b {
                        (Some(x0 + 3), Some(x0 + 5))
                    } else if let Some((l, ar)) = row_gap[ru] {
                        (Some(l), Some(ar))
                    } else {
                        (None, None)
                    };
                    let row_ok = match (leave, arrive) {
                        (Some(l), Some(ar)) => {
                            segment_connectable(&blocked[ru], 0, l)
                                && segment_connectable(&blocked[ru], ar + 1, test_width)
                        }
                        _ => segment_connectable(&blocked[ru], 0, test_width),
                    };
                    if !row_ok {
                        ok = false;
                        break;
                    }
                }
            }

            if ok {
                outer_busy[f_slot].push((x0, x0 + 6));
                col_intervals[c1].push(v1);
                col_intervals[c2].push(v2);
                col_intervals[c3].push(v3);
                row_gap[a as usize] = Some((x0 + 1, x0 + 3));
                row_gap[b as usize] = Some((x0 + 3, x0 + 5));
                placed.push((a, b, f, x0));
                max_col = max_col.max(x0 + 6);
                break;
            }
            for (ru, c) in added {
                blocked[ru][c] = false;
            }
            x0 += 1;
        }
    }

    let width = max_col + 2;
    for row_b in &mut blocked {
        row_b.resize(width as usize, false);
    }

    let mut parts = Vec::new();
    for &(a, b, f, x0) in &placed {
        parts.push(Part {
            x: x0,
            y: f,
            kind: Kind::Input,
            direction: EAST,
        });
        parts.push(Part {
            x: x0 + 6,
            y: f,
            kind: Kind::Output,
            direction: EAST,
        });
        emit_vertical_move(&mut parts, x0 + 1, a, f);
        push_belt(&mut parts, x0 + 2, f, EAST);
        push_belt(&mut parts, x0 + 3, f, EAST);
        push_belt(&mut parts, x0 + 4, f, EAST);
        emit_vertical_move(&mut parts, x0 + 3, b, a);
        emit_vertical_move(&mut parts, x0 + 5, f, b);
    }

    // Connect outer fixed rows `0` and `height - 1` around their tunnel intervals.
    for (f_slot, f) in [(0, top), (1, bot)] {
        let mut intervals = outer_busy[f_slot].clone();
        intervals.sort_unstable();
        let mut cur = 0;
        for (lo, hi) in intervals {
            for x in cur..lo {
                push_belt(&mut parts, x, f, EAST);
            }
            cur = hi + 1;
        }
        for x in cur..width {
            push_belt(&mut parts, x, f, EAST);
        }
    }

    // Connect interior rows `1..height - 1`.
    for r in 1..(height - 1) {
        let ru = r as usize;
        if let Some((leave, arrive)) = row_gap[ru] {
            connect_row(&mut parts, &blocked[ru], 0, leave, r)?;
            connect_row(&mut parts, &blocked[ru], arrive + 1, width, r)?;
        } else {
            connect_row(&mut parts, &blocked[ru], 0, width, r)?;
        }
    }

    Some((width, parts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::balancer_layout::{DIRECTIONS, Layout, index_tracks};
    use std::collections::HashMap;

    fn trace_routes(width: i32, height: i32, parts: Vec<Part>, expected: &[(i32, i32)]) {
        let mut layout = Layout {
            width,
            height,
            parts,
            ..Layout::default()
        };
        index_tracks(&mut layout);
        let tiles: HashMap<(i32, i32), usize> = layout
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| ((p.x, p.y), i))
            .collect();
        let tunnels: HashMap<(i32, i32), (i32, i32)> = layout.tunnels.iter().copied().collect();
        assert_eq!(tiles.len(), layout.parts.len(), "overlapping parts");
        for &(from, to) in expected {
            let mut pos = (0, from);
            for _ in 0..(width * height * 2) {
                let part = layout.parts[tiles[&pos]];
                if pos.0 == width - 1 && part.direction == EAST {
                    break;
                }
                pos = if part.kind == Kind::Input {
                    tunnels[&pos]
                } else {
                    let (dx, dy) = DIRECTIONS[part.direction as usize];
                    (pos.0 + dx, pos.1 + dy)
                };
            }
            assert_eq!(pos, (width - 1, to), "wire {from}->{to} ended at {pos:?}");
        }
    }

    #[test]
    fn route_wires_and_inline_perm_match_transpose_permutations() {
        // 4×4 transpose (involution) and 4×6 transpose (long cycles).
        for (p, q) in [(4, 4), (4, 6), (6, 6)] {
            let h = (p * q) as i32;
            let mut perm = vec![0; h as usize];
            let mut wires = Vec::with_capacity(h as usize);
            for i in 0..p {
                for j in 0..q {
                    let src = (i * q + j) as i32;
                    let dst = (j * p + i) as i32;
                    perm[src as usize] = dst;
                    wires.push((src, dst));
                }
            }
            let (w, parts, out_h) = route_wires(h, &wires).unwrap();
            trace_routes(w, out_h, parts, &wires);

            let (iw, iparts) = route_permutation_inline(h, &perm).unwrap();
            trace_routes(iw, h, iparts, &wires);
        }
    }
}
