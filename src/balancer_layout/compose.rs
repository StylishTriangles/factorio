// Assemble compact catalog and dense cores into rectangular balancers for arbitrary M×N.
use super::{
    DIRECTIONS, EAST, EXPRESS_TUNNEL_SPAN, Kind, Layout, NORTH, PATTERNS, Part, PortMode, SOUTH,
    WEST, accepts_feed, catalog_core, compact_layout,
    dense::{self, connect_row},
    east_belts, finish_tracks, index_tracks, push_belt,
    route::{route_permutation_inline, route_wires},
    route_ports,
};
use std::collections::{HashMap, HashSet};

/// Remove dead parts that cannot be reached downstream from `layout.input_rows`
/// (e.g. unused input stubs when feeding fewer inputs into a larger balanced core).
fn prune_unsupplied(layout: &mut Layout) {
    index_tracks(layout);
    let mut tiles = HashMap::with_capacity(layout.parts.len());
    for (id, part) in layout.parts.iter().enumerate() {
        tiles.insert((part.x, part.y), id);
        if part.kind == Kind::Splitter {
            let (dx, dy) = DIRECTIONS[part.direction as usize];
            tiles.insert((part.x + dy.abs(), part.y + dx.abs()), id);
        }
    }
    let tunnel_ends: HashMap<_, _> = layout.tunnels.iter().copied().collect();
    let mut downstream = vec![Vec::new(); layout.parts.len()];
    for (id, part) in layout.parts.iter().enumerate() {
        let (dx, dy) = DIRECTIONS[part.direction as usize];
        let mut connect = |tile: (i32, i32), check_feed: bool| {
            if let Some(&target) = tiles.get(&tile)
                && (!check_feed || accepts_feed(layout.parts[target], part.direction))
            {
                downstream[id].push(target);
            }
        };
        if part.kind == Kind::Input {
            if let Some(&end) = tunnel_ends.get(&(part.x, part.y)) {
                connect(end, false);
            }
        } else {
            connect((part.x + dx, part.y + dy), true);
            if part.kind == Kind::Splitter {
                connect((part.x + dx + dy.abs(), part.y + dy + dx.abs()), true);
            }
        }
    }
    let mut reached = HashSet::new();
    let mut stack: Vec<usize> = layout
        .input_rows
        .iter()
        .filter_map(|&y| tiles.get(&(0, y)).copied())
        .collect();
    while let Some(id) = stack.pop() {
        if reached.insert(id) {
            stack.extend(&downstream[id]);
        }
    }
    let mut idx = 0;
    layout.parts.retain(|_| {
        let keep = reached.contains(&idx);
        idx += 1;
        keep
    });
}

/// Normalize a core layout so column `0` only has `input_rows` and column
/// `width - 1` only has `output_rows` (adding a collar only if needed).
fn ensure_clean_edges(mut layout: Layout) -> Layout {
    layout.input_rows.sort_unstable();
    layout.output_rows.sort_unstable();
    let left_clean = layout.parts.iter().filter(|p| p.x == 0).all(|p| {
        p.direction == EAST
            && match p.kind {
                Kind::Belt => layout.input_rows.binary_search(&p.y).is_ok(),
                Kind::Splitter => {
                    layout.input_rows.binary_search(&p.y).is_ok()
                        || layout.input_rows.binary_search(&(p.y + 1)).is_ok()
                }
                _ => false,
            }
    });
    if !left_clean {
        for p in &mut layout.parts {
            p.x += 1;
        }
        for &y in &layout.input_rows {
            push_belt(&mut layout.parts, 0, y, EAST);
        }
        layout.width += 1;
    }
    let last_x = layout.width - 1;
    let right_clean = layout
        .parts
        .iter()
        .filter(|p| p.x == last_x && p.direction == EAST)
        .all(|p| match p.kind {
            Kind::Belt | Kind::Output => layout.output_rows.binary_search(&p.y).is_ok(),
            Kind::Splitter => {
                layout.output_rows.binary_search(&p.y).is_ok()
                    || layout.output_rows.binary_search(&(p.y + 1)).is_ok()
            }
            Kind::Input => false,
        });
    if !right_clean {
        for &y in &layout.output_rows {
            push_belt(&mut layout.parts, layout.width, y, EAST);
        }
        layout.width += 1;
    }
    layout
}

