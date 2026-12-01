use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

mod compose;
pub use compose::composed_layouts;
mod dense;
mod optimize;
mod route;
mod station;

pub const MAX_LANES: usize = 64;
pub const MAX_GAP: usize = 13;
pub const STATION_LANES: usize = 6;

const NORTH: u8 = 0;
const EAST: u8 = 1;
const SOUTH: u8 = 2;
const WEST: u8 = 3;
const DIRECTIONS: [Tile; 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const EXPRESS_TUNNEL_SPAN: i32 = 9;

type Tile = (i32, i32);

// Factorio-SAT books/blue_narrow.txt (blob bb6b24caf70662973450417a8796d036677e382d).
// https://github.com/R-O-C-K-E-T/Factorio-SAT/blob/main/books/blue_narrow.txt
// Compact layouts are GPL-3.0. See site/balancers/layouts.LICENSE.txt.
// The 5→3 and 8→4 catalog layouts are omitted because subsets of inputs bottleneck even with all outputs open.
static PATTERNS: LazyLock<HashMap<String, Vec<String>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/balancer_layouts.json"))
        .expect("embedded balancer patterns must be valid JSON")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Belt,
    Splitter,
    Input,
    Output,
}

impl Kind {
    pub fn cost(self) -> usize {
        match self {
            Self::Belt => 10,
            Self::Splitter => 30,
            Self::Input => 35, // Count the underground pair at its entrance.
            Self::Output => 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub x: i32,
    pub y: i32,
    pub kind: Kind,
    pub direction: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub from_sat_catalog: bool,
    pub parts: Vec<Part>,
    pub input_rows: Vec<i32>,
    pub output_rows: Vec<i32>,
    pub feeds: HashMap<Tile, Vec<u8>>,
    pub tunnels: Vec<(Tile, Tile)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortMode {
    Spacing(usize),
    Station,
}

impl PortMode {
    fn valid_for(self, lanes: usize) -> bool {
        match self {
            Self::Spacing(gap) => gap <= MAX_GAP,
            Self::Station => lanes.is_multiple_of(STATION_LANES),
        }
    }
}

pub fn get_layout(
    inputs: usize,
    outputs: usize,
    input_gap: usize,
    output_gap: usize,
) -> Option<Layout> {
    get_layout_with_ports(
        inputs,
        outputs,
        PortMode::Spacing(input_gap),
        PortMode::Spacing(output_gap),
        false,
    )
}

fn catalog_core(inputs: usize, outputs: usize) -> Option<(Layout, bool)> {
    if inputs == 4 && outputs == 4 {
        return Some((dense::core_4_to_4(), false));
    }
    PATTERNS
        .get(&format!("{inputs}x{outputs}"))
        .map(|pattern| (compact_layout(pattern), true))
}

pub fn get_layout_with_ports(
    inputs: usize,
    outputs: usize,
    input_mode: PortMode,
    output_mode: PortMode,
    use_compact: bool,
) -> Option<Layout> {
    if !(1..=MAX_LANES).contains(&inputs)
        || !(1..=MAX_LANES).contains(&outputs)
        || !input_mode.valid_for(inputs)
        || !output_mode.valid_for(outputs)
    {
        return None;
    }

    let with_ports = |mut layout: Layout| {
        route_ports(&mut layout, input_mode, output_mode);
        layout
    };
    let (mut layout, procedural) =
        if let Some((mut layout, from_sat)) = catalog_core(inputs, outputs) {
            layout.from_sat_catalog = from_sat;
            (with_ports(layout), false)
        } else {
            let standard = with_ports(generate_layout(inputs, outputs));
            let score = |layout: &Layout| (layout.width * layout.height, layout.parts.len());
            let output_gap = match output_mode {
                PortMode::Spacing(gap) => gap,
                PortMode::Station => 0,
            };
            dense::generate(inputs, outputs, output_gap, use_compact)
                .map(|(layout, procedural)| (with_ports(layout), procedural))
                .filter(|(candidate, _)| score(candidate) < score(&standard))
                .unwrap_or((standard, true))
        };
    finish_tracks(&mut layout, input_mode, output_mode, procedural);
    Some(layout)
}

pub fn get_alternate_two_three(input_mode: PortMode, output_mode: PortMode) -> Option<Layout> {
    if !input_mode.valid_for(2) || !output_mode.valid_for(3) {
        return None;
    }
    // Rotate the five-column feedback design to face east. One of four
    // branches loops back through the south-facing splitter to both final splitters.
    let mut layout = compact_layout(&[
        ". .  v  <  <",
        ". Sv s  .  ^",
        ". iv >  S> ^",
        "> >  S> s  >",
        "> >  s  S> >",
        ". ov >  s  >",
        ". >  ^  .  .",
    ]);
    route_ports(&mut layout, input_mode, output_mode);
    finish_tracks(&mut layout, input_mode, output_mode, false);
    Some(layout)
}

fn finish_tracks(
    layout: &mut Layout,
    input_mode: PortMode,
    output_mode: PortMode,
    procedural: bool,
) {
    index_tracks(layout);
    let first_column = i32::from(input_mode != PortMode::Station);
    let last_column = layout.width - i32::from(output_mode != PortMode::Station);
    if procedural {
        optimize::compact_columns(layout, first_column..last_column);
    }
    let last_column = layout.width - i32::from(output_mode != PortMode::Station);
    tunnel_straight_runs(layout, first_column..last_column, procedural);
}

fn compact_layout(pattern: &[impl AsRef<str>]) -> Layout {
    let width = pattern[0].as_ref().split_ascii_whitespace().count() as i32;
    let mut layout = Layout {
        width,
        height: pattern.len() as i32,
        ..Layout::default()
    };

    for (y, row) in pattern.iter().enumerate() {
        let y = y as i32;
        for (x, tile) in row.as_ref().split_ascii_whitespace().enumerate() {
            if matches!(tile, "." | "s") {
                continue;
            }
            let x = x as i32;
            let kind = match tile.as_bytes()[0] {
                b'S' => Kind::Splitter,
                b'i' => Kind::Input,
                b'o' => Kind::Output,
                _ => Kind::Belt,
            };
            let direction = match tile.as_bytes().last() {
                Some(b'^') => NORTH,
                Some(b'>') => EAST,
                Some(b'v') => SOUTH,
                Some(b'<') => WEST,
                _ => unreachable!("embedded pattern has invalid direction"),
            };
            layout.parts.push(Part {
                x,
                y,
                kind,
                direction,
            });
            let port_rows = y..(y + 1 + i32::from(kind == Kind::Splitter && direction == EAST));
            if x == 0 {
                layout.input_rows.extend(port_rows.clone());
            }
            if x == width - 1 && direction == EAST && kind != Kind::Input {
                layout.output_rows.extend(port_rows);
            }
        }
    }
    layout
}

fn push_belt(parts: &mut Vec<Part>, x: i32, y: i32, direction: u8) {
    parts.push(Part {
        x,
        y,
        direction,
        kind: Kind::Belt,
    });
}

fn east_belts(parts: &mut Vec<Part>, from: i32, to: i32, y: i32) {
    for x in from..to {
        push_belt(parts, x, y, EAST);
    }
}

fn lane_row(lane: usize, bank: usize) -> i32 {
    (4 * lane + 2 * bank) as i32
}

fn lane_for(index: usize, bit: usize) -> usize {
    let low_bits = (1 << bit) - 1;
    (index & !(low_bits * 2 + 1)) | ((index & low_bits) << 1) | ((index >> bit) & 1)
}

fn splitter_column(
    parts: &mut Vec<Part>,
    x: i32,
    bank: usize,
    capacity: usize,
    input_open: impl Fn(usize) -> bool,
    output_open: impl Fn(usize) -> bool,
) -> i32 {
    for lane in (0..capacity).step_by(2) {
        let upper_input = input_open(lane);
        let lower_input = input_open(lane + 1);
        let upper_output = output_open(lane);
        let lower_output = output_open(lane + 1);
        if !(upper_input || lower_input || upper_output || lower_output) {
            continue;
        }
        let upper = lane_row(lane, bank);
        let lower = lane_row(lane + 1, bank);
        parts.push(Part {
            x: x + 1,
            y: upper,
            kind: Kind::Splitter,
            direction: EAST,
        });
        if upper_input {
            push_belt(parts, x, upper, EAST);
        }
        if lower_input {
            for y in (upper + 2..=lower).rev() {
                push_belt(parts, x, y, NORTH);
            }
            push_belt(parts, x, upper + 1, EAST);
        }
        if upper_output {
            push_belt(parts, x + 2, upper, EAST);
        }
        if lower_output {
            for y in upper + 1..lower {
                push_belt(parts, x + 2, y, SOUTH);
            }
            push_belt(parts, x + 2, lower, EAST);
        }
    }
    x + 3
}

fn connect_columns(parts: &mut Vec<Part>, x: i32, tracks: impl Iterator<Item = (i32, i32)>) -> i32 {
    // Interleaved row banks leave space to tunnel under horizontal belts.
    let mut wires: Vec<_> = tracks.map(|(from, to)| (from, to, 0)).collect();
    wires.sort_unstable_by_key(|(from, to, _)| (*from).min(*to));
    let mut bottoms = Vec::new();
    let mut bends = HashMap::new();
    for (from, to, turn_x) in &mut wires {
        let top = (*from).min(*to);
        let bottom = (*from).max(*to);
        let column = match bottoms.iter().position(|last| *last < top) {
            Some(column) => {
                bottoms[column] = bottom;
                column
            }
            None => {
                bottoms.push(bottom);
                bottoms.len() - 1
            }
        };
        *turn_x = x + column as i32;
        bends.insert(*from, (*turn_x, true));
        bends.insert(*to, (*turn_x, false));
    }

    let end = x + bottoms.len() as i32;
    for (from, to, turn_x) in wires {
        east_belts(parts, x, turn_x, from);
        east_belts(parts, turn_x + 1, end, to);
        let step = (to - from).signum();
        let heading = if step > 0 { SOUTH } else { NORTH };
        let crosses = |y| {
            y > from.min(to)
                && y < from.max(to)
                && bends.get(&y).is_some_and(
                    |&(at, source)| {
                        if source { turn_x < at } else { turn_x > at }
                    },
                )
        };
        let mut y = from;
        while y != to {
            if crosses(y + step) {
                // Two close crossings share one tunnel so their endpoints can't overlap.
                let mut exit = y + 2 * step;
                while crosses(exit) || crosses(exit + step) {
                    exit += step;
                }
                debug_assert!(exit != to && (exit - y).abs() <= EXPRESS_TUNNEL_SPAN);
                parts.push(Part {
                    x: turn_x,
                    y,
                    kind: Kind::Input,
                    direction: heading,
                });
                parts.push(Part {
                    x: turn_x,
                    y: exit,
                    kind: Kind::Output,
                    direction: heading,
                });
                y = exit;
            } else {
                push_belt(parts, turn_x, y, heading);
            }
            y += step;
        }
        push_belt(parts, turn_x, to, EAST);
    }
    end
}

fn lane_mask(count: usize) -> u64 {
    u64::MAX >> (u64::BITS as usize - count)
}

fn has_lane(mask: u64, lane: usize) -> bool {
    mask & (1 << lane) != 0
}

fn through_splitters(mut lanes: u64, bit: usize, capacity: usize) -> u64 {
    for lane in 0..capacity {
        if has_lane(lanes, lane) {
            lanes |= 1 << (lane ^ (1 << bit));
        }
    }
    lanes
}

fn connected_lanes(stages: &[usize], capacity: usize, inputs: u64, outputs: u64) -> Vec<u64> {
    // Route only wires that an input can reach and that can reach an output.
    let mut live = vec![0; stages.len() + 1];
    live[0] = inputs;
    for (stage, &bit) in stages.iter().enumerate() {
        live[stage + 1] = through_splitters(live[stage], bit, capacity);
    }

    let mut upstream = outputs;
    live[stages.len()] &= outputs;
    for (stage, &bit) in stages.iter().enumerate().rev() {
        upstream = through_splitters(upstream, bit, capacity);
        live[stage] &= upstream;
    }
    live
}

// Splitter columns connect pairs differing in one bit. The reverse columns
// form a Beneš network when reducing the number of external belts.
fn square(
    parts: &mut Vec<Part>,
    start: i32,
    size: usize,
    open_inputs: usize,
    open_outputs: usize,
    reverse_stages: bool,
) -> (i32, usize) {
    if size == 1 {
        east_belts(parts, start, start + 3, 0);
        return (start + 2, 0);
    }

    let capacity = size.next_power_of_two();
    let feedback = capacity - size;
    let bits = capacity.ilog2() as usize;
    let mut stages: Vec<_> = (0..bits).collect();
    if reverse_stages {
        stages.extend((0..bits - 1).rev());
    }
    let feedback_lanes = lane_mask(capacity) ^ lane_mask(size);
    let live = connected_lanes(
        &stages,
        capacity,
        lane_mask(open_inputs) | feedback_lanes,
        lane_mask(open_outputs) | feedback_lanes,
    );

    let first = start + feedback as i32 + 1;
    let mut x = first;
    let mut previous_rows = [0; MAX_LANES];
    for (stage, &bit) in stages.iter().enumerate() {
        let bank = stage % 2;
        let mut order = vec![0; capacity];
        for lane in 0..capacity {
            order[lane_for(lane, bit)] = lane;
        }
        if reverse_stages {
            let used = live[stage] | live[stage + 1];
            order = order
                .as_chunks::<2>()
                .0
                .iter()
                .filter(|pair| pair.iter().any(|&lane| has_lane(used, lane)))
                .flatten()
                .copied()
                .collect();
        }
        let mut rows = [0; MAX_LANES];
        for (lane, &logical) in order.iter().enumerate() {
            rows[logical] = lane_row(lane, bank);
        }
        if stage > 0 {
            let tracks = (0..capacity)
                .filter(|&lane| has_lane(live[stage], lane))
                .map(|lane| (previous_rows[lane], rows[lane]));
            x = connect_columns(parts, x, tracks);
        }
        x = splitter_column(
            parts,
            x,
            bank,
            order.len(),
            |lane| has_lane(live[stage], order[lane]),
            |lane| has_lane(live[stage + 1], order[lane]),
        );
        previous_rows = rows;
    }

    let bank = (stages.len() - 1) % 2;
    let end = x + feedback as i32 + 1;
    for lane in 0..open_inputs {
        east_belts(parts, start, first, lane_row(lane, 0));
    }
    for lane in 0..open_outputs {
        east_belts(parts, x, end + 1, lane_row(lane, bank));
    }

    // Each surplus output wraps beneath the network to its corresponding input.
    for index in 0..feedback {
        let lane = size + index;
        let inlet = lane_row(lane, 0);
        let outlet = lane_row(lane, bank);
        let left = start + 1 + index as i32;
        let right = end - 1 - index as i32;
        let bottom = lane_row(capacity, bank) + (feedback - index) as i32;
        east_belts(parts, x, right, outlet);
        for y in outlet..bottom {
            push_belt(parts, right, y, SOUTH);
        }
        for column in (left + 1..=right).rev() {
            push_belt(parts, column, bottom, WEST);
        }
        for y in (inlet + 1..=bottom).rev() {
            push_belt(parts, left, y, NORTH);
        }
        east_belts(parts, left, first, inlet);
    }

    (end, bank)
}

fn generate_layout(inputs: usize, outputs: usize) -> Layout {
    let mut parts = Vec::new();
    let reduction = (inputs > outputs).then(|| {
        square(
            &mut parts,
            0,
            inputs.next_power_of_two(),
            inputs,
            outputs,
            true,
        )
    });
    // For a power-of-two output count, the final reverse columns already
    // balance exactly those outlets as a square butterfly.
    let (end, bank) = match reduction {
        Some(reduction) if outputs.is_power_of_two() => reduction,
        _ => square(
            &mut parts,
            reduction.map_or(0, |(end, _)| end + 1),
            outputs,
            inputs.min(outputs),
            outputs,
            false,
        ),
    };
    let height = parts
        .iter()
        .map(|part| part.y + if part.kind == Kind::Splitter { 2 } else { 1 })
        .max()
        .expect("generated layout has at least one belt");

    Layout {
        width: end + 1,
        height,
        parts,
        input_rows: (0..inputs).map(|lane| lane_row(lane, 0)).collect(),
        output_rows: (0..outputs).map(|lane| lane_row(lane, bank)).collect(),
        ..Layout::default()
    }
}

struct PortRoutes {
    rows: Vec<i32>,
    path: PortPath,
    width: i32,
}

enum PortPath {
    Bends(Vec<i32>),
    PackedStation(&'static str),
}

impl PortRoutes {
    fn new(track_rows: &[i32], mode: PortMode) -> Self {
        let rows: Vec<_> = match mode {
            PortMode::Spacing(gap) => {
                let pitch = gap as i32 + 1;
                let span = (track_rows.len() as i32 - 1) * pitch;
                let top = (track_rows[0] + track_rows[track_rows.len() - 1] - span).div_euclid(2);
                (0..track_rows.len())
                    .map(|lane| top + lane as i32 * pitch)
                    .collect()
            }
            PortMode::Station => {
                let rows = station::rows(track_rows.len(), track_rows[0]);
                if let Some(pattern) = station::packed_pattern(track_rows) {
                    return Self {
                        rows,
                        width: pattern.lines().next().unwrap().len() as i32,
                        path: PortPath::PackedStation(pattern),
                    };
                }
                rows
            }
        };

        // Overlapping bends turn from the outside in; disjoint ones can share a column.
        let mut bends = vec![0; rows.len()];
        for lane in (0..rows.len()).rev() {
            if rows[lane] >= track_rows[lane] {
                continue;
            }
            let mut bend = 1;
            for lower in lane + 1..rows.len() {
                if rows[lower] > track_rows[lane] {
                    break;
                }
                bend = bend.max(bends[lower] + 1);
            }
            bends[lane] = bend;
        }
        for lane in 0..rows.len() {
            if rows[lane] <= track_rows[lane] {
                continue;
            }
            let mut bend = 1;
            for upper in (0..lane).rev() {
                if rows[upper] < track_rows[lane] {
                    break;
                }
                bend = bend.max(bends[upper] + 1);
            }
            bends[lane] = bend;
        }
        let bend = bends.iter().copied().max().unwrap_or_default();
        let width = if bend == 0 { 0 } else { bend + 1 };
        Self {
            rows,
            path: PortPath::Bends(bends),
            width,
        }
    }

    fn append(&self, parts: &mut Vec<Part>, track_rows: &[i32], left: bool, boundary: i32) {
        let bends = match self.path {
            PortPath::Bends(ref bends) => bends,
            PortPath::PackedStation(pattern) => {
                station::append(parts, pattern, self.width, track_rows[0], left, boundary);
                return;
            }
        };
        for (lane, &track_row) in track_rows.iter().enumerate() {
            let port_row = self.rows[lane];
            let bend = bends[lane];
            for column in 0..self.width {
                let x = if left {
                    column
                } else {
                    boundary + self.width - 1 - column
                };
                if bend == column && port_row != track_row {
                    let (from, to) = if left {
                        (port_row, track_row)
                    } else {
                        (track_row, port_row)
                    };
                    let heading = if from < to { SOUTH } else { NORTH };
                    for y in from.min(to)..=from.max(to) {
                        push_belt(parts, x, y, if y == to { EAST } else { heading });
                    }
                } else {
                    let y = if column < bend { port_row } else { track_row };
                    push_belt(parts, x, y, EAST);
                }
            }
        }
    }
}

fn route_ports(layout: &mut Layout, input_mode: PortMode, output_mode: PortMode) {
    let inputs = PortRoutes::new(&layout.input_rows, input_mode);
    let outputs = PortRoutes::new(&layout.output_rows, output_mode);

    for part in &mut layout.parts {
        part.x += inputs.width;
    }
    inputs.append(&mut layout.parts, &layout.input_rows, true, 0);
    outputs.append(
        &mut layout.parts,
        &layout.output_rows,
        false,
        layout.width + inputs.width,
    );

    let top = inputs.rows[0].min(outputs.rows[0]).min(0);
    if top < 0 {
        for part in &mut layout.parts {
            part.y -= top;
        }
    }
    layout.width += inputs.width + outputs.width;
    layout.height = layout
        .height
        .max(inputs.rows[inputs.rows.len() - 1] + 1)
        .max(outputs.rows[outputs.rows.len() - 1] + 1)
        - top;
    layout.input_rows = inputs.rows.into_iter().map(|row| row - top).collect();
    layout.output_rows = outputs.rows.into_iter().map(|row| row - top).collect();
}

fn tunnel_straight_runs(layout: &mut Layout, columns: std::ops::Range<i32>, procedural: bool) {
    if procedural {
        optimize::optimize_tracks(layout, columns);
        return;
    }
    // Existing underground belts can block new pairs on the same axis.
    let mut underground = HashSet::new();
    for &((x, y), (end_x, end_y)) in &layout.tunnels {
        let axis = u8::from(y == end_y);
        for tile_x in x.min(end_x)..=x.max(end_x) {
            for tile_y in y.min(end_y)..=y.max(end_y) {
                underground.insert((tile_x, tile_y, axis));
            }
        }
    }

    let straight: HashMap<_, _> = layout
        .parts
        .iter()
        .enumerate()
        .filter_map(|(index, part)| {
            let tile = (part.x, part.y);
            let straight_feed = match layout.feeds.get(&tile) {
                Some(feeds) => feeds.as_slice() == [part.direction],
                None => {
                    part.x == 0
                        && part.direction == EAST
                        && layout.input_rows.binary_search(&part.y).is_ok()
                }
            };
            (part.kind == Kind::Belt
                && columns.contains(&part.x)
                && straight_feed
                && !underground.contains(&(part.x, part.y, part.direction % 2)))
            .then_some((tile, (index, part.direction)))
        })
        .collect();

    let mut run = Vec::new();
    let mut keep = vec![true; layout.parts.len()];
    for (&(x, y), &(_, direction)) in &straight {
        let (dx, dy) = DIRECTIONS[direction as usize];
        if straight
            .get(&(x - dx, y - dy))
            .is_some_and(|&(_, previous)| previous == direction)
        {
            continue;
        }
        run.clear();
        let (mut x, mut y) = (x, y);
        while let Some(&(index, heading)) = straight.get(&(x, y))
            && heading == direction
        {
            run.push(index);
            x += dx;
            y += dy;
        }
        for section in run.chunks(EXPRESS_TUNNEL_SPAN as usize + 1) {
            if let [entry, middle @ .., exit] = section
                && middle.len() >= 2
            {
                layout.parts[*entry].kind = Kind::Input;
                layout.parts[*exit].kind = Kind::Output;
                for &index in middle {
                    keep[index] = false;
                }
            }
        }
    }
    let mut keep = keep.into_iter();
    layout.parts.retain(|_| keep.next().unwrap());
    index_tracks(layout);
}

fn index_tracks(layout: &mut Layout) {
    layout.feeds.clear();
    layout.tunnels.clear();
    let mut exits = HashMap::new();
    for part in &layout.parts {
        let (dx, dy) = DIRECTIONS[part.direction as usize];
        match part.kind {
            Kind::Input => continue,
            Kind::Output => {
                exits.insert((part.x, part.y, part.direction), (part.x, part.y));
            }
            _ => {}
        }
        let lanes = if part.kind == Kind::Splitter { 2 } else { 1 };
        for lane in 0..lanes {
            let tile = (part.x + dx + dy.abs() * lane, part.y + dy + dx.abs() * lane);
            layout.feeds.entry(tile).or_default().push(part.direction);
        }
    }
    for part in layout.parts.iter().filter(|part| part.kind == Kind::Input) {
        let (dx, dy) = DIRECTIONS[part.direction as usize];
        if let Some(&exit) = (1..=EXPRESS_TUNNEL_SPAN).find_map(|distance| {
            exits.get(&(
                part.x + dx * distance,
                part.y + dy * distance,
                part.direction,
            ))
        }) {
            layout.tunnels.push(((part.x, part.y), exit));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PortMode::{Spacing, Station};

    fn check_geometry(layout: &Layout, inputs: usize, outputs: usize, gaps: (usize, usize)) {
        check_port_geometry(layout, inputs, outputs, (Spacing(gaps.0), Spacing(gaps.1)));
    }

    fn check_port_geometry(
        layout: &Layout,
        inputs: usize,
        outputs: usize,
        modes: (PortMode, PortMode),
    ) {
        let mut occupied = HashSet::new();
        for part in &layout.parts {
            let (dx, dy) = DIRECTIONS[part.direction as usize];
            let mut claim = |x, y| {
                assert!((0..layout.width).contains(&x) && (0..layout.height).contains(&y));
                assert!(occupied.insert((x, y)), "overlapping parts at {x},{y}");
            };
            claim(part.x, part.y);
            if part.kind == Kind::Splitter {
                claim(part.x + dy.abs(), part.y + dx.abs());
            }
        }
        for (x, rows, count, mode) in [
            (0, &layout.input_rows, inputs, modes.0),
            (layout.width - 1, &layout.output_rows, outputs, modes.1),
        ] {
            assert_eq!(rows.len(), count);
            match mode {
                Spacing(gap) => {
                    assert!(
                        rows.windows(2)
                            .all(|pair| pair[1] - pair[0] == gap as i32 + 1)
                    );
                }
                Station => assert_eq!(*rows, station::rows(count, rows[0])),
            }
            let mut edge_rows: Vec<_> = layout
                .parts
                .iter()
                .filter(|part| part.x == x && (x == 0 || part.direction == EAST))
                .flat_map(|part| {
                    assert_eq!(part.direction, EAST);
                    let ports: Vec<_> = match part.kind {
                        Kind::Belt => vec![part.y],
                        Kind::Output if x != 0 => vec![part.y],
                        Kind::Splitter => [part.y, part.y + 1]
                            .into_iter()
                            .filter(|y| rows.binary_search(y).is_ok())
                            .collect(),
                        Kind::Input if mode == Station && x == 0 => vec![part.y],
                        Kind::Output if mode == Station && x == layout.width - 1 => vec![part.y],
                        _ => panic!("invalid port at {x},{}", part.y),
                    };
                    assert!(!ports.is_empty(), "missing port at {x},{}", part.y);
                    ports
                })
                .collect();
            edge_rows.sort_unstable();
            assert_eq!(&edge_rows, rows);
        }

        let tunnels: HashSet<_> = layout.tunnels.iter().map(|&(_, output)| output).collect();
        assert_eq!(tunnels.len(), layout.tunnels.len());
        assert_eq!(
            layout.tunnels.len(),
            layout
                .parts
                .iter()
                .filter(|part| part.kind == Kind::Input)
                .count()
        );
        assert_eq!(
            layout.tunnels.len(),
            layout
                .parts
                .iter()
                .filter(|part| part.kind == Kind::Output)
                .count()
        );
    }

    #[test]
    fn two_to_three_feedback_layout_trades_height_for_length_and_entities() {
        for gaps in [(0, 0), (1, 2), (MAX_GAP, MAX_GAP)] {
            let alternate = get_alternate_two_three(Spacing(gaps.0), Spacing(gaps.1)).unwrap();
            check_geometry(&alternate, 2, 3, gaps);
            if gaps == (0, 0) {
                let inline = get_layout(2, 3, 0, 0).unwrap();
                assert_eq!(
                    (alternate.width, alternate.height, alternate.parts.len()),
                    (5, 7, 22)
                );
                assert_eq!(alternate.input_rows, [3, 4]);
                assert_eq!(alternate.output_rows, [3, 4, 5]);
                assert!(alternate.width < inline.width && alternate.height > inline.height);
                assert!(alternate.parts.len() < inline.parts.len());
            }
        }
    }

    #[test]
    fn composed_cores_preserve_port_geometry_and_connect_every_input_to_every_output() {
        for inputs in 1..=16 {
            for outputs in 1..=8 {
                for (input, output) in [
                    (Spacing(0), Spacing(0)),
                    (Spacing(1), Spacing(MAX_GAP)),
                    (Station, Spacing(0)),
                    (Spacing(0), Station),
                ] {
                    for layout in composed_layouts(inputs, outputs, input, output) {
                        check_port_geometry(&layout, inputs, outputs, (input, output));
                        check_paths(&layout, false);
                    }
                }
            }
        }
        // Verify improved costs on PR #3's baseline composed sizes.
        for (inputs, outputs, max_cost) in [(5, 3, 1235), (9, 6, 4140)] {
            let best = composed_layouts(inputs, outputs, Spacing(0), Spacing(0))
                .iter()
                .map(|l| l.parts.iter().map(|p| p.kind.cost()).sum::<usize>())
                .min();
            assert!(best.is_some_and(|cost| cost <= max_cost));
        }
    }

    #[test]
    fn composed_layouts_cover_arbitrary_dimensions_with_exact_flow_and_ports() {
        let cases = [
            (1, 12),
            (1, 24),
            (3, 3),
            (5, 5),
            (7, 5),
            (9, 9),
            (10, 10),
            (12, 1),
            (12, 10),
            (13, 13),
            (15, 12),
            (16, 11),
            (16, 12),
            (17, 17),
            (20, 16),
            (23, 23),
            (24, 12),
            (24, 18),
            (31, 31),
            (32, 1),
            (32, 16),
            (32, 24),
            (36, 36),
            (42, 42),
            (48, 32),
            (49, 49),
            (50, 25),
            (63, 63),
            (64, 16),
            (64, 32),
            (64, 48),
            (64, 63),
            (64, 64),
        ];
        let cost = |l: &Layout| l.parts.iter().map(|p| p.kind.cost()).sum::<usize>();
        for (inputs, outputs) in cases {
            let candidates = composed_layouts(inputs, outputs, Spacing(0), Spacing(0));
            assert!(
                !candidates.is_empty(),
                "expected composed candidate for {inputs}x{outputs}"
            );
            let best_cost = candidates.iter().min_by_key(|l| cost(l)).unwrap();
            let best_area = candidates
                .iter()
                .min_by_key(|l| l.width * l.height)
                .unwrap();
            for layout in [best_cost, best_area] {
                check_port_geometry(layout, inputs, outputs, (Spacing(0), Spacing(0)));
                check_balanced_flow(layout, inputs, outputs);
            }
        }
        // Verify new inline solutions exist for composite squares, trees, and Clos reductions.
        for (inputs, outputs) in [
            (1, 12),
            (1, 24),
            (12, 1),
            (12, 8),
            (16, 12),
            (24, 12),
            (32, 16),
            (36, 36),
            (42, 42),
            (49, 49),
            (64, 48),
            (64, 64),
        ] {
            let inline_h = inputs.max(outputs) as i32;
            let candidates = composed_layouts(inputs, outputs, Spacing(0), Spacing(0));
            let inline = candidates
                .iter()
                .find(|l| l.height == inline_h)
                .unwrap_or_else(|| {
                    panic!("expected inline composed design for {inputs}x{outputs}")
                });
            check_port_geometry(inline, inputs, outputs, (Spacing(0), Spacing(0)));
            check_balanced_flow(inline, inputs, outputs);
        }
        // Verify spaced ports and station adapters work on composed layouts.
        for (inputs, outputs, in_mode, out_mode) in [
            (12, 18, Station, Station),
            (18, 12, Station, Spacing(2)),
            (24, 12, Spacing(1), Station),
            (36, 36, Station, Station),
            (16, 12, Spacing(3), Spacing(MAX_GAP)),
        ] {
            let candidates = composed_layouts(inputs, outputs, in_mode, out_mode);
            assert!(!candidates.is_empty());
            for layout in &candidates {
                check_port_geometry(layout, inputs, outputs, (in_mode, out_mode));
            }
        }
    }

    fn check_balanced_flow(layout: &Layout, inputs: usize, outputs: usize) {
        let mut tile_to_part = HashMap::new();
        for (id, part) in layout.parts.iter().enumerate() {
            tile_to_part.insert((part.x, part.y), id);
            if part.kind == Kind::Splitter {
                let (dx, dy) = DIRECTIONS[part.direction as usize];
                tile_to_part.insert((part.x + dy.abs(), part.y + dx.abs()), id);
            }
        }
        let tunnel_exit: HashMap<Tile, usize> = layout
            .tunnels
            .iter()
            .map(|&(entry, exit)| (entry, tile_to_part[&exit]))
            .collect();
        let n = layout.parts.len();
        let out_row_idx: HashMap<i32, usize> = layout
            .output_rows
            .iter()
            .enumerate()
            .map(|(j, &r)| (r, j))
            .collect();
        let mut outs = vec![Vec::new(); n];
        for (id, part) in layout.parts.iter().enumerate() {
            let (dx, dy) = DIRECTIONS[part.direction as usize];
            match part.kind {
                Kind::Input => {
                    if let Some(&dst) = tunnel_exit.get(&(part.x, part.y)) {
                        outs[id].push(dst);
                    }
                }
                Kind::Belt | Kind::Output => {
                    if part.x == layout.width - 1
                        && part.direction == EAST
                        && let Some(&j) = out_row_idx.get(&part.y)
                    {
                        outs[id].push(n + j);
                        continue;
                    }
                    if let Some(&dst) = tile_to_part.get(&(part.x + dx, part.y + dy)) {
                        outs[id].push(dst);
                    }
                }
                Kind::Splitter => {
                    for lane in 0..2 {
                        let tx = part.x + dy.abs() * lane;
                        let ty = part.y + dx.abs() * lane;
                        if tx == layout.width - 1
                            && part.direction == EAST
                            && let Some(&j) = out_row_idx.get(&ty)
                        {
                            outs[id].push(n + j);
                            continue;
                        }
                        if let Some(&dst) = tile_to_part.get(&(tx + dx, ty + dy)) {
                            outs[id].push(dst);
                        }
                    }
                }
            }
        }
        let in_parts: Vec<usize> = layout
            .input_rows
            .iter()
            .map(|&r| tile_to_part[&(0, r)])
            .collect();

        // Single-input steady-state balance: each input delivers 1/N to every output.
        let expected = 1.0 / outputs as f64;
        let sample_inputs: Vec<usize> = if inputs <= 12 {
            (0..inputs).collect()
        } else {
            let mut v = vec![0, 1, inputs / 3, inputs / 2, inputs - 2, inputs - 1];
            v.sort_unstable();
            v.dedup();
            v
        };
        for inp in sample_inputs {
            let mut flow = vec![0.0_f64; n];
            let mut next = vec![0.0_f64; n];
            let mut out_acc = vec![0.0_f64; outputs];
            flow[in_parts[inp]] = 1.0;
            for _ in 0..3000 {
                next.fill(0.0);
                let mut active = 0.0_f64;
                for id in 0..n {
                    let f = flow[id];
                    if f <= 1e-14 {
                        continue;
                    }
                    active += f;
                    let deg = outs[id].len();
                    if deg == 0 {
                        continue;
                    }
                    let share = f / deg as f64;
                    for &dst in &outs[id] {
                        if dst >= n {
                            out_acc[dst - n] += share;
                        } else {
                            next[dst] += share;
                        }
                    }
                }
                std::mem::swap(&mut flow, &mut next);
                if active < 1e-10 {
                    break;
                }
            }
            for (j, &val) in out_acc.iter().enumerate() {
                assert!(
                    (val - expected).abs() < 1e-4,
                    "{inputs}x{outputs} input {inp} output {j}: got {val}, expected {expected}"
                );
            }
        }

        // Saturated throughput capacity via Dinic max-flow >= min(M, N).
        let src = n + outputs;
        let snk = src + 1;
        let mut adj: Vec<Vec<(usize, i32, usize)>> = vec![Vec::new(); snk + 1];
        let mut add_edge = |u: usize, v: usize, cap: i32| {
            let a = adj[u].len();
            let b = adj[v].len();
            adj[u].push((v, cap, b));
            adj[v].push((u, 0, a));
        };
        for &inp_id in &in_parts {
            add_edge(src, inp_id, 1);
        }
        for j in 0..outputs {
            add_edge(n + j, snk, 1);
        }
        for (id, edges) in outs.iter().enumerate() {
            for &dst in edges {
                add_edge(id, dst, 1);
            }
        }
        let mut max_flow = 0;
        loop {
            let mut level = vec![-1_i32; snk + 1];
            let mut queue = std::collections::VecDeque::new();
            level[src] = 0;
            queue.push_back(src);
            while let Some(u) = queue.pop_front() {
                for &(v, cap, _) in &adj[u] {
                    if cap > 0 && level[v] < 0 {
                        level[v] = level[u] + 1;
                        queue.push_back(v);
                    }
                }
            }
            if level[snk] < 0 {
                break;
            }
            let mut ptr = vec![0usize; snk + 1];
            fn dfs(
                adj: &mut [Vec<(usize, i32, usize)>],
                level: &[i32],
                ptr: &mut [usize],
                u: usize,
                t: usize,
                pushed: i32,
            ) -> i32 {
                if pushed == 0 || u == t {
                    return pushed;
                }
                while ptr[u] < adj[u].len() {
                    let (v, cap, rev) = adj[u][ptr[u]];
                    if cap > 0 && level[v] == level[u] + 1 {
                        let tr = dfs(adj, level, ptr, v, t, pushed.min(cap));
                        if tr > 0 {
                            adj[u][ptr[u]].1 -= tr;
                            adj[v][rev].1 += tr;
                            return tr;
                        }
                    }
                    ptr[u] += 1;
                }
                0
            }
            loop {
                let pushed = dfs(&mut adj, &level, &mut ptr, src, snk, i32::MAX);
                if pushed == 0 {
                    break;
                }
                max_flow += pushed;
            }
        }
        assert_eq!(
            max_flow,
            inputs.min(outputs) as i32,
            "{inputs}x{outputs}: max-flow {max_flow} != {}",
            inputs.min(outputs)
        );
    }

    #[test]
    fn generated_and_compact_layouts_have_exact_port_spacing() {
        for (inputs, outputs) in [
            (1, 1),
            (1, 8),
            (4, 4),
            (3, 5),
            (12, 12),
            (16, 16),
            (32, 32),
            (9, 6),
            (64, 33),
            (33, 64),
        ] {
            for gaps in [(0, 0), (1, 2), (MAX_GAP, MAX_GAP)] {
                let layout = get_layout(inputs, outputs, gaps.0, gaps.1).unwrap();
                check_geometry(&layout, inputs, outputs, gaps);
            }
        }
        let adjacent = get_layout(12, 12, 0, 0).unwrap();
        assert!(adjacent.height < 80, "oversized 12×12: {}", adjacent.height);
        assert!(adjacent.width < 70, "overly wide 12×12: {}", adjacent.width);
        let compact = get_layout(4, 4, 0, 0).unwrap();
        assert_eq!((compact.width, compact.height), (7, 4));
    }

    #[test]
    fn inline_four_to_four_is_compact_balanced_and_clean_at_all_spacings() {
        let layout = get_layout(4, 4, 0, 0).unwrap();
        assert_eq!((layout.width, layout.height), (7, 4));
        assert!(!layout.from_sat_catalog);
        let cost: usize = layout.parts.iter().map(|part| part.kind.cost()).sum();
        assert_eq!(cost, 330);
        assert_eq!(layout.parts.len(), 22);
        assert!(layout.feeds.values().all(|feeds| feeds.len() == 1));
        check_tracks(&layout);
        check_balanced_flow(&layout, 4, 4);

        for input_gap in 0..=MAX_GAP {
            for output_gap in 0..=MAX_GAP {
                let spaced = get_layout(4, 4, input_gap, output_gap).unwrap();
                check_geometry(&spaced, 4, 4, (input_gap, output_gap));
                assert!(spaced.feeds.values().all(|feeds| feeds.len() == 1));
                check_tracks(&spaced);
                if input_gap <= 2 && output_gap <= 2 {
                    check_balanced_flow(&spaced, 4, 4);
                }
            }
        }
    }

    #[test]
    fn port_routes_do_not_add_sideloads_to_generated_layouts() {
        for gaps in [(0, 0), (1, 2), (MAX_GAP, 1)] {
            let layout = get_layout(13, 13, gaps.0, gaps.1).unwrap();
            assert!(layout.feeds.values().all(|feeds| feeds.len() == 1));

            let occupied: HashMap<_, _> = layout
                .parts
                .iter()
                .flat_map(|part| {
                    let mut tiles = vec![((part.x, part.y), part)];
                    if part.kind == Kind::Splitter {
                        tiles.push(((part.x, part.y + 1), part));
                    }
                    tiles
                })
                .collect();
            for &((x, y), (end_x, end_y)) in &layout.tunnels {
                let direction = occupied[&(x, y)].direction;
                let (dx, dy) = DIRECTIONS[direction as usize];
                let length = (x - end_x).abs() + (y - end_y).abs();
                assert!((2..=EXPRESS_TUNNEL_SPAN).contains(&length));
                assert_eq!((x + dx * length, y + dy * length), (end_x, end_y));
                for distance in 1..length {
                    if let Some(part) = occupied.get(&(x + dx * distance, y + dy * distance)) {
                        assert!(part.direction != direction || part.kind == Kind::Belt);
                    }
                }
            }
        }
    }

    #[test]
    fn straight_runs_use_tunnels_without_disturbing_side_feeds_or_existing_pairs() {
        let mut layout = Layout {
            width: 22,
            height: 7,
            ..Layout::default()
        };
        east_belts(&mut layout.parts, 0, 4, 0);
        east_belts(&mut layout.parts, 0, 5, 1);
        east_belts(&mut layout.parts, 0, 22, 2);
        east_belts(&mut layout.parts, 0, 7, 3);
        push_belt(&mut layout.parts, 3, 4, NORTH);
        east_belts(&mut layout.parts, 1, 9, 6);
        layout.parts.extend([
            Part {
                x: 9,
                y: 6,
                kind: Kind::Input,
                direction: WEST,
            },
            Part {
                x: 0,
                y: 6,
                kind: Kind::Output,
                direction: WEST,
            },
        ]);
        index_tracks(&mut layout);
        let last_column = layout.width - 1;
        tunnel_straight_runs(&mut layout, 1..last_column, true);

        assert_eq!(
            layout.tunnels.iter().copied().collect::<HashSet<_>>(),
            HashSet::from([
                ((1, 1), (4, 1)),
                ((1, 2), (10, 2)),
                ((11, 2), (20, 2)),
                ((9, 6), (0, 6)),
            ])
        );
        assert_eq!(layout.feeds[&(3, 3)].len(), 2);
        assert!(
            layout
                .parts
                .iter()
                .any(|part| { (part.x, part.y, part.kind) == (21, 2, Kind::Belt) })
        );
    }

    #[test]
    fn reduction_only_places_tracks_between_real_ports() {
        for gaps in [(0, 0), (1, 2)] {
            let layout = get_layout(12, 4, gaps.0, gaps.1).unwrap();
            check_geometry(&layout, 12, 4, gaps);
            assert!(layout.width <= 56 && layout.height <= 63 && layout.parts.len() <= 1_256);

            check_tracks(&layout);
        }
    }

    #[test]
    fn dense_squares_keep_belts_adjacent_and_use_less_space() {
        for (size, max_width) in [(12, 38), (14, 41), (16, 41), (32, 92), (64, 191)] {
            let layout = get_layout(size, size, 0, 0).unwrap();
            assert_eq!(layout.height, size as i32);
            assert!(layout.width <= max_width);
            check_geometry(&layout, size, size, (0, 0));
            check_tracks(&layout);
        }

        for gaps in [(1, 2), (3, 3), (MAX_GAP, MAX_GAP)] {
            let layout = get_layout(16, 16, gaps.0, gaps.1).unwrap();
            check_geometry(&layout, 16, 16, gaps);
            let mut standard = generate_layout(16, 16);
            route_ports(&mut standard, Spacing(gaps.0), Spacing(gaps.1));
            assert!(layout.width * layout.height <= standard.width * standard.height);
        }
    }

    #[test]
    fn dense_rectangles_keep_adjacent_ports_and_live_tracks() {
        for (outputs, max_width, height, max_parts) in [(16, 59, 24, 1_080), (32, 68, 32, 1_687)] {
            let layout = get_layout(24, outputs, 0, 0).unwrap();
            assert_eq!(layout.height, height);
            assert!(layout.width <= max_width && layout.parts.len() <= max_parts);
            check_tracks(&layout);

            for input_gap in 0..=MAX_GAP {
                for output_gap in 0..=MAX_GAP {
                    let layout = get_layout(24, outputs, input_gap, output_gap).unwrap();
                    check_geometry(&layout, 24, outputs, (input_gap, output_gap));
                }
            }
        }
    }

    #[test]
    fn dense_24_to_24_packs_the_same_number_of_belts_into_less_space() {
        let layout = get_layout(24, 24, 0, 0).unwrap();
        assert_eq!(layout.height, 24);
        assert!(layout.width <= 61 && layout.parts.len() <= 1_299);
        check_tracks(&layout);

        for input_gap in 0..=MAX_GAP {
            for output_gap in 0..=MAX_GAP {
                let layout = get_layout(24, 24, input_gap, output_gap).unwrap();
                check_geometry(&layout, 24, 24, (input_gap, output_gap));
            }
        }
    }

    #[test]
    fn compact_variants_stay_smaller_with_the_same_ports() {
        for (outputs, width, height, parts) in
            [(16, 29, 32, 631), (24, 31, 24, 626), (32, 25, 32, 575)]
        {
            let layout = get_layout_with_ports(24, outputs, Spacing(0), Spacing(0), true).unwrap();
            assert_eq!((layout.width, layout.height), (width, height));
            assert!(layout.parts.len() <= parts);
            assert!(
                layout
                    .parts
                    .iter()
                    .filter(|part| part.x == 0 || (outputs != 16 && part.x == layout.width - 1))
                    .all(|part| part.kind == Kind::Splitter)
            );
            check_tracks(&layout);

            for input_gap in 0..=MAX_GAP {
                for output_gap in 0..=MAX_GAP {
                    let layout = get_layout_with_ports(
                        24,
                        outputs,
                        Spacing(input_gap),
                        Spacing(output_gap),
                        true,
                    )
                    .unwrap();
                    check_geometry(&layout, 24, outputs, (input_gap, output_gap));
                    let standard = get_layout(24, outputs, input_gap, output_gap).unwrap();
                    assert!(layout.width * layout.height <= standard.width * standard.height);
                }
            }
        }
    }

    #[test]
    fn sixteen_to_twenty_four_trades_length_for_build_cost() {
        let compact = get_layout_with_ports(16, 24, Spacing(0), Spacing(0), true).unwrap();
        let economical = get_layout(16, 24, 0, 0).unwrap();
        assert_eq!((compact.width, compact.height), (21, 24));
        assert_eq!((economical.width, economical.height), (24, 24));
        let cost = |layout: &Layout| layout.parts.iter().map(|p| p.kind.cost()).sum::<usize>();
        assert!(cost(&economical) < cost(&compact));
        for layout in [compact, economical] {
            check_geometry(&layout, 16, 24, (0, 0));
        }
    }

    #[test]
    fn seven_to_twenty_four_fits_inline_with_adjacent_ports() {
        let layout = get_layout_with_ports(7, 24, Spacing(0), Spacing(0), true).unwrap();
        assert_eq!((layout.width, layout.height), (13, 24));
        check_geometry(&layout, 7, 24, (0, 0));
    }

    #[test]
    fn compact_16_to_6_keeps_connected_ports_at_every_spacing() {
        let standard = get_layout(16, 6, 0, 0).unwrap();
        let compact = get_layout_with_ports(16, 6, Spacing(0), Spacing(0), true).unwrap();
        assert_eq!((compact.width, compact.height), (13, 16));
        assert!(compact.width * compact.height < standard.width * standard.height);

        for input_gap in 0..=MAX_GAP {
            for output_mode in (0..=MAX_GAP).map(Spacing).chain([Station]) {
                let input_mode = Spacing(input_gap);
                let layout = get_layout_with_ports(16, 6, input_mode, output_mode, true).unwrap();
                check_port_geometry(&layout, 16, 6, (input_mode, output_mode));
                check_tracks(&layout);
            }
        }
    }

    #[test]
    fn compact_reduction_routes_spaced_outputs_from_alternating_splitter_ports() {
        for output_gap in 1..=MAX_GAP {
            let layout =
                get_layout_with_ports(24, 16, Spacing(0), Spacing(output_gap), true).unwrap();
            let width = match output_gap {
                1 => 25,
                2 | 3 => 34,
                _ => 35,
            };
            assert_eq!(layout.width, width);
            if output_gap == 1 {
                assert_eq!(layout.height, 32);
                assert!(layout.output_rows.iter().copied().eq((0..32).step_by(2)));
            } else {
                let outlets: Vec<_> = layout.parts.iter().filter(|part| part.x == 25).collect();
                assert_eq!(outlets.len(), 16);
                assert!(outlets.iter().all(|part| part.direction == EAST));
                assert!(outlets.windows(2).all(|pair| pair[1].y - pair[0].y == 2));
            }
            check_geometry(&layout, 24, 16, (0, output_gap));
            check_tracks(&layout);
        }
    }

    #[test]
    fn station_adapters_group_ports_and_connect_to_the_balancer() {
        for (inputs, outputs, input_mode, output_mode, compact) in [
            (6, 6, Station, Station, false),
            (12, 18, Station, Station, false),
            (24, 16, Station, Spacing(3), true),
            (24, 24, Station, Station, true),
            (24, 24, Station, Station, false),
            (24, 32, Station, Spacing(0), true),
            (5, 24, Spacing(4), Station, false),
            (60, 60, Station, Station, false),
        ] {
            let layout =
                get_layout_with_ports(inputs, outputs, input_mode, output_mode, compact).unwrap();
            check_port_geometry(&layout, inputs, outputs, (input_mode, output_mode));
            check_tracks(&layout);
        }
        let four_cars = get_layout_with_ports(24, 24, Station, Station, true).unwrap();
        assert_eq!((four_cars.width, four_cars.height), (39, 27));
        assert!(get_layout_with_ports(7, 6, Station, Station, false).is_none());
        assert!(get_layout_with_ports(6, 7, Station, Station, false).is_none());
    }

    #[test]
    fn packed_station_adapters_have_one_independent_path_per_belt() {
        for (wagons, width) in (2..=10).zip([3, 4, 4, 5, 5, 5, 6, 7, 7]) {
            let tracks: Vec<_> = (2..2 + wagons * STATION_LANES as i32).collect();
            let route = PortRoutes::new(&tracks, Station);
            assert_eq!(route.width, width);
            for left in [true, false] {
                let mut layout = Layout::default();
                route.append(&mut layout.parts, &tracks, left, 0);
                index_tracks(&mut layout);
                let tunnels: HashMap<_, _> = layout.tunnels.iter().copied().collect();
                let mut belts: HashMap<_, _> = layout
                    .parts
                    .iter()
                    .map(|part| ((part.x, part.y), part))
                    .collect();
                assert_eq!(belts.len(), layout.parts.len());
                let (sources, sinks) = if left {
                    (&route.rows, &tracks)
                } else {
                    (&tracks, &route.rows)
                };
                let mut actual_sinks = Vec::new();
                for &source in sources {
                    let mut tile = (0, source);
                    let mut incoming = EAST;
                    let mut straight_run = 0;
                    while tile.0 < width {
                        let part = belts
                            .remove(&tile)
                            .expect("each path uses its own connected belts");
                        straight_run = if part.kind == Kind::Belt && part.direction == incoming {
                            straight_run + 1
                        } else {
                            0
                        };
                        assert!(straight_run <= 3);
                        incoming = part.direction;
                        tile = if part.kind == Kind::Input {
                            tunnels[&tile]
                        } else {
                            let (dx, dy) = DIRECTIONS[part.direction as usize];
                            (tile.0 + dx, tile.1 + dy)
                        };
                    }
                    actual_sinks.push(tile.1);
                }
                assert_eq!(actual_sinks[0], sinks[0]);
                actual_sinks.sort_unstable();
                assert_eq!(&actual_sinks, sinks);
                assert!(belts.is_empty());
            }
        }
    }

    fn check_tracks(layout: &Layout) {
        check_paths(layout, true);
    }

    fn check_paths(layout: &Layout, require_all_parts: bool) {
        let mut tiles = HashMap::new();
        for (id, part) in layout.parts.iter().enumerate() {
            tiles.insert((part.x, part.y), id);
            if part.kind == Kind::Splitter {
                let (dx, dy) = DIRECTIONS[part.direction as usize];
                tiles.insert((part.x + dy.abs(), part.y + dx.abs()), id);
            }
        }
        let tunnel_ends: HashMap<_, _> = layout.tunnels.iter().copied().collect();
        let mut downstream = vec![Vec::new(); layout.parts.len()];
        let mut upstream = vec![Vec::new(); layout.parts.len()];
        for (id, part) in layout.parts.iter().enumerate() {
            let (dx, dy) = DIRECTIONS[part.direction as usize];
            let mut connect = |tile: Tile| {
                if let Some(&target) = tiles.get(&tile) {
                    downstream[id].push(target);
                    upstream[target].push(id);
                }
            };
            if part.kind == Kind::Input {
                connect(tunnel_ends[&(part.x, part.y)]);
            } else {
                connect((part.x + dx, part.y + dy));
                if part.kind == Kind::Splitter {
                    connect((part.x + dx + dy.abs(), part.y + dy + dx.abs()));
                }
            }
        }

        let inputs = layout.input_rows.iter().map(|&row| tiles[&(0, row)]);
        let outputs: Vec<_> = layout
            .output_rows
            .iter()
            .map(|&row| tiles[&(layout.width - 1, row)])
            .collect();
        let mut supplied = HashSet::new();
        for input in inputs {
            let seen = reachable(&downstream, vec![input]);
            assert!(outputs.iter().all(|output| seen.contains(output)));
            supplied.extend(seen);
        }
        // Some catalog cores include isolated decorative belt loops. Every
        // input must still reach every output through the composed network.
        if require_all_parts {
            assert_eq!(supplied.len(), layout.parts.len());
        }
        assert_eq!(supplied, reachable(&upstream, outputs));
    }

    fn reachable(edges: &[Vec<usize>], mut to_visit: Vec<usize>) -> HashSet<usize> {
        let mut reached = HashSet::new();
        while let Some(id) = to_visit.pop() {
            if reached.insert(id) {
                to_visit.extend(&edges[id]);
            }
        }
        reached
    }

    #[test]
    fn rejects_counts_and_spacing_outside_their_ranges() {
        assert!(get_layout(0, 1, 0, 0).is_none());
        assert!(get_layout(1, MAX_LANES + 1, 0, 0).is_none());
        assert!(get_layout(1, 1, MAX_GAP + 1, 0).is_none());
        assert!(get_layout(1, 1, 0, MAX_GAP + 1).is_none());
    }
}
