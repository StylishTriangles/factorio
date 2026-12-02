#!/usr/bin/env python3
"""
Exact rational & max-flow verification suite for:
  "Throughput-Unlimited Composition of General M -> N Belt Balancers"

Zero external dependencies (Python 3 standard library only: fractions, collections, itertools).
Verifies:
  1. Theorem 3.2 (Main TU Theorem) & Lemma 3.1 (Cut Lower Bound) on representative
     acyclic and cyclic (loopback) compositions for M > N, M = N, and M < N.
  2. Counterexample 1 (Example 4.1): Wrong side fails (4->2 o 2x2 and 2x2 o 2->4).
  3. Counterexample 2 (Example 4.2): Output balance + full-load max-flow without Property (U)
     fails (8x8 butterfly o input-unbalanced 8->4 has max-flow 3 < 4).
  4. Theorem 5.3 (Counterexample 3): Exact rational separation between capacitated max-flow TU
     and Factorio equal-split backpressure steady-state TU (4x4 butterfly o B* achieves
     max-flow 3 yet exact Factorio steady-state throughput 45/16 = 2.8125 < 3).
"""

from collections import deque
from fractions import Fraction
import itertools


# ---------------------------------------------------------------------------
# Exact Dinic Max-Flow (integer / rational capacities)
# ---------------------------------------------------------------------------

def dinic_max_flow(num_nodes, edges, src, snk):
    """Exact Dinic max-flow on directed edges (u, v, cap) with Fraction or int caps."""
    adj = [[] for _ in range(num_nodes)]

    def add_edge(u, v, cap):
        adj[u].append([v, cap, len(adj[v])])
        adj[v].append([u, 0, len(adj[u]) - 1])

    for u, v, cap in edges:
        add_edge(u, v, cap)

    flow = 0
    while True:
        level = [-1] * num_nodes
        level[src] = 0
        q = deque([src])
        while q:
            u = q.popleft()
            for v, cap, _ in adj[u]:
                if cap > 0 and level[v] < 0:
                    level[v] = level[u] + 1
                    q.append(v)
        if level[snk] < 0:
            break
        ptr = [0] * num_nodes

        def dfs(u, pushed):
            if u == snk or pushed == 0:
                return pushed
            while ptr[u] < len(adj[u]):
                edge = adj[u][ptr[u]]
                v, cap, rev = edge
                if cap > 0 and level[v] == level[u] + 1:
                    tr = dfs(v, pushed if pushed < cap else cap)
                    if tr > 0:
                        edge[1] -= tr
                        adj[v][rev][1] += tr
                        return tr
                ptr[u] += 1
            return 0

        while True:
            pushed = dfs(src, Fraction(10**9))
            if pushed == 0:
                break
            flow += pushed
    return flow


def splitter_net_max_flow(in_edges, out_edges, splitters, active_in, active_out):
    """
    Model a splitter network as a unit-capacity edge flow network:
      - Each belt edge e is a directed edge (tail[e], head[e]) of capacity 1.
      - Each splitter k is a vertex k.
      - Each external input i starts at source vertex s_i -> head[in_edges[i]] (cap 1).
      - Each external output j ends at tail[out_edges[j]] -> sink vertex t_j (cap 1).
    """
    num_sp = len(splitters)
    M = len(in_edges)
    N = len(out_edges)
    src = num_sp + M + N
    snk = src + 1

    edge_tail = {}
    edge_head = {}
    for idx, (ins, outs) in enumerate(splitters):
        for e in ins:
            edge_head[e] = idx
        for e in outs:
            edge_tail[e] = idx
    for i, e in enumerate(in_edges):
        edge_tail[e] = num_sp + i
    for j, e in enumerate(out_edges):
        edge_head[e] = num_sp + M + j

    all_edges = set(in_edges) | set(out_edges)
    for ins, outs in splitters:
        all_edges.update(ins)
        all_edges.update(outs)

    flow_edges = []
    for e in all_edges:
        flow_edges.append((edge_tail[e], edge_head[e], 1))
    for i in range(M):
        if active_in & (1 << i):
            flow_edges.append((src, num_sp + i, 1))
    for j in range(N):
        if active_out & (1 << j):
            flow_edges.append((num_sp + M + j, snk, 1))

    return dinic_max_flow(snk + 1, flow_edges, src, snk)