fn one_to_one() -> Layout {
    Layout {
        width: 1,
        height: 1,
        parts: vec![Part {
            x: 0,
            y: 0,
            kind: Kind::Belt,
            direction: EAST,
        }],
        input_rows: vec![0],
        output_rows: vec![0],
        ..Layout::default()
    }
}

/// Inline binary splitter tree merging `inputs >= 2` adjacent lanes into 1 belt.
fn merge_tree(inputs: usize) -> Layout {
    if let Some(pattern) = PATTERNS.get(&format!("{inputs}x1")) {
        return compact_layout(pattern);
    }
    let mut parts = Vec::new();
    let mut active: Vec<i32> = (0..inputs as i32).collect();
    let mut x = 0;
    // Start with an explicit input column so column 0 has all M input belts.
    for &y in &active {
        push_belt(&mut parts, 0, y, EAST);
    }
    x += 1;

    while active.len() > 1 {
        let mut next = Vec::with_capacity(active.len().div_ceil(2));
        let pairs = active.as_chunks::<2>().0;
        let needs_jog = pairs.iter().any(|&[top, bot]| bot > top + 1);
        let split_x = if needs_jog { x + 1 } else { x };
        for &[top, bot] in pairs {
            if needs_jog {
                push_belt(&mut parts, x, top, EAST);
                if bot == top + 1 {
                    push_belt(&mut parts, x, bot, EAST);
                } else {
                    emit_north_jog(&mut parts, x, bot, top + 1);
                }
            }
            parts.push(Part {
                x: split_x,
                y: top,
                kind: Kind::Splitter,
                direction: EAST,
            });
            next.push(top);
        }
        if active.len() % 2 == 1 {
            let last = *active.last().unwrap();
            east_belts(&mut parts, x, split_x + 1, last);
            next.push(last);
        }
        x = split_x + 1;
        active = next;
    }
    push_belt(&mut parts, x, active[0], EAST);
    x += 1;

    Layout {
        width: x,
        height: inputs as i32,
        parts,
        input_rows: (0..inputs as i32).collect(),
        output_rows: active,
        ..Layout::default()
    }
}

/// Bring a belt from `from` north to `to` (`from > to`) inside column `x`
/// without crossing any other active tracks, turning EAST at `to`.
fn emit_north_jog(parts: &mut Vec<Part>, x: i32, from: i32, to: i32) {
    push_belt(parts, x, from, NORTH);
    let mut cur = from - 1;
    let end = to + 1;
    while cur >= end {
        let rem = cur - end;
        if rem == 0 {
            push_belt(parts, x, cur, NORTH);
            break;
        }
        if rem == 1 {
            push_belt(parts, x, cur, NORTH);
            push_belt(parts, x, end, NORTH);
            break;
        }
        let span = rem.min(EXPRESS_TUNNEL_SPAN);
        parts.push(Part {
            x,
            y: cur,
            kind: Kind::Input,
            direction: NORTH,
        });
        parts.push(Part {
            x,
            y: cur - span,
            kind: Kind::Output,
            direction: NORTH,
        });
        cur -= span + 1;
    }
    push_belt(parts, x, to, EAST);
}

/// Inline 1→N splitter tree for `N >= 2` when `N` is smooth over `{2..=8}`.
fn split_tree(outputs: usize) -> Option<Layout> {
    if outputs == 1 {
        return Some(one_to_one());
    }
    if let Some(pattern) = PATTERNS.get(&format!("1x{outputs}")) {
        return Some(compact_layout(pattern));
    }
    // Factor `outputs = q * b` with `q in 2..=8` and recursively build `1 -> q`
    // feeding `q` stacked copies of `1 -> b` (all inline, height = outputs).
    for q in [8, 6, 4, 7, 5, 3, 2] {
        if outputs.is_multiple_of(q) && outputs / q >= 2 {
            let b = outputs / q;
            let first = compact_layout(PATTERNS.get(&format!("1x{q}"))?);
            let sub = split_tree(b)?;
            return stack_expand(first, sub, q);
        }
    }
    None
}

