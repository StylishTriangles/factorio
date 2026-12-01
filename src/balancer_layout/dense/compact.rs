use crate::balancer_layout::{EAST, Layout, compact_layout, push_belt};
use std::sync::LazyLock;

// Symmetric 7×4 inline 4→4 butterfly: outer belts step into the middle splitter
// while the inner pair tunnels cleanly beneath it to the final middle splitter.
static SQUARE_4_TO_4: LazyLock<Vec<String>> =
    LazyLock::new(|| read_pattern(include_str!("../../../data/compact_4_to_4.txt")));

// Four reversed Factorio-SAT 6→2 cores each receive an equal share of all seven inputs.
static EXPANSION_7_TO_24: LazyLock<Vec<String>> =
    LazyLock::new(|| read_pattern(include_str!("../../../data/compact_7_to_24.txt")));

// Four 4→4 input mixers each feed one belt to every 4→6 output bank.
static LOW_COST_16_TO_24: LazyLock<Vec<String>> =
    LazyLock::new(|| read_pattern(include_str!("../../../data/low_cost_16_to_24.txt")));
static EXPANSION_16_TO_24: LazyLock<Vec<String>> =
    LazyLock::new(|| read_pattern(include_str!("../../../data/compact_16_to_24.txt")));

// Two mirrored Factorio-SAT 8→3 cores feed three shared outlet splitters.
static REDUCTION_16_TO_6: LazyLock<Vec<String>> =
    LazyLock::new(|| read_pattern(include_str!("../../../data/compact_16_to_6.txt")));

// Route one outlet from each final splitter of the 24→32 core to the edge.
static REDUCTION: LazyLock<Vec<String>> =
    LazyLock::new(|| read_pattern(include_str!("../../../data/compact_24_to_16.txt")));

// Four 6×6 balancers feed six 4×4 balancers through a ten-column shuffle.
static SQUARE: LazyLock<Vec<String>> =
    LazyLock::new(|| read_pattern(include_str!("../../../data/compact_24_to_24.txt")));

// Derived from the supplied 32_32_balancer (32x25) blueprint by dropping
// eight inputs, their unreachable tracks, and both straight-belt collars.
static EXPANSION: LazyLock<Vec<String>> =
    LazyLock::new(|| read_pattern(include_str!("../../../data/compact_24_to_32.txt")));

fn read_pattern(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

pub(in crate::balancer_layout) fn core_4_to_4() -> Layout {
    compact_layout(&SQUARE_4_TO_4)
}

pub(super) fn generate(
    inputs: usize,
    outputs: usize,
    output_gap: usize,
    use_compact: bool,
) -> Option<Layout> {
    if !use_compact {
        return (inputs == 16 && outputs == 24).then(|| compact_layout(&*LOW_COST_16_TO_24));
    }
    let pattern = match (inputs, outputs, output_gap) {
        (7, 24, _) => &*EXPANSION_7_TO_24,
        (16, 24, _) => &*EXPANSION_16_TO_24,
        (16, 6, _) => &*REDUCTION_16_TO_6,
        (24, 16, 0) => &*REDUCTION,
        (24, 16 | 32, _) => &*EXPANSION,
        (24, 24, _) => &*SQUARE,
        _ => return None,
    };
    let mut layout = compact_layout(pattern);
    if outputs == 16 && output_gap > 0 {
        // Each final splitter supplies one output at a native pitch of two.
        layout.output_rows = layout.output_rows.into_iter().step_by(2).collect();
        if output_gap > 1 {
            // Keep the unused splitter outlets clear of the fan-out turns.
            for &y in &layout.output_rows {
                push_belt(&mut layout.parts, layout.width, y, EAST);
            }
            layout.width += 1;
        }
    }
    Some(layout)
}