# ---------------------------------------------------------------------------
# Exact Property (U) Verifier (supports DAGs and cyclic networks via Gauss)
# ---------------------------------------------------------------------------

def solve_linear_exact(A, b):
    """Solve A x = b over Q (Fraction) by Gaussian elimination with pivoting."""
    n = len(b)
    M = [list(row) + [b[i]] for i, row in enumerate(A)]
    for col in range(n):
        piv = next(r for r in range(col, n) if M[r][col] != 0)
        M[col], M[piv] = M[piv], M[col]
        div = M[col][col]
        M[col] = [val / div for val in M[col]]
        for r in range(n):
            if r != col and M[r][col] != 0:
                fac = M[r][col]
                M[r] = [M[r][c] - fac * M[col][c] for c in range(n + 1)]
    return [M[i][n] for i in range(n)]


def check_property_U(in_edges, out_edges, splitters):
    """
    Exactly solve the unsaturated linear equal-splitting system (I - P) f = e_i
    for every input i, verifying:
      (U1) every output receives exact 1/N from every single input;
      (U2) uniform full load rho = min(M, N)/M produces edge flow <= 1 everywhere.
    Returns (ok_U1, ok_U2, max_edge_flow, single_input_flows).
    """
    M, N = len(in_edges), len(out_edges)
    all_edges = sorted(
        set(in_edges) | set(out_edges) | {e for ins, outs in splitters for e in ins + outs}
    )
    idx_of = {e: k for k, e in enumerate(all_edges)}
    E = len(all_edges)

    # Build routing matrix P: P[out_idx][in_idx] = 1 / len(outs)
    A = [[Fraction(1 if r == c else 0) for c in range(E)] for r in range(E)]
    for ins, outs in splitters:
        w = Fraction(1, len(outs))
        for o in outs:
            ro = idx_of[o]
            for inp in ins:
                ci = idx_of[inp]
                A[ro][ci] -= w

    single_flows = []
    ok_U1 = True
    for i in range(M):
        b = [Fraction(0)] * E
        b[idx_of[in_edges[i]]] = Fraction(1)
        sol = solve_linear_exact(A, b)
        assert all(v >= 0 for v in sol), "Negative unsaturated flow!"
        for oe in out_edges:
            if sol[idx_of[oe]] != Fraction(1, N):
                ok_U1 = False
        single_flows.append(sol)

    rho = Fraction(min(M, N), M)
    unif = [rho * sum(single_flows[i][k] for i in range(M)) for k in range(E)]
    max_edge = max(unif)
    ok_U2 = max_edge <= Fraction(1)
    return ok_U1, ok_U2, max_edge, single_flows


# ---------------------------------------------------------------------------
# Exact Rational Factorio Steady-State Fixed-Point Verifier
# ---------------------------------------------------------------------------

