// Assemble compact catalog cores into rectangular balancers.
use super::{
    EAST, Kind, Layout, NORTH, PATTERNS, Part, PortMode, compact_layout, dense::connect_row,
    east_belts, finish_tracks, push_belt, route_ports,
};

// Balance two banks independently, then merge each pair of corresponding
// outputs. Every bank can reach every external output, even on one input.
fn parallel(mut top: Layout, bottom: Layout) -> Option<Layout> {
    let n = top.output_rows.len();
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

    // Five columns per merge leave room for tunnel mouths on crossing rows.
    let width = 5 * n as i32 + 1;
    let mut blocked = vec![vec![false; width as usize]; top.height as usize];
    let mut bridge = Vec::new();
    for (i, (&upper, &lower)) in top.output_rows.iter().zip(&lower_rows).enumerate() {
        let x = 3 + 5 * i as i32;
        // Leave the splitters' second outputs empty. Horizontal crossings
        // pass underground there, so they cannot pick up a side feed.
        for col in x - 1..=x + 1 {
            blocked[(upper + 1) as usize][col as usize] = true;
        }
        blocked[upper as usize][x as usize] = true;
        bridge.push(Part {
            x,
            y: upper,
            kind: Kind::Splitter,
            direction: EAST,
        });
        for y in upper + 1..=lower {
            blocked[y as usize][(x - 1) as usize] = true;
            push_belt(
                &mut bridge,
                x - 1,
                y,
                if y == upper + 1 { EAST } else { NORTH },
            );
        }
    }
    for (i, (&upper, &lower)) in top.output_rows.iter().zip(&lower_rows).enumerate() {
        let x = 3 + 5 * i as i32;
        for (row, start, end) in [(upper, 0, x), (upper, x + 1, width), (lower, 0, x - 1)] {
            connect_row(&mut bridge, &blocked[row as usize], start, end, row)?;
        }
    }
    top.parts.extend(bridge.into_iter().map(|mut p| {
        p.x += core_width;
        p
    }));
    top.width = core_width + width;
    Some(top)
}

// A core with twice the requested outlets already distributes evenly over
// every outlet pair. Merge the two members of each pair into one belt.
fn pair_outputs(mut layout: Layout) -> Option<Layout> {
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

pub fn composed_layouts(
    inputs: usize,
    outputs: usize,
    input: PortMode,
    output: PortMode,
) -> Vec<Layout> {
    // Each bank must be able to carry every one of its input belts when the
    // other bank is idle. Cores in the catalog support up to eight ports.
    if outputs == 0
        || outputs > 8
        || inputs == 0
        || inputs > 2 * outputs
        || !input.valid_for(inputs)
        || !output.valid_for(outputs)
        || PATTERNS.contains_key(&format!("{inputs}x{outputs}"))
    {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    let mut add = |mut layout: Layout| {
        route_ports(&mut layout, input, output);
        finish_tracks(&mut layout, input, output, true);
        candidates.push(layout);
    };
    if let Some(core) = PATTERNS.get(&format!("{inputs}x{}", 2 * outputs))
        && let Some(layout) = pair_outputs(compact_layout(core))
    {
        add(layout);
    }
    for upper in inputs.saturating_sub(outputs).max(1)..=inputs / 2 {
        let (Some(a), Some(b)) = (
            PATTERNS.get(&format!("{upper}x{outputs}")),
            PATTERNS.get(&format!("{}x{outputs}", inputs - upper)),
        ) else {
            continue;
        };
        if let Some(layout) = parallel(compact_layout(a), compact_layout(b)) {
            add(layout);
        }
    }
    candidates
}