/// Feed the `q` outputs of `first` (which has `1` input and `q` outputs) into
/// `q` stacked copies of `sub` (which has `1` input and `b` outputs) inline.
fn stack_expand(first: Layout, sub: Layout, q: usize) -> Option<Layout> {
    let total_height = sub.height * q as i32;
    if first.height > total_height || first.output_rows.len() != q || sub.input_rows.len() != 1 {
        return None;
    }
    let first_y_offset = (total_height - first.height) / 2;
    let mut parts: Vec<Part> = first
        .parts
        .into_iter()
        .map(|mut p| {
            p.y += first_y_offset;
            p
        })
        .collect();
    let input_rows: Vec<i32> = first
        .input_rows
        .into_iter()
        .map(|y| y + first_y_offset)
        .collect();
    let wires: Vec<(i32, i32)> = (0..q)
        .map(|i| {
            (
                first.output_rows[i] + first_y_offset,
                sub.input_rows[0] + i as i32 * sub.height,
            )
        })
        .collect();
    let (shuf_w, shuf_parts, out_h) = route_wires(total_height, &wires)?;
    parts.extend(shuf_parts.into_iter().map(|mut p| {
        p.x += first.width;
        p
    }));
    let right_x = first.width + shuf_w;
    let mut output_rows = Vec::with_capacity(q * sub.output_rows.len());
    for i in 0..q {
        let y_off = i as i32 * sub.height;
        parts.extend(sub.parts.iter().map(|&p| Part {
            x: p.x + right_x,
            y: p.y + y_off,
            ..p
        }));
        output_rows.extend(sub.output_rows.iter().map(|&y| y + y_off));
    }
    Some(ensure_clean_edges(Layout {
        width: right_x + sub.width,
        height: out_h,
        parts,
        input_rows,
        output_rows,
        ..Layout::default()
    }))
}

/// Add `F = core.output_rows.len() - outputs` bottom-nested loopback belts to
/// a balanced core, exposing `inputs <= outputs` external inputs and `outputs`
/// external outputs. Zero crossings, zero partial-input bottlenecks.
fn add_loopbacks(mut core: Layout, inputs: usize, outputs: usize) -> Option<Layout> {
    core.input_rows.sort_unstable();
    core.output_rows.sort_unstable();
    let k_in = core.input_rows.len();
    let k_out = core.output_rows.len();
    if outputs == 0 || outputs >= k_out || inputs == 0 || inputs > outputs {
        return None;
    }
    let f = k_out - outputs;
    if inputs + f > k_in {
        return None;
    }
    let left_pad = f as i32 + 1;
    let right_pad = f as i32 + 1;
    let core_end = left_pad + core.width;

    for p in &mut core.parts {
        p.x += left_pad;
    }
    // External inputs at rows `core.input_rows[0..inputs]`.
    let ext_inputs: Vec<i32> = core.input_rows[..inputs].to_vec();
    for &y in &ext_inputs {
        east_belts(&mut core.parts, 0, left_pad, y);
    }
    // External outputs at rows `core.output_rows[0..outputs]`.
    let ext_outputs: Vec<i32> = core.output_rows[..outputs].to_vec();
    for &y in &ext_outputs {
        east_belts(&mut core.parts, core_end, core_end + right_pad, y);
    }

    // Nested feedback loops around the bottom: i=0 is outermost, i=f-1 is innermost.
    for i in 0..f {
        let src_y = core.output_rows[outputs + i];
        let dst_y = core.input_rows[k_in - f + i];
        let left_x = 1 + i as i32;
        let right_x = core_end + (f - 1 - i) as i32;
        let bottom_y = core.height + (f - 1 - i) as i32;

        east_belts(&mut core.parts, core_end, right_x, src_y);
        for y in src_y..bottom_y {
            push_belt(&mut core.parts, right_x, y, SOUTH);
        }
        for x in (left_x + 1..=right_x).rev() {
            push_belt(&mut core.parts, x, bottom_y, WEST);
        }
        for y in (dst_y + 1..=bottom_y).rev() {
            push_belt(&mut core.parts, left_x, y, NORTH);
        }
        east_belts(&mut core.parts, left_x, left_pad, dst_y);
    }

    core.width = core_end + right_pad;
    core.height += f as i32;
    core.input_rows = ext_inputs;
    core.output_rows = ext_outputs;
    prune_unsupplied(&mut core);
    Some(core)
}

/// Merge adjacent pairs of outlets from a `M -> 2*N` core into `N` outlets.
fn pair_outputs(mut layout: Layout) -> Option<Layout> {
    layout.output_rows.sort_unstable();
    let (pairs, rest) = layout.output_rows.as_chunks::<2>();
    if !rest.is_empty() || pairs.iter().any(|[a, b]| *b != a + 1) {
        return None;
    }
    for &[row, _] in pairs {
        layout.parts.push(Part {
            x: layout.width,
            y: row,
            kind: Kind::Splitter,
            direction: EAST,
        });
        push_belt(&mut layout.parts, layout.width + 1, row, EAST);
    }
    layout.output_rows = pairs.iter().map(|p| p[0]).collect();
    layout.width += 2;
    Some(layout)
}