def sim_factorio_exact(in_edges, out_edges, splitters, s_in, d_out, max_iters=200):
    """
    Compute exact Fraction steady-state (s, d, f = min(s, d)) of equations (4)-(5).
    Verifies flow conservation, output fairness, and input fairness at every splitter.
    """
    all_e = set(in_edges) | set(out_edges)
    for ins, outs in splitters:
        all_e.update(ins)
        all_e.update(outs)
    E = max(all_e) + 1
    s = [Fraction(0)] * E
    d = [Fraction(1)] * E
    for i, e in enumerate(in_edges):
        s[e] = Fraction(s_in[i])
    for j, e in enumerate(out_edges):
        d[e] = Fraction(d_out[j])

    converged = False
    for it in range(max_iters):
        s_old, d_old = list(s), list(d)
        for ins, outs in splitters:
            S_in = sum(s[e] for e in ins)
            if len(outs) == 1:
                s[outs[0]] = min(Fraction(1), S_in)
            else:
                e1, e2 = outs
                s[e1] = min(Fraction(1), max(S_in / 2, S_in - d[e2]))
                s[e2] = min(Fraction(1), max(S_in / 2, S_in - d[e1]))
        for ins, outs in reversed(splitters):
            D_out = sum(d[e] for e in outs)
            if len(ins) == 1:
                d[ins[0]] = min(Fraction(1), D_out)
            else:
                e1, e2 = ins
                d[e1] = min(Fraction(1), max(D_out / 2, D_out - s[e2]))
                d[e2] = min(Fraction(1), max(D_out / 2, D_out - s[e1]))
        if s == s_old and d == d_old:
            converged = True
            break

    assert converged, "Did not reach exact rational fixed point!"
    flows = [min(s[e], d[e]) for e in range(E)]

    # Verify exact Factorio splitter axioms at every splitter
    for ins, outs in splitters:
        in_f = sum(flows[e] for e in ins)
        out_f = sum(flows[e] for e in outs)
        S_v = sum(s[e] for e in ins)
        D_v = sum(d[e] for e in outs)
        assert in_f == out_f == min(S_v, D_v), f"Conservation/maximality failed at {ins}->{outs}"
        if len(outs) == 2:
            e1, e2 = outs
            if flows[e1] < flows[e2]:
                assert flows[e1] == d[e1], "Output fairness failed!"
            if flows[e2] < flows[e1]:
                assert flows[e2] == d[e2], "Output fairness failed!"
        if len(ins) == 2:
            e1, e2 = ins
            if flows[e1] < flows[e2]:
                assert flows[e1] == s[e1], "Input fairness failed!"
            if flows[e2] < flows[e1]:
                assert flows[e2] == s[e2], "Input fairness failed!"

    total = sum(flows[e] for e in out_edges)
    return total, flows, s, d


# ---------------------------------------------------------------------------
# Standard Network Constructors
# ---------------------------------------------------------------------------

def make_butterfly(k, start_edge=0):
    n = 1 << k
    in_e = list(range(start_edge, start_edge + n))
    cur = list(in_e)
    nxt = start_edge + n
    splitters = []
    for stage in range(k):
        stride = 1 << stage
        new_cur = [None] * n
        for base in range(0, n, 2 * stride):
            for off in range(stride):
                i, j = base + off, base + off + stride
                o1, o2 = nxt, nxt + 1
                nxt += 2
                splitters.append(([cur[i], cur[j]], [o1, o2]))
                new_cur[i], new_cur[j] = o1, o2
        cur = new_cur
    return in_e, cur, splitters, nxt


def compose(net1, net2, perm=None):
    in1, out1, sp1, _ = net1
    in2, out2, sp2, nxt2 = net2
    assert len(out1) == len(in2)
    if perm is None:
        perm = list(range(len(out1)))
    remap = {in2[i]: out1[perm[i]] for i in range(len(in2))}
    sp2_m = [([remap.get(e, e) for e in ins], [remap.get(e, e) for e in outs]) for ins, outs in sp2]
    out2_m = [remap.get(e, e) for e in out2]
    return in1, out2_m, sp1 + sp2_m, nxt2


def make_4to2_propU(start=0):
    s0, s1, s2, s3 = range(start, start + 4)
    u0, u1, o0, o1 = range(start + 4, start + 8)
    sp = [([s0, s1], [u0]), ([s2, s3], [u1]), ([u0, u1], [o0, o1])]
    return [s0, s1, s2, s3], [o0, o1], sp, start + 8


def make_2to4_propU(start=0):
    s0, s1 = start, start + 1
    u0, u1, o0, o1, o2, o3 = range(start + 2, start + 8)
    sp = [([s0, s1], [u0, u1]), ([u0], [o0, o1]), ([u1], [o2, o3])]
    return [s0, s1], [o0, o1, o2, o3], sp, start + 8


def make_3x3_loopback(start=0):
    in0, in1, in2, fb = range(start, start + 4)
    a0, a1, a2, a3 = range(start + 4, start + 8)
    o0, o1, o2 = range(start + 8, start + 11)
    sp = [
        ([in0, in1], [a0, a1]),
        ([in2, fb], [a2, a3]),
        ([a0, a2], [o0, o1]),
        ([a1, a3], [o2, fb]),
    ]
    return [in0, in1, in2], [o0, o1, o2], sp, start + 11


