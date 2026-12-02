/-
  Machine-checked Lean 4 formalization of:
    "Throughput-Unlimited Composition of General M -> N Belt Balancers"

  Zero external dependencies (Lean 4 core only) and zero `sorry`s.

  Formalized results:
    1. `sum_netIn_eq_cut_flow`           -- Cut-flow conservation for arbitrary (possibly cyclic) graphs
    2. `unified_weighted_cut_bound`      -- Lemma 3.1 (weighted cut bound for Property-(U) balancers)
    3. `unified_cut_bound`               -- Lemma 3.1 (unweighted cut bound: |I ∩ U| * |O ∩ Ū| / max(a,b))
    4. `tu_series_composition_M_ge_N`    -- Theorem 3.2, Case 1: (M×M) ∘_π (M→N) when M ≥ N
    5. `tu_series_composition_N_ge_M`    -- Theorem 3.2, Case 2: (M→N) ∘_π (N×N) when N ≥ M
    6. `fractional_tu_series_composition`-- Theorem 3.4 (arbitrary fractional supplies x ∈ [0,1]^M, demands y ∈ [0,1]^N)
    7. `factorio_supply_monotone` /
       `factorio_demand_monotone`        -- Theorem 5.1 (monotonicity of Factorio splitter operator)
    8. `counterexample3_exact_steady_state` -- Theorem 5.3 (exact rational 45/16 < 3 steady-state for bf4 ∘ B*)
-/

namespace BalancerProofs

-- ============================================================================
-- Section 1: Auxiliary Rational and Finite-Sum Lemmas
-- ============================================================================

/-- Sum of a rational-valued function over `Fin n`. -/
def finSum {n : Nat} (f : Fin n → Rat) : Rat :=
  (List.finRange n).foldr (fun i acc => f i + acc) 0

/-- Sum of a rational-valued function over a list. -/
def listRatSum {α : Type} (l : List α) (f : α → Rat) : Rat :=
  l.foldr (fun x acc => f x + acc) 0

theorem listRatSum_nil {α : Type} (f : α → Rat) :
    listRatSum [] f = 0 := rfl

theorem listRatSum_cons {α : Type} (x : α) (xs : List α) (f : α → Rat) :
    listRatSum (x :: xs) f = f x + listRatSum xs f := rfl

theorem listRatSum_append {α : Type} (l₁ l₂ : List α) (f : α → Rat) :
    listRatSum (l₁ ++ l₂) f = listRatSum l₁ f + listRatSum l₂ f := by
  induction l₁ with
  | nil => simp only [List.nil_append, listRatSum_nil]; grind
  | cons x xs ih =>
    simp only [List.cons_append, listRatSum_cons, ih]
    grind

theorem listRatSum_zero {α : Type} (l : List α) :
    listRatSum l (fun _ => 0) = 0 := by
  induction l with
  | nil => rfl
  | cons _ xs ih =>
    simp only [listRatSum_cons, ih]
    grind

theorem listRatSum_add {α : Type} (l : List α) (f g : α → Rat) :
    listRatSum l (fun x => f x + g x) = listRatSum l f + listRatSum l g := by
  induction l with
  | nil => simp only [listRatSum_nil]; grind
  | cons x xs ih =>
    simp only [listRatSum_cons, ih]
    grind

theorem listRatSum_sub {α : Type} (l : List α) (f g : α → Rat) :
    listRatSum l (fun x => f x - g x) = listRatSum l f - listRatSum l g := by
  induction l with
  | nil => simp only [listRatSum_nil]; grind
  | cons x xs ih =>
    simp only [listRatSum_cons, ih]
    grind

theorem listRatSum_mul_left {α : Type} (l : List α) (c : Rat) (f : α → Rat) :
    listRatSum l (fun x => c * f x) = c * listRatSum l f := by
  induction l with
  | nil => simp only [listRatSum_nil]; grind
  | cons x xs ih =>
    simp only [listRatSum_cons, ih]
    grind

theorem listRatSum_mul_right {α : Type} (l : List α) (f : α → Rat) (c : Rat) :
    listRatSum l (fun x => f x * c) = listRatSum l f * c := by
  induction l with
  | nil => simp only [listRatSum_nil]; grind
  | cons x xs ih =>
    simp only [listRatSum_cons, ih]
    grind

theorem listRatSum_le_listRatSum {α : Type} (l : List α) (f g : α → Rat)
    (h : ∀ x ∈ l, f x ≤ g x) :
    listRatSum l f ≤ listRatSum l g := by
  induction l with
  | nil => simp only [listRatSum_nil]; grind
  | cons x xs ih =>
    simp only [listRatSum_cons]
    have hx : f x ≤ g x := h x (by simp)
    have hxs : listRatSum xs f ≤ listRatSum xs g := ih (fun y hy => h y (by simp [hy]))
    grind

theorem listRatSum_nonneg {α : Type} (l : List α) (f : α → Rat)
    (h : ∀ x ∈ l, 0 ≤ f x) :
    0 ≤ listRatSum l f := by
  have := listRatSum_le_listRatSum l (fun _ => 0) f h
  rw [listRatSum_zero] at this
  exact this

theorem listRatSum_congr {α : Type} (l : List α) (f g : α → Rat)
    (h : ∀ x ∈ l, f x = g x) :
    listRatSum l f = listRatSum l g := by
  induction l with
  | nil => rfl
  | cons x xs ih =>
    simp only [listRatSum_cons]
    rw [h x (by simp), ih (fun y hy => h y (by simp [hy]))]

theorem listRatSum_comm {α β : Type} (l₁ : List α) (l₂ : List β) (f : α → β → Rat) :
    listRatSum l₁ (fun a => listRatSum l₂ (fun b => f a b)) =
    listRatSum l₂ (fun b => listRatSum l₁ (fun a => f a b)) := by
  induction l₁ with
  | nil =>
    simp only [listRatSum_nil]
    rw [listRatSum_zero]
  | cons x xs ih =>
    simp only [listRatSum_cons, ih]
    rw [← listRatSum_add]

theorem listRatSum_const {α : Type} (l : List α) (c : Rat) :
    listRatSum l (fun _ => c) = (l.length : Rat) * c := by
  induction l with
  | nil => simp only [listRatSum_nil, List.length_nil]; grind
  | cons _ xs ih =>
    simp only [listRatSum_cons, ih, List.length_cons]
    grind

theorem listRatSum_indicator_nodup {α : Type} [DecidableEq α]
    (l : List α) (hnodup : l.Nodup) (a : α) (ha : a ∈ l) (c : Rat) :
    listRatSum l (fun x => if x = a then c else 0) = c := by
  induction l with
  | nil => cases ha
  | cons x xs ih =>
    simp only [listRatSum_cons]
    have ⟨hnotmem, hnodup_xs⟩ := List.nodup_cons.mp hnodup
    by_cases hxa : x = a
    · subst hxa
      have hzero : listRatSum xs (fun y => if y = x then c else 0) = 0 := by
        rw [listRatSum_congr xs _ (fun _ => 0) (fun y hy => by
          have : y ≠ x := fun h => hnotmem (h ▸ hy)
          simp [this])]
        exact listRatSum_zero xs
      simp only [↓reduceIte, hzero]
      grind
    · have ha_xs : a ∈ xs := by
        rcases List.mem_cons.mp ha with rfl | h
        · exact absurd rfl hxa
        · exact h
      simp only [hxa, ↓reduceIte, ih hnodup_xs ha_xs]
      grind

theorem listRatSum_map {α β : Type} (l : List α) (g : α → β) (f : β → Rat) :
    listRatSum (l.map g) f = listRatSum l (fun x => f (g x)) := by
  induction l with
  | nil => rfl
  | cons x xs ih => simp [listRatSum_cons, ih]

theorem finSum_eq_listRatSum {n : Nat} (f : Fin n → Rat) :
    finSum f = listRatSum (List.finRange n) f := rfl

theorem finSum_add {n : Nat} (f g : Fin n → Rat) :
    finSum (fun i => f i + g i) = finSum f + finSum g :=
  listRatSum_add _ f g

theorem finSum_sub {n : Nat} (f g : Fin n → Rat) :
    finSum (fun i => f i - g i) = finSum f - finSum g :=
  listRatSum_sub _ f g

theorem finSum_mul_left {n : Nat} (c : Rat) (f : Fin n → Rat) :
    finSum (fun i => c * f i) = c * finSum f :=
  listRatSum_mul_left _ c f

theorem finSum_le {n : Nat} (f g : Fin n → Rat) (h : ∀ i, f i ≤ g i) :
    finSum f ≤ finSum g :=
  listRatSum_le_listRatSum _ f g (fun i _ => h i)

