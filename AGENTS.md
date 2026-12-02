## Balancer acceptance criteria

An M→N design must pass both flow checks with all outputs open.

- Feed each input in isolation and verify that every output receives 1/N of that input’s steady-state flow.
- Under uniform load of min(M, N)/M per input, the superposition of those single-input flows must sustain min(M, N) full belts (shared equally across the N outputs) without exceeding 1 full belt on any internal belt or splitter port.

Compare finished blueprints for the same M, N and port settings. Include all entry and exit routing in the cost and footprint. Use these categories in priority order.

1. **Lowest cost** (default). Count 10 per belt, 30 per splitter and 35 per underground pair. Break cost ties by lower area, then prefer inline.
2. **Lowest area**. Minimize the bounding rectangle in tiles (columns × rows), including empty tiles inside it. Break area ties by lower cost, then prefer inline.
3. **Inline**. The blueprint must be exactly max(M, N) rows tall, plus 1 row for each empty gap between groups of six belts on a station-adapter side (i.e. max of each side’s port span). Among qualifying designs, prefer lower cost, then lower area.

Accept a new design when it fills an empty category or strictly improves its incumbent under that category’s ranking. In the PR, show the flow results, weighted cost and footprint, and update every category the design wins. Keep the incumbent on an exact tie.
