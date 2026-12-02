# Factorio Balancer Proofs

This directory contains an academic LaTeX manuscript (with compiled PDF), a machine-checked Lean 4 formalization, and an exact rational verification suite for Factorio belt balancer compositions.

## Files

- [`throughput_unlimited_composition.pdf`](./throughput_unlimited_composition.pdf) — Compiled academic PDF.
- [`throughput_unlimited_composition.tex`](./throughput_unlimited_composition.tex) — LaTeX source with TikZ diagrams proving that composing any uniform-load balanced $M \to N$ balancer $B$ with:
  - an $M \times M$ balancer $A$ on its input side ($A \circ_\pi B$) when $M \ge N$, or
  - an $N \times N$ balancer $C$ on its output side ($B \circ_\pi C$) when $N \ge M$

  yields a (fractionally) throughput-unlimited $M \to N$ balancer in the capacitated network flow model, for any interface wiring permutation $\pi$ and any acyclic or cyclic (loopback) topology. Also proves why the repository's initial two-check assumptions (single-input $1/N$ split + full-load throughput $\min(M, N)$) were insufficient—with counterexamples on both the rectangular $M \to N$ stage ($8 \to 4$) and the square $M \times M$ attachment stage ($A_{\mathrm{bad}}$, $8 \times 8$)—and why Property (U) (now adopted in `AGENTS.md`) closes both loopholes without forcing individual balancers to be TU, alongside the wrong-side counterexample and the exact rational $45/16 < 3$ separation under physical Factorio backpressure semantics.
- [`lean/BalancerProofs.lean`](./lean/BalancerProofs.lean) — Zero-dependency, `sorry`-free Lean 4 formalization verifying the cut-flow identity on arbitrary/cyclic graphs, Lemma 3.1, Theorem 3.3 (both $M \ge N$ and $N \ge M$), Theorem 3.4 (fractional TU), Theorem 5.1 (Factorio splitter operator monotonicity), and Theorem 5.4 (exact $45/16 < 3$ steady-state fixed point).
- [`verify_proofs.py`](./verify_proofs.py) — Zero-dependency Python 3 script using exact rational (`fractions.Fraction`) arithmetic and Dinic max-flow to verify every theorem instance and counterexample.

## Why the Square Balancer Must Go on the Larger Side

Attaching a $\min(M, N) \times \min(M, N)$ balancer to the *smaller* side of a Property-(U) balancer does **not** guarantee throughput-unlimitedness (Example 4.1 in the PDF):

![In-game 4->2 balancer bottlenecked on the bottom-left splitter](./4x2_plus_2x2_counterexample.png)

*Adding another splitter (or any $2 \times 2$ balancer) to the output won't turn the output into 2 fully saturated belts—the upstream bottlenecked splitter already limits those two active input belts to 1 belt of throughput before items ever reach the output.*

## Building & Verifying

### 1. Machine-checked Lean 4 proof
```sh
cd lean && lake build
```

### 2. Exact rational Python verification suite
```sh
python3 verify_proofs.py
```

### 3. Recompile the academic PDF
```sh
tectonic throughput_unlimited_composition.tex
```