def make_3to2_propU(start=0):
    in0, in1, in2 = range(start, start + 3)
    a0, b0, a1, b1, a2, b2 = range(start + 3, start + 9)
    m0, m1, o0, o1 = range(start + 9, start + 13)
    sp = [
        ([in0], [a0, b0]),
        ([in1], [a1, b1]),
        ([in2], [a2, b2]),
        ([a0, a1], [m0]),
        ([m0, a2], [o0]),
        ([b0, b1], [m1]),
        ([m1, b2], [o1]),
    ]
    return [in0, in1, in2], [o0, o1], sp, start + 13


def make_B_star(start=0):
    """11-splitter 4x4 Property-(U) balancer B* of Theorem 5.3."""
    x0, x1, x2, x3 = range(start, start + 4)
    w0, w1, w2, w3 = range(start + 4, start + 8)
    e1, e2, p0, p1, q0, q1, r0, r1, v0, v1, o0, o1, o2, o3 = range(start + 8, start + 22)
    sp = [
        ([x0, x2], [w0, w2]),
        ([x1, x3], [w1, w3]),
        ([w0], [e1, e2]),
        ([e1, w1], [p0, p1]),
        ([w2], [q0, q1]),
        ([q0], [r0, r1]),
        ([w3], [v0, v1]),
        ([p0, r0], [o0]),
        ([p1, r1], [o1]),
        ([e2, v0], [o2]),
        ([q1, v1], [o3]),
    ]
    names = {
        x0: "x0", x1: "x1", x2: "x2", x3: "x3",
        w0: "w0", w1: "w1", w2: "w2", w3: "w3",
        e1: "e1", e2: "e2", p0: "p0", p1: "p1",
        q0: "q0", q1: "q1", r0: "r0", r1: "r1",
        v0: "v0", v1: "v1", o0: "o0", o1: "o1", o2: "o2", o3: "o3",
    }
    return ([x0, x1, x2, x3], [o0, o1, o2, o3], sp, start + 22), names


# ---------------------------------------------------------------------------
# Verification Checks
# ---------------------------------------------------------------------------

def verify_exhaustive_tu(name, net):
    in_e, out_e, sp, _ = net
    M, N = len(in_e), len(out_e)
    u1, u2, max_e, _ = check_property_U(in_e, out_e, sp)
    assert u1 and u2, f"{name} failed Property (U): U1={u1}, U2={u2}, max_edge={max_e}"
    for ai in range(1, 1 << M):
        for ao in range(1, 1 << N):
            exp = min(ai.bit_count(), ao.bit_count())
            got = splitter_net_max_flow(in_e, out_e, sp, ai, ao)
            assert got == exp, f"{name} failed TU at ai={bin(ai)}, ao={bin(ao)}: {got} != {exp}"
    print(f"[PASS] {name}: Property (U) holds (max_edge={max_e}); max-flow TU verified across all {(1<<M)-1}x{(1<<N)-1} subsets.")


def verify_counterexample_1():
    # Case M > N: (4->2) o (2x2) fails!
    B = make_4to2_propU(0)
    C = make_butterfly(1, B[3])
    BC = compose(B, C)
    u1, u2, max_e, _ = check_property_U(B[0], B[1], B[2])
    assert u1 and u2 and max_e == 1
    mf = splitter_net_max_flow(BC[0], BC[1], BC[2], 0b0011, 0b11)
    assert mf == 1, f"Expected max-flow 1, got {mf}"
    print(f"[PASS] Counterexample 1a (4->2 o 2x2): B has Prop (U), yet maxflow(S={{0,1}}, T={{0,1}}) = {mf} < 2.")

    # Dual Case N > M: (2x2) o (2->4) fails!
    A = make_butterfly(1, 0)
    B2 = make_2to4_propU(A[3])
    AB2 = compose(A, B2)
    u1, u2, max_e, _ = check_property_U(B2[0], B2[1], B2[2])
    assert u1 and u2 and max_e == 1
    mf2 = splitter_net_max_flow(AB2[0], AB2[1], AB2[2], 0b11, 0b0011)
    assert mf2 == 1, f"Expected max-flow 1, got {mf2}"
    print(f"[PASS] Counterexample 1b (2x2 o 2->4): B has Prop (U), yet maxflow(S={{0,1}}, T={{0,1}}) = {mf2} < 2.")