/// Balance two banks independently, then merge each pair of corresponding
/// outputs using vertical underground shafts and staggered splitter columns.
fn parallel(mut top: Layout, mut bottom: Layout) -> Option<Layout> {
    top.output_rows.sort_unstable();
    bottom.output_rows.sort_unstable();
    let n = top.output_rows.len();
    if n == 0 || bottom.output_rows.len() != n {
        return None;
    }
    let core_width = top.width.max(bottom.width);
    let mut lower_rows = bottom.output_rows;
    for y in &mut lower_rows {
        *y += top.height;
    }
    for (width, rows) in [(top.width, &top.output_rows), (bottom.width, &lower_rows)] {
        for &y in rows {
            east_belts(&mut top.parts, width, core_width, y);
        }
    }
    top.input_rows
        .extend(bottom.input_rows.iter().map(|row| row + top.height));
    top.parts.extend(bottom.parts.into_iter().map(|mut p| {
        p.y += top.height;
        p
    }));
    top.height += bottom.height;

    // Try compact staggered 3-column pitch (where an eastbound underground exit
    // hood at `x + 1` blocks the unused splitter pin without needing an extra
    // gap column), falling back to 4- or 5-column pitch on tight crossings.
    let bridge = build_parallel_bridge(&top.output_rows, &lower_rows, top.height, 3)
        .or_else(|| build_parallel_bridge(&top.output_rows, &lower_rows, top.height, 4))
        .or_else(|| build_parallel_bridge(&top.output_rows, &lower_rows, top.height, 5))?;
    let (bridge_w, bridge_parts) = bridge;
    top.parts.extend(bridge_parts.into_iter().map(|mut p| {
        p.x += core_width;
        p
    }));
    top.width = core_width + bridge_w;
    Some(top)
}

fn build_parallel_bridge(
    upper_rows: &[i32],
    lower_rows: &[i32],
    height: i32,
    pitch: i32,
) -> Option<(i32, Vec<Part>)> {
    let n = upper_rows.len();
    let even_slots = n.div_ceil(2);
    let slot_x = |i: usize| {
        let slot = if pitch <= 4 {
            if i < even_slots {
                2 * i
            } else {
                2 * (i - even_slots) + 1
            }
        } else {
            i
        };
        3 + pitch * slot as i32
    };
    let width = pitch * n as i32 + if pitch == 3 { 3 } else { 2 };
    let mut blocked = vec![vec![false; width as usize]; height as usize];
    let mut bridge = Vec::new();
    for (i, (&upper, &lower)) in upper_rows.iter().zip(lower_rows).enumerate() {
        let x = slot_x(i);
        if upper + 1 >= height {
            return None;
        }
        // At pitch 3, only `(x - 1, upper + 1)` and `(x, upper + 1)` are blocked:
        // any horizontal track crossing `x` on `upper + 1` exits underground at
        // `x + 1` (or later), so its exit hood blocks the splitter's unused pin.
        let right_reserve = if pitch == 3 { x } else { x + 1 };
        for col in x - 1..=right_reserve {
            if blocked[(upper + 1) as usize][col as usize] {
                return None;
            }
            blocked[(upper + 1) as usize][col as usize] = true;
        }
        if blocked[upper as usize][x as usize] {
            return None;
        }
        blocked[upper as usize][x as usize] = true;
        bridge.push(Part {
            x,
            y: upper,
            kind: Kind::Splitter,
            direction: EAST,
        });
        // Route `lower` north to `upper + 1` at `x - 1` using underground shafts
        // so intermediate horizontal tracks cross cleanly without tunneling.
        let vx = x - 1;
        if lower == upper + 1 {
            push_belt(&mut bridge, vx, lower, EAST);
        } else {
            let before_len = bridge.len();
            emit_north_jog(&mut bridge, vx, lower, upper + 1);
            for part in &bridge[before_len..] {
                blocked[part.y as usize][part.x as usize] = true;
            }
        }
    }
    for (i, (&upper, &lower)) in upper_rows.iter().zip(lower_rows).enumerate() {
        let x = slot_x(i);
        for (row, start, end) in [(upper, 0, x), (upper, x + 1, width), (lower, 0, x - 1)] {
            connect_row(&mut bridge, &blocked[row as usize], start, end, row)?;
        }
    }
    Some((width, bridge))
}