theorem finSum_nonneg {n : Nat} (f : Fin n → Rat) (h : ∀ i, 0 ≤ f i) :
    0 ≤ finSum f :=
  listRatSum_nonneg _ f (fun i _ => h i)

theorem finSum_congr {n : Nat} (f g : Fin n → Rat) (h : ∀ i, f i = g i) :
    finSum f = finSum g :=
  listRatSum_congr _ f g (fun i _ => h i)

theorem finSum_comm {m n : Nat} (f : Fin m → Fin n → Rat) :
    finSum (fun i => finSum (fun j => f i j)) =
    finSum (fun j => finSum (fun i => f i j)) :=
  listRatSum_comm _ _ f

theorem finSum_const {n : Nat} (c : Rat) :
    finSum (fun _ : Fin n => c) = (n : Rat) * c := by
  rw [finSum_eq_listRatSum, listRatSum_const, List.length_finRange]

theorem finSum_indicator {n : Nat} (a : Fin n) (c : Rat) :
    finSum (fun i : Fin n => if i = a then c else 0) = c :=
  listRatSum_indicator_nodup (List.finRange n) (List.nodup_finRange n) a (List.mem_finRange a) c

theorem finSum_indicator_symm {n : Nat} (a : Fin n) (c : Rat) :
    finSum (fun i : Fin n => if a = i then c else 0) = c := by
  rw [finSum_congr _ (fun i => if i = a then c else 0) (fun i => by
    by_cases h : i = a
    · subst h; simp
    · have h' : a ≠ i := Ne.symm h
      simp [h, h'])]
  exact finSum_indicator a c

/-- Reindexing `finSum` along any bijection `π : Fin n → Fin n`. -/
theorem finSum_bijection {n : Nat} (π πInv : Fin n → Fin n)
    (hL : ∀ i, πInv (π i) = i) (hR : ∀ j, π (πInv j) = j) (f : Fin n → Rat) :
    finSum (fun i => f (π i)) = finSum f := by
  have h1 : ∀ i : Fin n, f (π i) = finSum (fun j : Fin n => if π i = j then f j else 0) := by
    intro i
    symm
    have := finSum_indicator_symm (π i) (f (π i))
    rw [← this]
    exact finSum_congr _ _ (fun j => by by_cases h : π i = j <;> simp [h])
  rw [finSum_congr _ _ h1, finSum_comm]
  apply finSum_congr
  intro j
  have h2 : ∀ i : Fin n, (if π i = j then f j else 0) = (if i = πInv j then f j else 0) := by
    intro i
    by_cases h : π i = j
    · have hi : i = πInv j := by rw [← h, hL]
      simp only [hi, hR, ↓reduceIte]
    · have hi : i ≠ πInv j := fun hEq => h (by rw [hEq, hR])
      simp only [h, hi, ↓reduceIte]
  rw [finSum_congr _ _ h2, finSum_indicator]

/-- Count of elements of `Fin n` satisfying a boolean predicate, cast to `Rat`. -/
def finCount {n : Nat} (p : Fin n → Bool) : Rat :=
  finSum (fun i => if p i then 1 else 0)

theorem finCount_nonneg {n : Nat} (p : Fin n → Bool) : 0 ≤ finCount p :=
  finSum_nonneg _ (fun i => by cases p i <;> grind)

theorem finCount_le_n {n : Nat} (p : Fin n → Bool) : finCount p ≤ (n : Rat) := by
  unfold finCount
  have h := finSum_le (fun i => if p i then (1 : Rat) else 0) (fun _ => 1)
    (fun i => by cases p i <;> grind)
  rw [finSum_const] at h
  grind

theorem finCount_complement {n : Nat} (p : Fin n → Bool) :
    finCount p + finCount (fun i => !p i) = (n : Rat) := by
  unfold finCount
  rw [← finSum_add]
  have h := finSum_congr (fun i : Fin n => (if p i then (1 : Rat) else 0) + (if !p i then 1 else 0))
    (fun _ => 1) (fun i => by cases p i <;> grind)
  rw [h, finSum_const]
  grind

/-- Helper: inverse of a positive rational is non-negative. -/
theorem rat_inv_nonneg_of_pos {c : Rat} (hc : 0 < c) : 0 ≤ c⁻¹ := by
  by_cases h : 0 ≤ c⁻¹
  · exact h
  · have hlt : c⁻¹ ≤ 0 := by grind
    have hmul : c * c⁻¹ ≤ c * 0 := Rat.mul_le_mul_of_nonneg_left hlt (by grind)
    have hcancel : c * c⁻¹ = 1 := Rat.mul_inv_cancel c (by grind)
    grind

/-- Helper: dividing both sides of `x ≤ y` by a positive rational `c > 0`. -/
theorem rat_div_le_div_of_pos {x y c : Rat} (hxy : x ≤ y) (hc : 0 < c) :
    x / c ≤ y / c := by
  rw [Rat.div_def, Rat.div_def]
  exact Rat.mul_le_mul_of_nonneg_right hxy (rat_inv_nonneg_of_pos hc)

/-- Helper: `(x * y)⁻¹ = x⁻¹ * y⁻¹` for nonzero rationals `x, y`. -/
theorem rat_mul_inv_eq {x y : Rat} (hx : x ≠ 0) (hy : y ≠ 0) :
    (x * y)⁻¹ = x⁻¹ * y⁻¹ := by
  have hxy : x * y ≠ 0 := by
    intro h
    rcases Rat.mul_eq_zero.mp h with h1 | h2
    · exact hx h1
    · exact hy h2
  have h1 : (x * y) * (x * y)⁻¹ = 1 := Rat.mul_inv_cancel _ hxy
  have h2 : (x * y) * (x⁻¹ * y⁻¹) = 1 := by
    calc (x * y) * (x⁻¹ * y⁻¹) = (x * x⁻¹) * (y * y⁻¹) := by grind
      _ = 1 * 1 := by rw [Rat.mul_inv_cancel _ hx, Rat.mul_inv_cancel _ hy]
      _ = 1 := by grind
  have h3 : (x * y) * ((x * y)⁻¹ - x⁻¹ * y⁻¹) = 0 := by grind
  rcases Rat.mul_eq_zero.mp h3 with h4 | h5
  · exact absurd h4 hxy
  · grind

/-- Basic rational identity: `(min a b / a) * (1 / b) = 1 / max a b` for `a, b > 0`. -/
theorem rat_min_div_prod (a b : Nat) (ha : 0 < a) (hb : 0 < b) :
    (((Nat.min a b : Nat) : Rat) / (a : Rat)) * (1 / (b : Rat)) =
    1 / ((Nat.max a b : Nat) : Rat) := by
  have hnat : Nat.min a b * Nat.max a b = a * b := by
    by_cases h : a ≤ b
    · simp only [Nat.min_eq_left h, Nat.max_eq_right h]
    · have h' : b ≤ a := by omega
      simp only [Nat.min_eq_right h', Nat.max_eq_left h', Nat.mul_comm]
  have ha_pos : (0 : Rat) < (a : Rat) := Rat.natCast_lt_natCast.mpr ha
  have hb_pos : (0 : Rat) < (b : Rat) := Rat.natCast_lt_natCast.mpr hb
  have ha0 : (a : Rat) ≠ 0 := by grind
  have hb0 : (b : Rat) ≠ 0 := by grind
  have hmin_pos_nat : 0 < Nat.min a b := by
    by_cases h : a ≤ b
    · simp only [Nat.min_eq_left h]; exact ha
    · have h' : b ≤ a := by omega
      simp only [Nat.min_eq_right h']; exact hb
  have hmax_pos_nat : 0 < Nat.max a b := by
    by_cases h : a ≤ b
    · simp only [Nat.max_eq_right h]; exact hb
    · have h' : b ≤ a := by omega
      simp only [Nat.max_eq_left h']; exact ha
  have hmin_pos : (0 : Rat) < ((Nat.min a b : Nat) : Rat) := Rat.natCast_lt_natCast.mpr hmin_pos_nat
  have hmax_pos : (0 : Rat) < ((Nat.max a b : Nat) : Rat) := Rat.natCast_lt_natCast.mpr hmax_pos_nat
  have hmin0 : ((Nat.min a b : Nat) : Rat) ≠ 0 := by grind
  have hmax0 : ((Nat.max a b : Nat) : Rat) ≠ 0 := by grind
  have hrat : ((Nat.min a b : Nat) : Rat) * ((Nat.max a b : Nat) : Rat) = (a : Rat) * (b : Rat) := by
    have : ((Nat.min a b * Nat.max a b : Nat) : Rat) = ((a * b : Nat) : Rat) := congrArg Nat.cast hnat
    simpa [Rat.natCast_mul] using this
  have hinv_eq : ((a : Rat) * (b : Rat))⁻¹ = ((Nat.min a b : Nat) : Rat)⁻¹ * ((Nat.max a b : Nat) : Rat)⁻¹ := by
    rw [← hrat, rat_mul_inv_eq hmin0 hmax0]
  have hinv_ab : (a : Rat)⁻¹ * (b : Rat)⁻¹ = ((a : Rat) * (b : Rat))⁻¹ :=
    (rat_mul_inv_eq ha0 hb0).symm
  rw [Rat.div_def, Rat.div_def, Rat.div_def]
  calc
    (((Nat.min a b : Nat) : Rat) * (a : Rat)⁻¹) * (1 * (b : Rat)⁻¹)
        = ((Nat.min a b : Nat) : Rat) * ((a : Rat)⁻¹ * (b : Rat)⁻¹) := by grind
    _ = ((Nat.min a b : Nat) : Rat) * (((Nat.min a b : Nat) : Rat)⁻¹ * ((Nat.max a b : Nat) : Rat)⁻¹) := by
        rw [hinv_ab, hinv_eq]
    _ = (((Nat.min a b : Nat) : Rat) * ((Nat.min a b : Nat) : Rat)⁻¹) * ((Nat.max a b : Nat) : Rat)⁻¹ := by grind
    _ = 1 * ((Nat.max a b : Nat) : Rat)⁻¹ := by rw [Rat.mul_inv_cancel _ hmin0]

-- ============================================================================
-- Section 2: Directed Unit-Capacity Flow Networks and Property (U)
-- ============================================================================

/-- A directed unit-capacity flow network with `a` input ports and `b` output ports.
    Arbitrary internal topology (including cycles / feedback loops and parallel edges) is allowed. -/
structure FlowNet (a b : Nat) where
  numVerts : Nat
  edges : List (Fin numVerts × Fin numVerts)
  inPort : Fin a → Fin numVerts
  outPort : Fin b → Fin numVerts
  inPort_inj : ∀ i₁ i₂, inPort i₁ = inPort i₂ → i₁ = i₂
  outPort_inj : ∀ j₁ j₂, outPort j₁ = outPort j₂ → j₁ = j₂
  ports_disjoint : ∀ i j, inPort i ≠ outPort j

namespace FlowNet

variable {a b : Nat} (H : FlowNet a b)

/-- Edge flow indexed by position in `H.edges`. -/
abbrev EdgeFlow := Fin H.edges.length → Rat

/-- Edge list indexed by `Fin H.edges.length`. -/
def edgeAt (e : Fin H.edges.length) : Fin H.numVerts × Fin H.numVerts :=
  H.edges.get e

/-- Net inflow `inFlow - outFlow` of flow `f` at vertex `v`. -/
def netIn (f : H.EdgeFlow) (v : Fin H.numVerts) : Rat :=
  finSum (fun e =>
    let uv := H.edgeAt e
    (if uv.2 = v then f e else 0) - (if uv.1 = v then f e else 0))

/-- Capacity of cut `(U, Ū)` defined by `inU : Fin H.numVerts → Bool`
    (`U = {v | inU v = true}`, `Ū = {v | inU v = false}`). -/
def cutCap (inU : Fin H.numVerts → Bool) : Rat :=
  finSum (fun e =>
    let uv := H.edgeAt e
    if inU uv.1 = true ∧ inU uv.2 = false then 1 else 0)

/-- Total forward flow of `f` crossing from `U` to `Ū`. -/
def fwdFlow (f : H.EdgeFlow) (inU : Fin H.numVerts → Bool) : Rat :=
  finSum (fun e =>
    let uv := H.edgeAt e
    if inU uv.1 = true ∧ inU uv.2 = false then f e else 0)

/-- Total backward flow of `f` crossing from `Ū` to `U`. -/
def bwdFlow (f : H.EdgeFlow) (inU : Fin H.numVerts → Bool) : Rat :=
  finSum (fun e =>
    let uv := H.edgeAt e
    if inU uv.1 = false ∧ inU uv.2 = true then f e else 0)

/-- Fundamental Cut-Flow Identity: summing `netIn f v` over `v ∈ Ū` equals
    forward flow across `(U, Ū)` minus backward flow across `(Ū, U)`.
    Holds for arbitrary (possibly cyclic) directed graphs. -/
theorem sum_netIn_eq_cut_flow (f : H.EdgeFlow) (inU : Fin H.numVerts → Bool) :
    finSum (fun v => if inU v = false then H.netIn f v else 0) =
    H.fwdFlow f inU - H.bwdFlow f inU := by
  unfold netIn fwdFlow bwdFlow
  rw [← finSum_sub]
  have hmove : ∀ v : Fin H.numVerts,
      (if inU v = false then
        finSum (fun e =>
          let uv := H.edgeAt e
          (if uv.2 = v then f e else 0) - (if uv.1 = v then f e else 0))
       else 0) =
      finSum (fun e =>
        let uv := H.edgeAt e
        (if inU v = false then (if uv.2 = v then f e else 0) else 0) -
        (if inU v = false then (if uv.1 = v then f e else 0) else 0)) := by
    intro v
    cases h : inU v
    · simp
    · simp only [Bool.true_eq_false, ↓reduceIte]
      symm
      rw [finSum_congr _ (fun _ => 0) (fun _ => by grind)]
      exact listRatSum_zero _
  rw [finSum_congr _ _ hmove, finSum_comm]
  apply finSum_congr
  intro e
  rw [finSum_sub]
  have hHead : finSum (fun v : Fin H.numVerts =>
      if inU v = false then (if (H.edgeAt e).2 = v then f e else 0) else 0) =
      (if inU (H.edgeAt e).2 = false then f e else 0) := by
    have heq : ∀ v : Fin H.numVerts,
        (if inU v = false then (if (H.edgeAt e).2 = v then f e else 0) else 0) =
        (if (H.edgeAt e).2 = v then (if inU (H.edgeAt e).2 = false then f e else 0) else 0) := by
      intro v
      by_cases hv : (H.edgeAt e).2 = v
      · subst hv; simp
      · simp [hv]
    rw [finSum_congr _ _ heq, finSum_indicator_symm]
  have hTail : finSum (fun v : Fin H.numVerts =>
      if inU v = false then (if (H.edgeAt e).1 = v then f e else 0) else 0) =
      (if inU (H.edgeAt e).1 = false then f e else 0) := by
    have heq : ∀ v : Fin H.numVerts,
        (if inU v = false then (if (H.edgeAt e).1 = v then f e else 0) else 0) =
        (if (H.edgeAt e).1 = v then (if inU (H.edgeAt e).1 = false then f e else 0) else 0) := by
      intro v
      by_cases hv : (H.edgeAt e).1 = v
      · subst hv; simp
      · simp [hv]
    rw [finSum_congr _ _ heq, finSum_indicator_symm]
  rw [hHead, hTail]
  cases h1 : inU (H.edgeAt e).1 <;> cases h2 : inU (H.edgeAt e).2 <;> simp <;> grind

/-- Linearity of `netIn` in a weighted combination of flows. -/
theorem netIn_linear_comb {m : Nat} (w : Fin m → Rat) (fs : Fin m → H.EdgeFlow)
    (v : Fin H.numVerts) :
    H.netIn (fun e => finSum (fun i => w i * fs i e)) v =
    finSum (fun i => w i * H.netIn (fs i) v) := by
  unfold netIn
  have hstep : ∀ e : Fin H.edges.length,
      (if (H.edgeAt e).2 = v then finSum (fun i => w i * fs i e) else 0) -
      (if (H.edgeAt e).1 = v then finSum (fun i => w i * fs i e) else 0) =
      finSum (fun i =>
        w i * ((if (H.edgeAt e).2 = v then fs i e else 0) -
               (if (H.edgeAt e).1 = v then fs i e else 0))) := by
    intro e
    by_cases h2 : (H.edgeAt e).2 = v <;> by_cases h1 : (H.edgeAt e).1 = v
    · simp only [h2, h1, ↓reduceIte]
      have hz : finSum (fun i => w i * (fs i e - fs i e)) = 0 := by
        rw [finSum_congr _ (fun _ => 0) (fun _ => by grind)]
        exact listRatSum_zero _
      rw [hz]; grind
    · simp only [h2, h1, ↓reduceIte]
      rw [finSum_congr (fun i => w i * (fs i e - 0)) (fun i => w i * fs i e) (fun _ => by grind)]
      grind
    · simp only [h2, h1, ↓reduceIte]
      have hneg : finSum (fun i => w i * (0 - fs i e)) = (-1) * finSum (fun i => w i * fs i e) := by
        rw [← finSum_mul_left]
        exact finSum_congr _ _ (fun _ => by grind)
      rw [hneg]; grind
    · simp only [h2, h1, ↓reduceIte]
      have hz : finSum (fun i => w i * ((0 : Rat) - 0)) = 0 := by
        rw [finSum_congr _ (fun _ => 0) (fun _ => by grind)]
        exact listRatSum_zero _
      rw [hz]; grind
  rw [finSum_congr _ _ hstep, finSum_comm]
  apply finSum_congr
  intro i
  rw [finSum_mul_left]

/-- Weak duality: if `0 ≤ g e ≤ 1` on every edge, then `sum_{v ∈ Ū} netIn g v ≤ cutCap inU`. -/
theorem cutCap_ge_sum_netIn (g : H.EdgeFlow) (inU : Fin H.numVerts → Bool)
    (hnonneg : ∀ e, 0 ≤ g e) (hle1 : ∀ e, g e ≤ 1) :
    finSum (fun v => if inU v = false then H.netIn g v else 0) ≤ H.cutCap inU := by
  rw [H.sum_netIn_eq_cut_flow g inU]
  have hbwd : 0 ≤ H.bwdFlow g inU :=
    finSum_nonneg _ (fun e => by
      by_cases h : inU (H.edgeAt e).1 = false ∧ inU (H.edgeAt e).2 = true
      · simp [h, hnonneg e]
      · simp [h])
  have hfwd : H.fwdFlow g inU ≤ H.cutCap inU :=
    finSum_le _ _ (fun e => by
      by_cases h : inU (H.edgeAt e).1 = true ∧ inU (H.edgeAt e).2 = false
      · simp [h, hle1 e]
      · simp [h])
  grind

end FlowNet

/-- Property (U): Uniform-Load Balance (Definition 2.7). -/
structure PropertyU {a b : Nat} (H : FlowNet a b) where
  ha : 0 < a
  hb : 0 < b
  flow : Fin a → H.EdgeFlow
  nonneg : ∀ i e, 0 ≤ flow i e
  netIn_in : ∀ i i', H.netIn (flow i) (H.inPort i') = if i' = i then -1 else 0
  netIn_out : ∀ i j, H.netIn (flow i) (H.outPort j) = 1 / (b : Rat)
  netIn_int : ∀ i v, (∀ i', v ≠ H.inPort i') → (∀ j, v ≠ H.outPort j) → H.netIn (flow i) v = 0
  unif_cap : ∀ e, (((Nat.min a b : Nat) : Rat) / (a : Rat)) * finSum (fun i => flow i e) ≤ 1

-- ============================================================================
-- Section 3: Lemma 3.1 (Unified Weighted Cut Lower Bound)
-- ============================================================================

/-- Lemma 3.1: For any `a → b` Property-(U) balancer `H`, any vertex partition `inU`,
    and any input weights `x : Fin a → [0, 1]`,
    `(∑_{i : inPort i ∈ U} x i) * |O ∩ Ū| / max(a, b) ≤ cutCap H inU`. -/
theorem unified_weighted_cut_bound {a b : Nat} (H : FlowNet a b) (hU : PropertyU H)
    (inU : Fin H.numVerts → Bool) (x : Fin a → Rat) (hx0 : ∀ i, 0 ≤ x i) (hx1 : ∀ i, x i ≤ 1) :
    (finSum (fun i => if inU (H.inPort i) = true then x i else 0) *
      finCount (fun j => !inU (H.outPort j))) / ((Nat.max a b : Nat) : Rat) ≤ H.cutCap inU := by
  let ρ : Rat := ((Nat.min a b : Nat) : Rat) / (a : Rat)
  have hρ_nonneg : 0 ≤ ρ := by
    change 0 ≤ ((Nat.min a b : Nat) : Rat) / (a : Rat)
    have hmin : (0 : Rat) ≤ ((Nat.min a b : Nat) : Rat) := Rat.natCast_le_natCast.mpr (Nat.zero_le _)
    have ha_pos : (0 : Rat) < (a : Rat) := Rat.natCast_lt_natCast.mpr hU.ha
    rw [Rat.div_def]
    exact Rat.mul_nonneg hmin (rat_inv_nonneg_of_pos ha_pos)
  let w : Fin a → Rat := fun i => ρ * (if inU (H.inPort i) = true then x i else 0)
  let g : H.EdgeFlow := fun e => finSum (fun i => w i * hU.flow i e)
  -- Step 1: 0 ≤ g e ≤ 1 on every edge e
  have hg0 : ∀ e, 0 ≤ g e := fun e =>
    finSum_nonneg _ (fun i => by
      have hw : 0 ≤ w i := by
        apply Rat.mul_nonneg hρ_nonneg
        cases inU (H.inPort i)
        · grind
        · exact hx0 i
      exact Rat.mul_nonneg hw (hU.nonneg i e))
  have hg1 : ∀ e, g e ≤ 1 := fun e => by
    have h1 : g e ≤ finSum (fun i => ρ * hU.flow i e) := by
      apply finSum_le
      intro i
      have hwx : w i ≤ ρ := by
        have hle : (if inU (H.inPort i) = true then x i else 0) ≤ 1 := by
          cases inU (H.inPort i)
          · grind
          · exact hx1 i
        have := Rat.mul_le_mul_of_nonneg_left hle hρ_nonneg
        simpa [w] using this
      exact Rat.mul_le_mul_of_nonneg_right hwx (hU.nonneg i e)
    rw [finSum_mul_left] at h1
    exact Rat.le_trans h1 (hU.unif_cap e)
  -- Step 2: Evaluate `netIn g v` for every vertex `v ∈ Ū`
  let X_U : Rat := finSum (fun i => if inU (H.inPort i) = true then x i else 0)
  have hnetIn_eval : ∀ v : Fin H.numVerts,
      (if inU v = false then H.netIn g v else 0) =
      finSum (fun j : Fin b =>
        if v = H.outPort j then
          (if inU (H.outPort j) = false then X_U / ((Nat.max a b : Nat) : Rat) else 0)
        else 0) := by
    intro v
    by_cases hvU : inU v = false
    · simp only [hvU, ↓reduceIte]
      rw [H.netIn_linear_comb w hU.flow v]
      by_cases hout : ∃ j : Fin b, v = H.outPort j
      · rcases hout with ⟨j₀, rfl⟩
        have hrhs : finSum (fun j : Fin b =>
            if H.outPort j₀ = H.outPort j then
              (if inU (H.outPort j) = false then X_U / ((Nat.max a b : Nat) : Rat) else 0)
            else 0) = X_U / ((Nat.max a b : Nat) : Rat) := by
          have heq : ∀ j : Fin b,
              (if H.outPort j₀ = H.outPort j then
                (if inU (H.outPort j) = false then X_U / ((Nat.max a b : Nat) : Rat) else 0)
               else 0) =
              (if j₀ = j then X_U / ((Nat.max a b : Nat) : Rat) else 0) := by
            intro j
            by_cases hjj : j₀ = j
            · subst hjj; simp [hvU]
            · have hne : H.outPort j₀ ≠ H.outPort j := fun h => hjj (H.outPort_inj _ _ h)
              simp [hjj, hne]
          rw [finSum_congr _ _ heq, finSum_indicator_symm]
        rw [hrhs]
        have hlhs : finSum (fun i => w i * H.netIn (hU.flow i) (H.outPort j₀)) =
            (ρ * (1 / (b : Rat))) * X_U := by
          rw [finSum_congr _ _ (fun i => by rw [hU.netIn_out i j₀])]
          have heq : ∀ i : Fin a,
              w i * (1 / (b : Rat)) =
              (ρ * (1 / (b : Rat))) * (if inU (H.inPort i) = true then x i else 0) := by
            intro i; simp only [w]; grind
          rw [finSum_congr _ _ heq, finSum_mul_left]
        rw [hlhs, rat_min_div_prod a b hU.ha hU.hb]
        grind
      · have hrhs : finSum (fun j : Fin b =>
            if v = H.outPort j then
              (if inU (H.outPort j) = false then X_U / ((Nat.max a b : Nat) : Rat) else 0)
            else 0) = 0 := by
          rw [finSum_congr _ (fun _ => 0) (fun j => by
            have hne : v ≠ H.outPort j := fun h => hout ⟨j, h⟩
            simp [hne])]
          exact listRatSum_zero _
        rw [hrhs]
        by_cases hin : ∃ i₀ : Fin a, v = H.inPort i₀
        · rcases hin with ⟨i₀, rfl⟩
          rw [finSum_congr _ (fun _ => 0) (fun i => by
            rw [hU.netIn_in i i₀]
            by_cases hii : i₀ = i
            · subst hii; simp [w, hvU]
            · simp [hii])]
          exact listRatSum_zero _
        · rw [finSum_congr _ (fun _ => 0) (fun i => by
            rw [hU.netIn_int i v (fun i' h => hin ⟨i', h⟩) (fun j h => hout ⟨j, h⟩)]
            simp)]
          exact listRatSum_zero _
    · simp only [hvU]
      symm
      rw [finSum_congr _ (fun _ => 0) (fun j => by
        by_cases hv : v = H.outPort j
        · subst hv; simp [hvU]
        · simp [hv])]
      exact listRatSum_zero _
  -- Step 3: Sum over all v ∈ V and swap sums to get `X_U * |O ∩ Ū| / max(a, b)`
  have hsum_eq :
      finSum (fun v => if inU v = false then H.netIn g v else 0) =
      (X_U * finCount (fun j => !inU (H.outPort j))) / ((Nat.max a b : Nat) : Rat) := by
    rw [finSum_congr _ _ hnetIn_eval, finSum_comm]
    have hinner : ∀ j : Fin b,
        finSum (fun v : Fin H.numVerts =>
          if v = H.outPort j then
            (if inU (H.outPort j) = false then X_U / ((Nat.max a b : Nat) : Rat) else 0)
          else 0) =
        (if !inU (H.outPort j) then (1 : Rat) else 0) * (X_U / ((Nat.max a b : Nat) : Rat)) := by
      intro j
      rw [finSum_indicator]
      cases inU (H.outPort j) <;> simp
    rw [finSum_congr _ _ hinner, finSum_eq_listRatSum, listRatSum_mul_right]
    unfold finCount
    rw [finSum_eq_listRatSum]
    grind
  rw [← hsum_eq]
  exact H.cutCap_ge_sum_netIn g inU hg0 hg1

/-- Unweighted Corollary of Lemma 3.1: `|I ∩ U| * |O ∩ Ū| / max(a, b) ≤ cutCap H inU`. -/
theorem unified_cut_bound {a b : Nat} (H : FlowNet a b) (hU : PropertyU H)
    (inU : Fin H.numVerts → Bool) :
    (finCount (fun i => inU (H.inPort i)) * finCount (fun j => !inU (H.outPort j))) /
      ((Nat.max a b : Nat) : Rat) ≤ H.cutCap inU := by
  simpa [finCount] using unified_weighted_cut_bound H hU inU (fun _ => 1)
    (fun _ => by grind) (fun _ => by grind)

-- ============================================================================
-- Section 4: Series Composition and Main TU Theorems (Theorems 3.2 & 3.4)
-- ============================================================================

/-- Embed `Fin n₁` into `Fin (n₁ + n₂)` on the left. -/
def inlFin {n₁ n₂ : Nat} (v : Fin n₁) : Fin (n₁ + n₂) :=
  ⟨v.val, Nat.lt_of_lt_of_le v.isLt (Nat.le_add_right n₁ n₂)⟩

/-- Embed `Fin n₂` into `Fin (n₁ + n₂)` on the right. -/
def inrFin {n₁ n₂ : Nat} (v : Fin n₂) : Fin (n₁ + n₂) :=
  ⟨n₁ + v.val, Nat.add_lt_add_left v.isLt n₁⟩

theorem inlFin_inj {n₁ n₂ : Nat} (u v : Fin n₁) (h : inlFin (n₂ := n₂) u = inlFin v) : u = v := by
  have hv : (inlFin (n₂ := n₂) u).val = (inlFin (n₂ := n₂) v).val := congrArg Fin.val h
  exact Fin.ext hv

theorem inrFin_inj {n₁ n₂ : Nat} (u v : Fin n₂) (h : inrFin (n₁ := n₁) u = inrFin v) : u = v := by
  have hv : n₁ + u.val = n₁ + v.val := congrArg Fin.val h
  exact Fin.ext (Nat.add_left_cancel hv)

theorem inlFin_ne_inrFin {n₁ n₂ : Nat} (u : Fin n₁) (v : Fin n₂) :
    inlFin (n₂ := n₂) u ≠ inrFin (n₁ := n₁) v := by
  intro h
  have hv : u.val = n₁ + v.val := congrArg Fin.val h
  omega

/-- Series composition `G₁ ∘_π G₂` connecting output `j` of `G₁` to input `π j` of `G₂`
    via `K` unit-capacity linking belts (for any bijection `π : Fin K → Fin K`). -/
def seriesCompose {M K N : Nat} (G₁ : FlowNet M K) (G₂ : FlowNet K N)
    (π : Fin K → Fin K) : FlowNet M N where
  numVerts := G₁.numVerts + G₂.numVerts
  edges :=
    (G₁.edges.map (fun e => (inlFin e.1, inlFin e.2))) ++
    (G₂.edges.map (fun e => (inrFin e.1, inrFin e.2))) ++
    ((List.finRange K).map (fun j => (inlFin (G₁.outPort j), inrFin (G₂.inPort (π j)))))
  inPort := fun i => inlFin (G₁.inPort i)
  outPort := fun j => inrFin (G₂.outPort j)
  inPort_inj := fun _ _ h => G₁.inPort_inj _ _ (inlFin_inj _ _ h)
  outPort_inj := fun _ _ h => G₂.outPort_inj _ _ (inrFin_inj _ _ h)
  ports_disjoint := fun _ _ => inlFin_ne_inrFin _ _

/-- Helper: summing `f (l.get e)` over `List.finRange l.length` equals `listRatSum l f`. -/
theorem listRatSum_finRange_get {α : Type} (l : List α) (f : α → Rat) :
    listRatSum (List.finRange l.length) (fun e => f (l.get e)) = listRatSum l f := by
  induction l with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.length_cons, List.finRange_succ, listRatSum_cons, List.get_eq_getElem,
      Fin.val_zero, List.getElem_cons_zero]
    rw [listRatSum_map]
    simp only [Fin.val_succ, List.getElem_cons_succ]
    have : listRatSum (List.finRange xs.length) (fun e => f xs[e.val]) =
           listRatSum (List.finRange xs.length) (fun e => f (xs.get e)) := rfl
    rw [this, ih]

/-- Helper: `cutCap` expressed directly as `listRatSum` over `H.edges`. -/
theorem cutCap_eq_listRatSum {a b : Nat} (H : FlowNet a b) (inU : Fin H.numVerts → Bool) :
    H.cutCap inU =
    listRatSum H.edges (fun uv => if inU uv.1 = true ∧ inU uv.2 = false then 1 else 0) := by
  unfold FlowNet.cutCap FlowNet.edgeAt
  rw [finSum_eq_listRatSum]
  exact listRatSum_finRange_get H.edges (fun uv => if inU uv.1 = true ∧ inU uv.2 = false then 1 else 0)

/-- Additive decomposition of `cutCap` across `G₁`, `G₂`, and the `K` interface linking belts. -/
theorem cutCap_seriesCompose {M K N : Nat} (G₁ : FlowNet M K) (G₂ : FlowNet K N)
    (π : Fin K → Fin K) (inU : Fin (seriesCompose G₁ G₂ π).numVerts → Bool) :
    (seriesCompose G₁ G₂ π).cutCap inU =
      G₁.cutCap (fun v => inU (inlFin v)) +
      G₂.cutCap (fun v => inU (inrFin v)) +
      finSum (fun j : Fin K =>
        if inU (inlFin (G₁.outPort j)) = true ∧ inU (inrFin (G₂.inPort (π j))) = false
        then 1 else 0) := by
  rw [cutCap_eq_listRatSum (seriesCompose G₁ G₂ π) inU,
      cutCap_eq_listRatSum G₁ (fun v => inU (inlFin v)),
      cutCap_eq_listRatSum G₂ (fun v => inU (inrFin v))]
  simp only [seriesCompose, listRatSum_append, listRatSum_map, finSum_eq_listRatSum]

/-- Unified Fractional TU Theorem (Theorem 3.4):
    Whenever `K = max M N`, `G₁ : FlowNet M K` and `G₂ : FlowNet K N` satisfy Property (U),
    and `π : Fin K → Fin K` is any bijection, then for ANY fractional supplies `x : Fin M → [0, 1]`
    and demands `y : Fin N → [0, 1]`, EVERY augmented `(s*, t*)`-cut of `G₁ ∘_π G₂` has capacity
    at least `min (∑ x) (∑ y)`. -/
theorem fractional_tu_series_composition {M K N : Nat}
    (hK : K = Nat.max M N)
    (G₁ : FlowNet M K) (G₂ : FlowNet K N)
    (hU₁ : PropertyU G₁) (hU₂ : PropertyU G₂)
    (π πInv : Fin K → Fin K) (hπL : ∀ j, πInv (π j) = j) (hπR : ∀ j, π (πInv j) = j)
    (x : Fin M → Rat) (hx0 : ∀ i, 0 ≤ x i) (hx1 : ∀ i, x i ≤ 1)
    (y : Fin N → Rat) (hy0 : ∀ j, 0 ≤ y j) (hy1 : ∀ j, y j ≤ 1)
    (inU : Fin (seriesCompose G₁ G₂ π).numVerts → Bool) :
    min (finSum x) (finSum y) ≤
      finSum (fun i => if inU ((seriesCompose G₁ G₂ π).inPort i) = false then x i else 0) +
      finSum (fun j => if inU ((seriesCompose G₁ G₂ π).outPort j) = true then y j else 0) +
      (seriesCompose G₁ G₂ π).cutCap inU := by
  let inU₁ : Fin G₁.numVerts → Bool := fun v => inU (inlFin v)
  let inU₂ : Fin G₂.numVerts → Bool := fun v => inU (inrFin v)
  have hK_pos : 0 < K := hU₁.hb
  have hK_rat_pos : (0 : Rat) < (K : Rat) := Rat.natCast_lt_natCast.mpr hK_pos
  have hM_le_K : M ≤ K := by rw [hK]; exact Nat.le_max_left M N
  have hN_le_K : N ≤ K := by rw [hK]; exact Nat.le_max_right M N
  have hmax₁ : Nat.max M K = K := Nat.max_eq_right hM_le_K
  have hmax₂ : Nat.max K N = K := Nat.max_eq_left hN_le_K
  -- Apply Lemma 3.1 to G₁ (weighted by x) and to G₂ (unweighted, then bounded by y ≤ 1)
  have hcut₁ := unified_weighted_cut_bound G₁ hU₁ inU₁ x hx0 hx1
  rw [hmax₁] at hcut₁
  have hcut₂ := unified_cut_bound G₂ hU₂ inU₂
  rw [hmax₂] at hcut₂
  -- Define X, X_U, Y, Y_V
  let X := finSum x
  let X_U := finSum (fun i => if inU₁ (G₁.inPort i) = true then x i else 0)
  let X_notU := finSum (fun i => if inU₁ (G₁.inPort i) = false then x i else 0)
  let Y := finSum y
  let Y_V := finSum (fun j => if inU₂ (G₂.outPort j) = false then y j else 0)
  let Y_notV := finSum (fun j => if inU₂ (G₂.outPort j) = true then y j else 0)
  have hX_split : X_U + X_notU = X := by
    simp only [X_U, X_notU, X, ← finSum_add]
    apply finSum_congr
    intro i; cases inU₁ (G₁.inPort i) <;> grind
  have hY_split : Y_V + Y_notV = Y := by
    simp only [Y_V, Y_notV, Y, ← finSum_add]
    apply finSum_congr
    intro j; cases inU₂ (G₂.outPort j) <;> grind
  have hX_le_K : X ≤ (K : Rat) := by
    have h1 : X ≤ (M : Rat) := by
      have := finSum_le x (fun _ => 1) hx1
      rw [finSum_const] at this
      grind
    have h2 : (M : Rat) ≤ (K : Rat) := Rat.natCast_le_natCast.mpr hM_le_K
    exact Rat.le_trans h1 h2
  -- Bound Y_V ≤ |O₂ ∩ Ū₂| since y_j ≤ 1
  have hYV_le_cnt : Y_V ≤ finCount (fun j => !inU₂ (G₂.outPort j)) := by
    apply finSum_le
    intro j
    cases h : inU₂ (G₂.outPort j)
    · simpa [h] using hy1 j
    · simp [h]
  -- Define interface counts A, B, C
  let A : Rat := finCount (fun j => !inU₁ (G₁.outPort j))
  let B : Rat := finCount (fun j => inU₂ (G₂.inPort (π j)))
  let C : Rat := finSum (fun j : Fin K =>
    if inU₁ (G₁.outPort j) = true ∧ inU₂ (G₂.inPort (π j)) = false then 1 else 0)
  -- Reindex `finCount (fun j => inU₂ (G₂.inPort j))` along bijection `π`
  have hB_eq : finCount (fun j => inU₂ (G₂.inPort j)) = B := by
    unfold finCount B
    symm
    exact finSum_bijection π πInv hπL hπR (fun j => if inU₂ (G₂.inPort j) then 1 else 0)
  have hA0 : 0 ≤ A := finCount_nonneg _
  have hB0 : 0 ≤ B := finCount_nonneg _
  have hC0 : 0 ≤ C := finSum_nonneg _ (fun j => by
    by_cases h : inU₁ (G₁.outPort j) = true ∧ inU₂ (G₂.inPort (π j)) = false
    · simp only [h]; grind
    · simp only [h]; grind)
  have hA_le_K : A ≤ (K : Rat) := finCount_le_n _
  have hB_le_K : B ≤ (K : Rat) := finCount_le_n _
  -- Key pointwise inequality: for every j ∈ Fin K, 1 ≤ a_j + b_j + c_j, so K ≤ A + B + C
  have hABC : (K : Rat) ≤ A + B + C := by
    have hpt : ∀ j : Fin K, (1 : Rat) ≤
        (if !inU₁ (G₁.outPort j) then 1 else 0) +
        (if inU₂ (G₂.inPort (π j)) then 1 else 0) +
        (if inU₁ (G₁.outPort j) = true ∧ inU₂ (G₂.inPort (π j)) = false then 1 else 0) := by
      intro j
      cases inU₁ (G₁.outPort j) <;> cases inU₂ (G₂.inPort (π j)) <;> grind
    have hsum := finSum_le (fun _ : Fin K => (1 : Rat)) _ hpt
    rw [finSum_const, finSum_add, finSum_add] at hsum
    have hK1 : (K : Rat) * 1 = (K : Rat) := by grind
    rw [hK1] at hsum
    exact hsum
  -- Lower-bound G₂ cut using Y_V ≤ |O₂ ∩ Ū₂|
  have hcut₂' : (B * Y_V) / (K : Rat) ≤ G₂.cutCap inU₂ := by
    rw [hB_eq] at hcut₂
    have hmul : B * Y_V ≤ B * finCount (fun j => !inU₂ (G₂.outPort j)) :=
      Rat.mul_le_mul_of_nonneg_left hYV_le_cnt hB0
    exact Rat.le_trans (rat_div_le_div_of_pos hmul hK_rat_pos) hcut₂
  -- Combine all four pieces algebraically
  let m : Rat := min X Y
  have hm_le_X : m ≤ X := by grind
  have hm_le_Y : m ≤ Y := by grind
  have hm_le_K : m ≤ (K : Rat) := Rat.le_trans hm_le_X hX_le_K
  have hK0 : (K : Rat) ≠ 0 := by grind
  have hX_term : (X * A) / (K : Rat) ≤ X_notU + (X_U * A) / (K : Rat) := by
    have h1 : 0 ≤ X_notU := finSum_nonneg _ (fun i => by cases inU₁ (G₁.inPort i) <;> simp [hx0 i])
    have h2 : X_notU * A ≤ X_notU * (K : Rat) := Rat.mul_le_mul_of_nonneg_left hA_le_K h1
    have h3 : (X_notU * A) / (K : Rat) ≤ (X_notU * (K : Rat)) / (K : Rat) :=
      rat_div_le_div_of_pos h2 hK_rat_pos
    have h4 : (X_notU * (K : Rat)) / (K : Rat) = X_notU := by
      rw [Rat.div_def, Rat.mul_assoc, Rat.mul_inv_cancel _ hK0, Rat.mul_one]
    have h5 : (X * A) / (K : Rat) = (X_notU * A) / (K : Rat) + (X_U * A) / (K : Rat) := by
      rw [← hX_split]; grind
    grind
  have hY_term : (B * Y) / (K : Rat) ≤ Y_notV + (B * Y_V) / (K : Rat) := by
    have h1 : 0 ≤ Y_notV := finSum_nonneg _ (fun j => by cases inU₂ (G₂.outPort j) <;> simp [hy0 j])
    have h2 : B * Y_notV ≤ (K : Rat) * Y_notV := Rat.mul_le_mul_of_nonneg_right hB_le_K h1
    have h3 : (B * Y_notV) / (K : Rat) ≤ ((K : Rat) * Y_notV) / (K : Rat) :=
      rat_div_le_div_of_pos h2 hK_rat_pos
    have h4 : ((K : Rat) * Y_notV) / (K : Rat) = Y_notV := by
      rw [Rat.div_def, Rat.mul_comm (K : Rat) Y_notV, Rat.mul_assoc, Rat.mul_inv_cancel _ hK0, Rat.mul_one]
    have h5 : (B * Y) / (K : Rat) = (B * Y_notV) / (K : Rat) + (B * Y_V) / (K : Rat) := by
      rw [← hY_split]; grind
    grind
  have hC_term : (m * C) / (K : Rat) ≤ C := by
    have h1 : m * C ≤ (K : Rat) * C := Rat.mul_le_mul_of_nonneg_right hm_le_K hC0
    have h2 : (m * C) / (K : Rat) ≤ ((K : Rat) * C) / (K : Rat) :=
      rat_div_le_div_of_pos h1 hK_rat_pos
    have h3 : ((K : Rat) * C) / (K : Rat) = C := by
      rw [Rat.div_def, Rat.mul_comm (K : Rat) C, Rat.mul_assoc, Rat.mul_inv_cancel _ hK0, Rat.mul_one]
    grind
  have hmA : (m * A) / (K : Rat) ≤ (X * A) / (K : Rat) :=
    rat_div_le_div_of_pos (Rat.mul_le_mul_of_nonneg_right hm_le_X hA0) hK_rat_pos
  have hmB : (m * B) / (K : Rat) ≤ (B * Y) / (K : Rat) := by
    have := Rat.mul_le_mul_of_nonneg_left hm_le_Y hB0
    have : m * B ≤ B * Y := by grind
    exact rat_div_le_div_of_pos this hK_rat_pos
  have hm_nonneg : 0 ≤ m := by
    have hX0 : 0 ≤ X := finSum_nonneg x (fun i => hx0 i)
    have hY0 : 0 ≤ Y := finSum_nonneg y (fun j => hy0 j)
    grind
  have hm_final : m ≤ (m * A) / (K : Rat) + (m * B) / (K : Rat) + (m * C) / (K : Rat) := by
    have h1 : m * (K : Rat) ≤ m * (A + B + C) := Rat.mul_le_mul_of_nonneg_left hABC hm_nonneg
    have h2 : (m * (K : Rat)) / (K : Rat) ≤ (m * (A + B + C)) / (K : Rat) :=
      rat_div_le_div_of_pos h1 hK_rat_pos
    have h3 : (m * (K : Rat)) / (K : Rat) = m := by
      rw [Rat.div_def, Rat.mul_assoc, Rat.mul_inv_cancel _ hK0, Rat.mul_one]
    have h4 : (m * (A + B + C)) / (K : Rat) =
        (m * A) / (K : Rat) + (m * B) / (K : Rat) + (m * C) / (K : Rat) := by grind
    grind
  -- Assemble the full chain
  rw [cutCap_seriesCompose]
  change m ≤ X_notU + Y_notV + (G₁.cutCap inU₁ + G₂.cutCap inU₂ + C)
  grind

/-- Main Theorem (Theorem 3.2), Case 1 (`M ≥ N`):
    Prepending ANY `M × M` Property-(U) balancer `A` to ANY `M → N` Property-(U) balancer `B`
    via ANY interface bijection `π` guarantees every `(S, T)`-cut has capacity `≥ min(|S|, |T|)`. -/
theorem tu_series_composition_M_ge_N {M N : Nat} (hMN : N ≤ M)
    (A : FlowNet M M) (B : FlowNet M N)
    (hUA : PropertyU A) (hUB : PropertyU B)
    (π πInv : Fin M → Fin M) (hπL : ∀ j, πInv (π j) = j) (hπR : ∀ j, π (πInv j) = j)
    (S : Fin M → Bool) (T : Fin N → Bool)
    (inU : Fin (seriesCompose A B π).numVerts → Bool)
    (hS : ∀ i, S i = true → inU ((seriesCompose A B π).inPort i) = true)
    (hT : ∀ j, T j = true → inU ((seriesCompose A B π).outPort j) = false) :
    min (finCount S) (finCount T) ≤ (seriesCompose A B π).cutCap inU := by
  let x : Fin M → Rat := fun i => if S i then 1 else 0
  let y : Fin N → Rat := fun j => if T j then 1 else 0
  have hK : M = Nat.max M N := (Nat.max_eq_left hMN).symm
  have hfrac := fractional_tu_series_composition (K := M) hK A B hUA hUB π πInv hπL hπR
    x (fun i => by cases S i <;> grind) (fun i => by cases S i <;> grind)
    y (fun j => by cases T j <;> grind) (fun j => by cases T j <;> grind) inU
  have hX0 : finSum (fun i => if inU ((seriesCompose A B π).inPort i) = false then x i else 0) = 0 := by
    rw [finSum_congr _ (fun _ => 0) (fun i => by
      cases hsi : S i
      · simp [x, hsi]
      · simp [x, hS i hsi])]
    exact listRatSum_zero _
  have hY0 : finSum (fun j => if inU ((seriesCompose A B π).outPort j) = true then y j else 0) = 0 := by
    rw [finSum_congr _ (fun _ => 0) (fun j => by
      cases htj : T j
      · simp [y, htj]
      · simp [y, hT j htj])]
    exact listRatSum_zero _
  rw [hX0, hY0] at hfrac
  change min (finSum x) (finSum y) ≤ (seriesCompose A B π).cutCap inU
  grind

/-- Main Theorem (Theorem 3.2), Case 2 (`N ≥ M`):
    Appending ANY `N × N` Property-(U) balancer `C` to ANY `M → N` Property-(U) balancer `B`
    via ANY interface bijection `π` guarantees every `(S, T)`-cut has capacity `≥ min(|S|, |T|)`. -/
theorem tu_series_composition_N_ge_M {M N : Nat} (hNM : M ≤ N)
    (B : FlowNet M N) (C : FlowNet N N)
    (hUB : PropertyU B) (hUC : PropertyU C)
    (π πInv : Fin N → Fin N) (hπL : ∀ j, πInv (π j) = j) (hπR : ∀ j, π (πInv j) = j)
    (S : Fin M → Bool) (T : Fin N → Bool)
    (inU : Fin (seriesCompose B C π).numVerts → Bool)
    (hS : ∀ i, S i = true → inU ((seriesCompose B C π).inPort i) = true)
    (hT : ∀ j, T j = true → inU ((seriesCompose B C π).outPort j) = false) :
    min (finCount S) (finCount T) ≤ (seriesCompose B C π).cutCap inU := by
  let x : Fin M → Rat := fun i => if S i then 1 else 0
  let y : Fin N → Rat := fun j => if T j then 1 else 0
  have hK : N = Nat.max M N := (Nat.max_eq_right hNM).symm
  have hfrac := fractional_tu_series_composition (K := N) hK B C hUB hUC π πInv hπL hπR
    x (fun i => by cases S i <;> grind) (fun i => by cases S i <;> grind)
    y (fun j => by cases T j <;> grind) (fun j => by cases T j <;> grind) inU
  have hX0 : finSum (fun i => if inU ((seriesCompose B C π).inPort i) = false then x i else 0) = 0 := by
    rw [finSum_congr _ (fun _ => 0) (fun i => by
      cases hsi : S i
      · simp [x, hsi]
      · simp [x, hS i hsi])]
    exact listRatSum_zero _
  have hY0 : finSum (fun j => if inU ((seriesCompose B C π).outPort j) = true then y j else 0) = 0 := by
    rw [finSum_congr _ (fun _ => 0) (fun j => by
      cases htj : T j
      · simp [y, htj]
      · simp [y, hT j htj])]
    exact listRatSum_zero _
  rw [hX0, hY0] at hfrac
  change min (finSum x) (finSum y) ≤ (seriesCompose B C π).cutCap inU
  grind

-- ============================================================================
-- Section 5: Factorio Splitter Physics Monotonicity (Theorem 5.1)
-- ============================================================================

/-- Factorio splitter forward supply update for a 2-output splitter, expressed in `(s, dTilde)`
    where `dTilde = -d ∈ [-1, 0]`. -/
def splitterSupply2 (s₁ s₂ dTildeOther : Rat) : Rat :=
  min 1 (max ((s₁ + s₂) / 2) (s₁ + s₂ + dTildeOther))

/-- Factorio splitter backward negated-demand update `dTilde = -d` for a 2-input splitter. -/
def splitterNegDemand2 (dTilde₁ dTilde₂ sOther : Rat) : Rat :=
  max (-1) (min ((dTilde₁ + dTilde₂) / 2) (dTilde₁ + dTilde₂ + sOther))

/-- Theorem 5.1 (Part 1): Forward supply update is coordinatewise monotone non-decreasing
    in `(s₁, s₂, dTildeOther)`. -/
theorem factorio_supply_monotone {s₁ s₁' s₂ s₂' dt dt' : Rat}
    (h1 : s₁ ≤ s₁') (h2 : s₂ ≤ s₂') (h3 : dt ≤ dt') :
    splitterSupply2 s₁ s₂ dt ≤ splitterSupply2 s₁' s₂' dt' := by
  unfold splitterSupply2
  grind

/-- Theorem 5.1 (Part 2): Backward negated-demand update `dTilde = -d` is coordinatewise
    monotone non-decreasing in `(dTilde₁, dTilde₂, sOther)`. -/
theorem factorio_demand_monotone {dt₁ dt₁' dt₂ dt₂' s s' : Rat}
    (h1 : dt₁ ≤ dt₁') (h2 : dt₂ ≤ dt₂') (h3 : s ≤ s') :
    splitterNegDemand2 dt₁ dt₂ s ≤ splitterNegDemand2 dt₁' dt₂' s' := by
  unfold splitterNegDemand2
  grind

-- ============================================================================
-- Section 6: Exact Rational Verification of Counterexample 3 (Theorem 5.3)
-- ============================================================================

/-- Steady-state predicate for a 2x2 splitter. -/
def Splitter22 (si1 si2 di1 di2 so1 so2 do1 do2 : Rat) : Prop :=
  so1 = min 1 (max ((si1 + si2) / 2) (si1 + si2 - do2)) ∧
  so2 = min 1 (max ((si1 + si2) / 2) (si1 + si2 - do1)) ∧
  di1 = min 1 (max ((do1 + do2) / 2) (do1 + do2 - si2)) ∧
  di2 = min 1 (max ((do1 + do2) / 2) (do1 + do2 - si1))

/-- Steady-state predicate for a 1x2 splitter. -/
def Splitter12 (si di so1 so2 do1 do2 : Rat) : Prop :=
  so1 = min 1 (max (si / 2) (si - do2)) ∧
  so2 = min 1 (max (si / 2) (si - do1)) ∧
  di  = min 1 (do1 + do2)

/-- Steady-state predicate for a 2x1 merger. -/
def Splitter21 (si1 si2 di1 di2 so do_ : Rat) : Prop :=
  so  = min 1 (si1 + si2) ∧
  di1 = min 1 (max (do_ / 2) (do_ - si2)) ∧
  di2 = min 1 (max (do_ / 2) (do_ - si1))

private theorem ce3_stageA :
    Splitter22 (1) (1) (29/32) (29/32) (1) (1) (1) (13/16) ∧
    Splitter22 (1) (0) (1) (53/64) (1/2) (1/2) (1) (21/32) ∧
    Splitter22 (1) (1/2) (1) (1) (3/4) (3/4) (1) (1) ∧
    Splitter22 (1) (1/2) (13/16) (21/32) (27/32) (27/32) (21/32) (21/32) := by
  dsimp only [Splitter22]
  repeat' (first | refine ⟨?_, ?_⟩ | (try simp only [Rat.min_def, Rat.max_def]; grind))

private theorem ce3_layer1 :
    Splitter22 (3/4) (3/4) (1) (1) (3/4) (3/4) (13/16) (1) ∧
    Splitter22 (27/32) (27/32) (21/32) (21/32) (27/32) (1) (5/16) (1) := by
  dsimp only [Splitter22]
  repeat' (first | refine ⟨?_, ?_⟩ | (try simp only [Rat.min_def, Rat.max_def]; grind))

private theorem ce3_layer2 :
    Splitter12 (3/4) (13/16) (3/8) (7/16) (5/16) (1/2) ∧
    Splitter22 (3/8) (27/32) (5/16) (5/16) (1) (39/64) (5/8) (0) ∧
    Splitter12 (3/4) (1) (3/8) (3/8) (1/2) (1/2) ∧
    Splitter12 (3/8) (1/2) (3/8) (3/16) (1/2) (0) ∧
    Splitter12 (1) (1) (1/2) (1/2) (9/16) (5/8) := by
  dsimp only [Splitter22, Splitter12]
  repeat' (first | refine ⟨?_, ?_⟩ | (try simp only [Rat.min_def, Rat.max_def]; grind))

private theorem ce3_layer3 :
    Splitter21 (1) (3/8) (5/8) (1/2) (1) (1) ∧
    Splitter21 (39/64) (3/16) (0) (0) (51/64) (0) ∧
    Splitter21 (7/16) (1/2) (1/2) (9/16) (15/16) (1) ∧
    Splitter21 (3/8) (1/2) (1/2) (5/8) (7/8) (1) := by
  dsimp only [Splitter21]
  repeat' (first | refine ⟨?_, ?_⟩ | (try simp only [Rat.min_def, Rat.max_def]; grind))

private theorem ce3_totals :
    (min (1 : Rat) 1 + min (51/64 : Rat) 0 + min (15/16 : Rat) 1 + min (7/8 : Rat) 1 = (45 : Rat) / 16) ∧
    (min (1 : Rat) (29/32) + min (1 : Rat) (29/32) + min (1 : Rat) 1 + min (0 : Rat) (53/64) = (45 : Rat) / 16) ∧
    ((45 : Rat) / 16 < 3) := by
  have h1 : min (1 : Rat) 1 = 1 := by simp only [Rat.min_def]; grind
  have h2 : min (51/64 : Rat) 0 = 0 := by simp only [Rat.min_def]; grind
  have h3 : min (15/16 : Rat) 1 = 15/16 := by simp only [Rat.min_def]; grind
  have h4 : min (7/8 : Rat) 1 = 7/8 := by simp only [Rat.min_def]; grind
  have h5 : min (1 : Rat) (29/32) = 29/32 := by simp only [Rat.min_def]; grind
  have h6 : min (0 : Rat) (53/64) = 0 := by simp only [Rat.min_def]; grind
  rw [h1, h2, h3, h4, h5, h6]
  refine ⟨by grind, by grind, by grind⟩

/-- Theorem 5.3 (Kernel-checked): The rational assignment of Theorem 5.3 is an exact
    Factorio steady-state fixed point of `bf4 ∘ B*` for `S = {s0, s1, s2}`, `T = {o0, o2, o3}`
    with total throughput `45/16 < 3`. -/
theorem counterexample3_exact_steady_state :
    -- Stage 1 & 2 of A (4x4 butterfly)
    Splitter22 (1) (1) (29/32) (29/32) (1) (1) (1) (13/16) ∧
    Splitter22 (1) (0) (1) (53/64) (1/2) (1/2) (1) (21/32) ∧
    Splitter22 (1) (1/2) (1) (1) (3/4) (3/4) (1) (1) ∧
    Splitter22 (1) (1/2) (13/16) (21/32) (27/32) (27/32) (21/32) (21/32) ∧
    -- Layer 1 of B*
    Splitter22 (3/4) (3/4) (1) (1) (3/4) (3/4) (13/16) (1) ∧
    Splitter22 (27/32) (27/32) (21/32) (21/32) (27/32) (1) (5/16) (1) ∧
    -- Layer 2 of B*
    Splitter12 (3/4) (13/16) (3/8) (7/16) (5/16) (1/2) ∧
    Splitter22 (3/8) (27/32) (5/16) (5/16) (1) (39/64) (5/8) (0) ∧
    Splitter12 (3/4) (1) (3/8) (3/8) (1/2) (1/2) ∧
    Splitter12 (3/8) (1/2) (3/8) (3/16) (1/2) (0) ∧
    Splitter12 (1) (1) (1/2) (1/2) (9/16) (5/8) ∧
    -- Layer 3 of B*
    Splitter21 (1) (3/8) (5/8) (1/2) (1) (1) ∧
    Splitter21 (39/64) (3/16) (0) (0) (51/64) (0) ∧
    Splitter21 (7/16) (1/2) (1/2) (9/16) (15/16) (1) ∧
    Splitter21 (3/8) (1/2) (1/2) (5/8) (7/8) (1) ∧
    -- Total output flow and total input flow both equal 45/16 < 3
    (min (1 : Rat) 1 + min (51/64 : Rat) 0 + min (15/16 : Rat) 1 + min (7/8 : Rat) 1 = (45 : Rat) / 16) ∧
    (min (1 : Rat) (29/32) + min (1 : Rat) (29/32) + min (1 : Rat) 1 + min (0 : Rat) (53/64) = (45 : Rat) / 16) ∧
    ((45 : Rat) / 16 < 3) := by
  have ⟨a1, a2, a3, a4⟩ := ce3_stageA
  have ⟨b1, b2⟩ := ce3_layer1
  have ⟨c1, c2, c3, c4, c5⟩ := ce3_layer2
  have ⟨d1, d2, d3, d4⟩ := ce3_layer3
  have ⟨t1, t2, t3⟩ := ce3_totals
  exact ⟨a1, a2, a3, a4, b1, b2, c1, c2, c3, c4, c5, d1, d2, d3, d4, t1, t2, t3⟩

end BalancerProofs