def verify_counterexample_2():
    # A = 8x8 butterfly (Stage 3 pairs (a_i, b_i) -> (2i, 2i+1))
    # Build A explicitly matching Example 4.2:
    # Stage 1: (0,1), (2,3), (4,5), (6,7)
    # Stage 2: (0,2), (1,3) -> a0..a3; (4,6), (5,7) -> b0..b3
    # Stage 3: (a0,b0)->(w0,w1), (a1,b1)->(w2,w3), (a2,b2)->(w4,w5), (a3,b3)->(w6,w7)
    s = list(range(8))
    t = list(range(8, 16))
    a = list(range(16, 20))
    b = list(range(20, 24))
    w = list(range(24, 32))
    spA = [
        ([s[0], s[1]], [t[0], t[1]]),
        ([s[2], s[3]], [t[2], t[3]]),
        ([s[4], s[5]], [t[4], t[5]]),
        ([s[6], s[7]], [t[6], t[7]]),
        ([t[0], t[2]], [a[0], a[1]]),
        ([t[1], t[3]], [a[2], a[3]]),
        ([t[4], t[6]], [b[0], b[1]]),
        ([t[5], t[7]], [b[2], b[3]]),
        ([a[0], b[0]], [w[0], w[1]]),
        ([a[1], b[1]], [w[2], w[3]]),
        ([a[2], b[2]], [w[4], w[5]]),
        ([a[3], b[3]], [w[6], w[7]]),
    ]
    A = (s, w, spA, 32)
    u1A, u2A, maxA, _ = check_property_U(A[0], A[1], A[2])
    assert u1A and u2A and maxA == 1

    # B (8->4): merge w0..w4 -> e_star, feed (e_star, w5, w6, w7) into 4x4 butterfly
    wb = list(range(32, 40))
    m0, m1, m2, e_star = 40, 41, 42, 43
    sp_merge = [
        ([wb[0], wb[1]], [m0]),
        ([m0, wb[2]], [m1]),
        ([m1, wb[3]], [m2]),
        ([m2, wb[4]], [e_star]),
    ]
    bf4 = make_butterfly(2, 44)
    remap4 = {bf4[0][0]: e_star, bf4[0][1]: wb[5], bf4[0][2]: wb[6], bf4[0][3]: wb[7]}
    sp_bf4 = [([remap4.get(e, e) for e in ins], [remap4.get(e, e) for e in outs]) for ins, outs in bf4[2]]
    outB = [remap4.get(e, e) for e in bf4[1]]
    B = (wb, outB, sp_merge + sp_bf4, bf4[3])

    # Check B passes (W1) full-load max-flow = 4 and (W2) single-input balance = 1/4,
    # while FAILING Property (U2) with max_edge = 5/2!
    u1B, u2B, maxB, _ = check_property_U(B[0], B[1], B[2])
    assert u1B is True and u2B is False and maxB == Fraction(5, 2)
    full_mf_B = splitter_net_max_flow(B[0], B[1], B[2], 0xFF, 0xF)
    assert full_mf_B == 4

    AB = compose(A, B)
    mf_AB = splitter_net_max_flow(AB[0], AB[1], AB[2], 0b00001111, 0b1111)
    assert mf_AB == 3, f"Expected max-flow 3, got {mf_AB}"
    print(
        f"[PASS] Counterexample 2a (8x8 o input-unbalanced 8->4): B passes (W1) maxflow={full_mf_B} & (W2) U1={u1B}, "
        f"violates (U2) with max_edge={maxB}; A o B has maxflow(S={{0..3}}, T={{0..3}}) = {mf_AB} < 4."
    )