/// Build a 2-stage Clos balancer `M -> N` with `N = q * b` (`q >= 2`, `b >= 1`):
/// `p` input banks (`m_i -> q`, with `m_i <= q`) -> `p×q` transpose -> `q` output banks (`p -> b`).
fn build_clos(
    input_banks: Vec<Layout>,
    output_bank: Layout,
    q: usize,
    prefer_inline: bool,
) -> Option<Layout> {
    let p = input_banks.len();
    if p < 2 || q < 2 || output_bank.input_rows.len() != p {
        return None;
    }
    if input_banks.iter().any(|b| b.output_rows.len() != q) {
        return None;
    }
    let left_w = input_banks.iter().map(|b| b.width).max()?;
    let left_h: i32 = input_banks.iter().map(|b| b.height).sum();
    let right_h = output_bank.height * q as i32;
    let total_h = left_h.max(right_h);

    let left_y0 = (total_h - left_h) / 2;
    let right_y0 = (total_h - right_h) / 2;

    let mut parts = Vec::new();
    let mut input_rows = Vec::new();
    let mut from_rows = Vec::with_capacity(p * q);
    let mut y_cur = left_y0;
    for mut bank in input_banks {
        bank.input_rows.sort_unstable();
        bank.output_rows.sort_unstable();
        for &y in &bank.output_rows {
            east_belts(&mut parts, bank.width, left_w, y + y_cur);
        }
        parts.extend(bank.parts.into_iter().map(|mut pt| {
            pt.y += y_cur;
            pt
        }));
        input_rows.extend(bank.input_rows.iter().map(|&y| y + y_cur));
        from_rows.extend(bank.output_rows.iter().map(|&y| y + y_cur));
        y_cur += bank.height;
    }

    let mut out_template = output_bank;
    out_template.input_rows.sort_unstable();
    out_template.output_rows.sort_unstable();
    let mut to_rows = vec![0; p * q];
    for j in 0..q {
        let base = right_y0 + j as i32 * out_template.height;
        for i in 0..p {
            to_rows[i * q + j] = out_template.input_rows[i] + base;
        }
    }

    let wires: Vec<(i32, i32)> = from_rows
        .iter()
        .copied()
        .zip(to_rows.iter().copied())
        .collect();
    let (shuf_w, shuf_parts, out_h) =
        if prefer_inline && total_h == (p * q) as i32 && from_rows.iter().copied().eq(0..total_h) {
            route_permutation_inline(total_h, &to_rows)
                .map(|(w, pts)| (w, pts, total_h))
                .or_else(|| route_wires(total_h, &wires))?
        } else {
            route_wires(total_h, &wires)?
        };

    parts.extend(shuf_parts.into_iter().map(|mut pt| {
        pt.x += left_w;
        pt
    }));
    let right_x = left_w + shuf_w;
    let mut output_rows = Vec::with_capacity(q * out_template.output_rows.len());
    for j in 0..q {
        let base = right_y0 + j as i32 * out_template.height;
        parts.extend(out_template.parts.iter().map(|&pt| Part {
            x: pt.x + right_x,
            y: pt.y + base,
            ..pt
        }));
        output_rows.extend(out_template.output_rows.iter().map(|&y| y + base));
    }

    Some(ensure_clean_edges(Layout {
        width: right_x + out_template.width,
        height: out_h,
        parts,
        input_rows,
        output_rows,
        ..Layout::default()
    }))
}

