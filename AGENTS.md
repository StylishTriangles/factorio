## Balancer acceptance criteria

An M→N design must pass both flow checks with all outputs open.

- With all inputs saturated, sustain min(M, N) full belts of throughput, shared equally across the N outputs.
- Feed each input in isolation and verify that every output receives 1/N of that input’s steady-state flow.

Compare finished blueprints for the same M, N and port settings. Include all entry and exit routing in the cost and footprint. Use these categories in priority order.

1. **Lowest cost** (default). Count 10 per belt, 30 per splitter and 35 per underground pair. Break cost ties by lower area, then prefer inline.
2. **Lowest area**. Minimize the bounding rectangle in tiles (columns × rows), including empty tiles inside it. Break area ties by lower cost, then prefer inline.
3. **Inline**. The blueprint must be exactly max(M, N) rows tall, plus 1 row for each empty gap between groups of six belts on a station-adapter side (i.e. max of each side’s port span). Among qualifying designs, prefer lower cost, then lower area.

Accept a new design when it fills an empty category or strictly improves its incumbent under that category’s ranking. In the PR, show the flow results, weighted cost and footprint, and update every category the design wins. Keep the incumbent on an exact tie.