def make_A_bad_8x8(start=0):
    """Square 8x8 balancer A_bad (Example 4.3) passing (W1)+(W2) yet violating Property (U2)."""
    bf_top = make_butterfly(2, start)
    bf_bot = make_butterfly(2, bf_top[3])
    e = bf_bot[3]
    sp = list(bf_top[2]) + list(bf_bot[2])
    a, b = bf_top[1], bf_bot[1]
    t, c, u, d = [], [], [], []
    for i in range(4):
        sp.append(([a[i]], [e, e + 1]))
        t.append(e)
        c.append(e + 1)
        e += 2
    for i in range(4):
        sp.append(([b[i]], [e, e + 1]))
        u.append(e)
        d.append(e + 1)
        e += 2
    # Balanced binary merger trees onto single crossing belts e_tb, e_bt
    m0, m1, e_tb = e, e + 1, e + 2
    e += 3
    sp += [([c[0], c[1]], [m0]), ([c[2], c[3]], [m1]), ([m0, m1], [e_tb])]
    n0, n1, e_bt = e, e + 1, e + 2
    e += 3
    sp += [([d[0], d[1]], [n0]), ([d[2], d[3]], [n1]), ([n0, n1], [e_bt])]
    # 1->4 split trees for e_bt -> q0..q3 and e_tb -> p0..p3
    q01, q23, q0, q1, q2, q3 = range(e, e + 6)
    e += 6
    sp += [([e_bt], [q01, q23]), ([q01], [q0, q1]), ([q23], [q2, q3])]
    p01, p23, p0, p1, p2, p3 = range(e, e + 6)
    e += 6
    sp += [([e_tb], [p01, p23]), ([p01], [p0, p1]), ([p23], [p2, p3])]
    q = [q0, q1, q2, q3]
    p = [p0, p1, p2, p3]
    outs = []
    for i in range(4):
        sp.append(([t[i], q[i]], [e]))
        outs.append(e)
        e += 1
    for i in range(4):
        sp.append(([u[i], p[i]], [e]))
        outs.append(e)
        e += 1
    return bf_top[0] + bf_bot[0], outs, sp, e


def verify_counterexample_2b():
    A = make_A_bad_8x8(0)
    u1, u2, max_e, _ = check_property_U(A[0], A[1], A[2])
    assert u1 is True and u2 is False and max_e == Fraction(2)
    # Passes (W1) under BOTH Dinic max-flow and exact Factorio steady-state!
    mf_full = splitter_net_max_flow(A[0], A[1], A[2], 0xFF, 0xFF)
    tot_full, fl_full, _, _ = sim_factorio_exact(A[0], A[1], A[2], [1] * 8, [1] * 8)
    assert mf_full == 8 and tot_full == Fraction(8)
    assert all(fl_full[o] == Fraction(1) for o in A[1])
    # Skewed output distribution (3/4, 3/4, 3/4, 3/4, 1/4, 1/4, 1/4, 1/4) on S={0,1,2,3}
    tot_half, fl_half, _, _ = sim_factorio_exact(A[0], A[1], A[2], [1, 1, 1, 1, 0, 0, 0, 0], [1] * 8)
    assert tot_half == Fraction(4)
    expected_skew = [Fraction(3, 4)] * 4 + [Fraction(1, 4)] * 4
    assert [fl_half[o] for o in A[1]] == expected_skew
    # Fails TU when prepended to textbook 8x8 butterfly bf8 (3 < 4) and to itself (2 < 4)
    B = make_butterfly(3, A[3])
    AB = compose(A, B)
    mf_AB = splitter_net_max_flow(AB[0], AB[1], AB[2], 0b00001111, 0b00110011)
    assert mf_AB == 3
    A2 = make_A_bad_8x8(A[3])
    AA = compose(A, A2)
    mf_AA = splitter_net_max_flow(AA[0], AA[1], AA[2], 0b00001111, 0b11110000)
    assert mf_AA == 2
    print(
        f"[PASS] Counterexample 2b (square 8x8 A_bad): passes (W1) Dinic={mf_full} & Factorio={tot_full} & (W2) U1={u1}, "
        f"violates (U2) with max_edge={max_e}; outputs (3/4^4, 1/4^4) on 4 inputs; "
        f"maxflow(A_bad o bf8)={mf_AB} < 4, maxflow(A_bad o A_bad)={mf_AA} < 4."
    )