/// Dense inline (or near-inline) square core `k × k` for use as a building block.
fn dense_square_core(k: usize, inline_only: bool) -> Option<Layout> {
    if k == 1 {
        return Some(one_to_one());
    }
    if let Some((layout, _)) = catalog_core(k, k) {
        return Some(layout);
    }
    if k == 24 {
        return dense::generate(24, 24, 0, true).map(|(l, _)| l);
    }
    // Prefer narrower Clos squares (`p * q` from `{2, 4, 6, 7, 8}`) over
    // recursive `dense::square` when `inline_only` is false (e.g. for loopbacks,
    // where 1 extra row is negligible compared to cutting width in half).
    if !inline_only {
        const BASE: [usize; 5] = [8, 7, 6, 4, 2];
        for &p in &BASE {
            if k.is_multiple_of(p) {
                let q = k / p;
                if BASE.contains(&q) && p <= q {
                    let left = (0..p).map(|_| catalog_core(q, q).unwrap().0).collect();
                    let right = catalog_core(p, p).unwrap().0;
                    if let Some(layout) = build_clos(left, right, q, false) {
                        return Some(layout);
                    }
                }
            }
        }
    }
    if k.is_multiple_of(2)
        && let Some(sq) = dense::square(k)
    {
        return Some(sq);
    }
    // Inline Clos square `k = p * q` using inline base squares `{2, 4, 6, 7, 8}`.
    const BASE: [usize; 5] = [8, 7, 6, 4, 2];
    for &p in &BASE {
        if k.is_multiple_of(p) {
            let q = k / p;
            if BASE.contains(&q) && p <= q {
                let left = (0..p).map(|_| catalog_core(q, q).unwrap().0).collect();
                let right = catalog_core(p, p).unwrap().0;
                if let Some(layout) = build_clos(left, right, q, inline_only)
                    && (!inline_only || layout.height == k as i32)
                {
                    return Some(layout);
                }
            }
        }
    }
    None
}

/// All dense square sizes available for loopback reduction, sorted ascending.
const DENSE_SQUARES: &[usize] = &[
    2, 4, 6, 7, 8, 12, 14, 16, 24, 28, 32, 36, 42, 48, 49, 56, 64,
];

/// Fast, cached lookup of a compact core `m -> n` for building larger compositions.
struct CoreCache {
    cache: HashMap<(usize, usize), Option<Layout>>,
}

impl CoreCache {
    fn new() -> Self {
        Self {
            cache: HashMap::new(),
        }
    }

    fn get(&mut self, m: usize, n: usize) -> Option<Layout> {
        if let Some(cached) = self.cache.get(&(m, n)) {
            return cached.clone();
        }
        let built = self.build(m, n);
        self.cache.insert((m, n), built.clone());
        built
    }

    fn build(&mut self, m: usize, n: usize) -> Option<Layout> {
        if m == 0 || n == 0 {
            return None;
        }
        if m == 1 && n == 1 {
            return Some(one_to_one());
        }
        if let Some((layout, _)) = catalog_core(m, n) {
            return Some(layout);
        }
        if n == 1 {
            return Some(merge_tree(m));
        }
        if m == 1
            && let Some(tree) = split_tree(n)
        {
            return Some(tree);
        }
        if m == n
            && let Some(sq) = dense_square_core(m, false)
        {
            return Some(sq);
        }
        if matches!((m, n), (7, 24) | (16, 6 | 24) | (24, 16 | 24 | 32))
            && let Some((layout, _)) = dense::generate(m, n, 0, true)
        {
            return Some(layout);
        }
        // Pair outputs from a catalog core `m -> 2*n`.
        if 2 * n <= 8
            && let Some((core, _)) = catalog_core(m, 2 * n)
            && let Some(paired) = pair_outputs(core)
        {
            return Some(paired);
        }
        // Parallel merge of two catalog cores for small reductions (`n <= 8, m <= 2*n`).
        if n <= 8 && m > 1 && m <= 2 * n {
            let mut best: Option<Layout> = None;
            for upper in m.saturating_sub(n).max(1)..=m / 2 {
                if let (Some((a, _)), Some((b, _))) =
                    (catalog_core(upper, n), catalog_core(m - upper, n))
                    && let Some(cand) = parallel(a, b)
                    && best
                        .as_ref()
                        .is_none_or(|cur| cand.width * cand.height < cur.width * cur.height)
                {
                    best = Some(cand);
                }
            }
            if best.is_some() {
                return best;
            }
        }
        // Loopback from the smallest dense square `K > n` when `m <= n`.
        if m <= n {
            for &k in DENSE_SQUARES {
                if k > n
                    && let Some(sq) = dense_square_core(k, false)
                    && let Some(looped) = add_loopbacks(sq, m, n)
                {
                    return Some(looped);
                }
            }
        }
        None
    }
}

pub fn composed_layouts(
    inputs: usize,
    outputs: usize,
    input: PortMode,
    output: PortMode,
) -> Vec<Layout> {
    if inputs == 0
        || outputs == 0
        || (inputs == 1 && outputs == 1)
        || inputs > super::MAX_LANES
        || outputs > super::MAX_LANES
        || !input.valid_for(inputs)
        || !output.valid_for(outputs)
        || PATTERNS.contains_key(&format!("{inputs}x{outputs}"))
    {
        return Vec::new();
    }

    let mut candidates = Vec::new();
    let mut add = |mut layout: Layout| {
        layout.source = super::LayoutSource::AutoGenerated;
        route_ports(&mut layout, input, output);
        finish_tracks(&mut layout, input, output, true);
        candidates.push(layout);
    };
    let mut cache = CoreCache::new();

    // 1. Trivial 1→N and M→1 inline trees.
    if outputs == 1 && inputs >= 2 {
        add(merge_tree(inputs));
        return candidates;
    }
    if inputs == 1
        && outputs >= 2
        && let Some(tree) = split_tree(outputs)
    {
        add(tree);
    }

    // 2. Clos squares for composite `N = p * q` (both compact and inline versions).
    if inputs == outputs {
        const BASE: [usize; 5] = [8, 7, 6, 4, 2];
        for &p in &BASE {
            if inputs.is_multiple_of(p) {
                let q = inputs / p;
                if BASE.contains(&q) && p <= q {
                    let left: Vec<_> = (0..p).map(|_| catalog_core(q, q).unwrap().0).collect();
                    let right = catalog_core(p, p).unwrap().0;
                    if let Some(l) = build_clos(left.clone(), right.clone(), q, false) {
                        add(l);
                    }
                    if let Some(l) = build_clos(left, right, q, true) {
                        add(l);
                    }
                }
            }
        }
    }

    // 3. Pair outputs from a `M -> 2*N` core (catalog, dense square, compact, or Clos).
    if 2 * outputs <= super::MAX_LANES {
        if let Some((core, _)) = catalog_core(inputs, 2 * outputs)
            && let Some(layout) = pair_outputs(core)
        {
            add(layout);
        }
        if inputs == 2 * outputs
            && let Some(sq) = dense_square_core(inputs, true)
            && let Some(layout) = pair_outputs(sq)
        {
            add(layout);
        }
        if inputs < 2 * outputs
            && let Some(k) = DENSE_SQUARES.iter().copied().find(|&k| k == 2 * outputs)
            && let Some(sq) = dense_square_core(k, true)
        {
            // For `inputs < 2*outputs`, expose `inputs` inputs of the `2*outputs` square
            // and pair all `2*outputs` outputs (no bottleneck since `inputs <= 2*outputs`,
            // wait: if `inputs > outputs`, pairing outputs of a square is bottleneck-free!).
            let mut trimmed = sq;
            trimmed.input_rows.sort_unstable();
            trimmed.input_rows.truncate(inputs);
            let mut trimmed = ensure_clean_edges(trimmed);
            prune_unsupplied(&mut trimmed);
            if let Some(layout) = pair_outputs(trimmed) {
                add(layout);
            }
        }
    }

    // 4. Loopback from smallest dense squares `K > outputs` when `inputs <= outputs`.
    if inputs <= outputs {
        let mut tried = 0;
        for &k in DENSE_SQUARES {
            if k <= outputs {
                continue;
            }
            if let Some(sq) = dense_square_core(k, false)
                && let Some(looped) = add_loopbacks(sq, inputs, outputs)
            {
                add(looped);
                tried += 1;
                if tried >= 2 {
                    break;
                }
            }
        }
        // Also try loopback from a lighter `(inputs + f) -> K` Clos expansion for small `inputs`.
        if inputs <= 8 && outputs > 8 {
            for f in 1..=3 {
                let k = outputs + f;
                if k > super::MAX_LANES {
                    break;
                }
                if let Some(core) = build_best_clos(&mut cache, inputs + f, k)
                    && let Some(looped) = add_loopbacks(core, inputs, outputs)
                {
                    add(looped);
                    break;
                }
            }
        }
    }

    // 5. General 2-stage Clos `M -> N` (`N = q * b`, `p >= ceil(M / q)`).
    for cand in clos_candidates(&mut cache, inputs, outputs) {
        add(cand);
    }

    // 6. Parallel merge of two balanced banks (`inputs <= 2 * outputs`).
    if inputs >= 2 && inputs <= 2 * outputs {
        let lo = inputs.saturating_sub(outputs).max(1);
        let hi = inputs / 2;
        if outputs <= 8 {
            // Try all catalog pairs (preserves all original PR #3 candidates).
            for upper in lo..=hi {
                let (Some((a, _)), Some((b, _))) = (
                    catalog_core(upper, outputs),
                    catalog_core(inputs - upper, outputs),
                ) else {
                    continue;
                };
                if let Some(layout) = parallel(a, b) {
                    add(layout);
                }
            }
        }
        // Try the most balanced split using the general core cache (works for any `outputs`).
        let upper = hi.max(lo);
        let lower = inputs - upper;
        if let (Some(a), Some(b)) = (cache.get(upper, outputs), cache.get(lower, outputs))
            && let Some(layout) = parallel(a, b)
        {
            add(layout);
        }
    }

    candidates
}