def verify_counterexample_3():
    A = make_butterfly(2, 0)
    B_net, b_names = make_B_star(A[3])
    # Verify B* satisfies Property (U)
    u1, u2, max_e, _ = check_property_U(B_net[0], B_net[1], B_net[2])
    assert u1 and u2 and max_e == Fraction(1)

    AB = compose(A, B_net)
    # 1. Exhaustively verify A o B* IS max-flow TU!
    verify_exhaustive_tu("Theorem 5.3 (bf4 o B*)", AB)

    # 2. Verify exact Factorio steady-state for S={0,1,2}, T={0,2,3}
    tot, flows, s, d = sim_factorio_exact(AB[0], AB[1], AB[2], [1, 1, 1, 0], [1, 0, 1, 1])
    assert tot == Fraction(45, 16), f"Expected 45/16, got {tot}"
    print(f"[PASS] Counterexample 3 (bf4 o B*, S={{0,1,2}}, T={{o0,o2,o3}}): exact Factorio steady-state = {tot} = {float(tot):.4f} < 3.")

    # Print exact rational edge table for documentation cross-check
    # Note: make_butterfly(2) produces A[1] = [8, 10, 9, 11] = [x0, x1, x2, x3],
    # i.e. (a0, a2) -> (x0, x2) and (a1, a3) -> (x1, x3).
    a_names = {
        0: "s0", 1: "s1", 2: "s2", 3: "s3",
        4: "a0", 5: "a1", 6: "a2", 7: "a3",
        A[1][0]: "x0", A[1][1]: "x1", A[1][2]: "x2", A[1][3]: "x3",
    }
    remap = {B_net[0][i]: A[1][i] for i in range(4)}
    full_names = dict(a_names)
    for eid, nm in b_names.items():
        if eid not in remap:
            full_names[eid] = nm
    print("       Exact rational steady-state table (edge: s, d, f):")
    for eid in sorted(full_names):
        print(f"         {full_names[eid]:>3s}: s={str(s[eid]):>5s}, d={str(d[eid]):>5s}, f={str(flows[eid]):>5s}")


def main():
    print("=== Verifying Theorem 3.2 (Main TU Composition Theorem) ===")
    # M > N: 4x4 o (4->2), and cyclic 3x3 o (3->2)
    A4 = make_butterfly(2, 0)
    B42 = make_4to2_propU(A4[3])
    verify_exhaustive_tu("Case M>N: bf4 o (4->2)", compose(A4, B42))

    A3 = make_3x3_loopback(0)
    B32 = make_3to2_propU(A3[3])
    verify_exhaustive_tu("Case M>N (cyclic): 3x3_loopback o (3->2)", compose(A3, B32))

    # M = N: 4x4 o 4x4, and cyclic 3x3 o 3x3
    A4b = make_butterfly(2, 0)
    B4b = make_butterfly(2, A4b[3])
    verify_exhaustive_tu("Case M=N: bf4 o bf4", compose(A4b, B4b))

    A3b = make_3x3_loopback(0)
    B3b = make_3x3_loopback(A3b[3])
    verify_exhaustive_tu("Case M=N (cyclic): 3x3_loopback o 3x3_loopback", compose(A3b, B3b))

    # N > M: (2->4) o 4x4 (all 24 interface permutations!)
    for perm in itertools.permutations(range(4)):
        B24 = make_2to4_propU(0)
        C4 = make_butterfly(2, B24[3])
        BC = compose(B24, C4, list(perm))
        for ai in range(1, 4):
            for ao in range(1, 16):
                exp = min(ai.bit_count(), ao.bit_count())
                assert splitter_net_max_flow(BC[0], BC[1], BC[2], ai, ao) == exp
    print("[PASS] Case N>M: (2->4) o_pi bf4 verified max-flow TU across all 24 permutations and all 3x15 subsets.")

    print("\n=== Verifying Sharpness Counterexamples ===")
    verify_counterexample_1()
    verify_counterexample_2()
    verify_counterexample_2b()
    verify_counterexample_3()
    print("\nALL PROOFS AND COUNTEREXAMPLES VERIFIED EXACTLY.")


if __name__ == "__main__":
    main()