fn build_best_clos(cache: &mut CoreCache, inputs: usize, outputs: usize) -> Option<Layout> {
    clos_candidates(cache, inputs, outputs)
        .into_iter()
        .min_by_key(|l| (l.width * l.height, l.parts.len()))
}

fn clos_candidates(cache: &mut CoreCache, inputs: usize, outputs: usize) -> Vec<Layout> {
    // Enumerate promising `(p, q, b)` factorizations with `outputs = q * b`, `q >= 2`, `b >= 1`,
    // `p >= ceil(inputs / q)` (so `max_bank_inputs <= q`, guaranteeing zero bottlenecks).
    let wire_limit = if inputs > outputs {
        96
    } else {
        super::MAX_LANES
    };
    let mut specs: Vec<(usize, usize, usize, usize)> = Vec::new(); // (score, p, q, b)
    for q in 2..=outputs {
        if !outputs.is_multiple_of(q) {
            continue;
        }
        let b = outputs / q;
        let min_p = inputs.div_ceil(q).max(2);
        let max_p = if b == 1 {
            inputs.min(32)
        } else {
            inputs.min(16)
        };
        for p in min_p..=max_p {
            let wires = p * q;
            if wires > wire_limit {
                continue;
            }
            let m_hi = inputs.div_ceil(p);
            let m_lo = inputs / p;
            if m_hi > q || m_lo == 0 {
                continue;
            }
            // Some catalog reduction cores merge subsets of inputs onto fewer
            // internal belts; they sustain full throughput when all `p` inputs
            // arrive saturated (`inputs == p * q`), so skip them when wires are
            // only partially loaded (`inputs < p * q`).
            let needs_full_wires = matches!(
                (p, b),
                (4, 2) | (5, 4) | (6, 2) | (6, 3) | (6, 4) | (8, 2) | (8, 3) | (8, 6) | (16, 6)
            );
            if needs_full_wires && inputs < p * q {
                continue;
            }
            // Prefer small wire counts and catalog/compact building blocks.
            let penalty = usize::from(q > 8 && !DENSE_SQUARES.contains(&q)) * 50
                + usize::from(p > 8 && b > 1) * 50
                + usize::from(b > 8) * 30;
            specs.push((wires + penalty, p, q, b));
        }
    }
    specs.sort_unstable();
    specs.dedup_by_key(|&mut (_, p, q, b)| (p, q, b));

    let mut built = Vec::new();
    let mut tried = 0;
    for (_, p, q, b) in specs {
        let m_hi = inputs.div_ceil(p);
        let m_lo = inputs / p;
        let big = inputs % p;
        let Some(out_bank) = cache.get(p, b) else {
            continue;
        };
        let Some(lo_bank) = cache.get(m_lo, q) else {
            continue;
        };
        let hi_bank = if big > 0 {
            let Some(hb) = cache.get(m_hi, q) else {
                continue;
            };
            Some(hb)
        } else {
            None
        };
        // Distribute the `big` heavier banks evenly across `0..p` (Bresenham)
        // so adjacent input pins of the output banks receive balanced load.
        let mut in_banks = Vec::with_capacity(p);
        for i in 0..p {
            let is_big = ((i + 1) * big) / p > (i * big) / p;
            if is_big {
                in_banks.push(hi_bank.as_ref().unwrap().clone());
            } else {
                in_banks.push(lo_bank.clone());
            }
        }
        let inline_h = inputs.max(outputs) as i32;
        if let Some(layout) = build_clos(in_banks.clone(), out_bank.clone(), q, false) {
            let want_inline = layout.height == inline_h + 1;
            built.push(layout);
            if want_inline
                && let Some(inline_layout) = build_clos(in_banks, out_bank, q, true)
                && inline_layout.height == inline_h
            {
                built.push(inline_layout);
            }
            tried += 1;
            if tried >= 4 {
                break;
            }
        }
    }
    built
}
