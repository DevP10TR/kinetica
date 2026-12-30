# Audit of Remaining Loop Checks (`panic_index` and `over`)

Generated using `kin parts code <file.kin>` on Kinetica `0.10.0`.

The counts are of the whole program, not of what runs. An innermost `each i in a..b` over `xs[i]`,
`xs[i + k]`, `xs[i - k]` or a fixed index exists twice: without checks, and with them for the case
that an index does not fit. So a count above 0 does not say that the hot loop checks anything.

## Summary Table (`bench/*.kin` and key `examples/*.kin`)

| File | `panic_index` | `over` | Primary reason checks remain in hot loops |
|---|---:|---:|---|
| `bench/nested.kin` | 18 | 23 | Nested list `grid[r][c]` (inner row length unknown to `lower_range`) + `r-1`/`r+1`/`c-1`/`c+1` & stencil `+` overflow checks |
| `bench/nbody.kin` | 21 | 3 | Outer loop index `i` used inside inner `each j in i + 1..b.len()` loop; repeated field mutations on `b[i]` and `b[j]` |
| `bench/particles.kin` | 9 | 2 | None in the hot loop: `lower_range` makes two versions of it, chosen by one test before the loop. The fast one has 0 checks; 7 of these 9 are in the other one, which runs only when an index would not fit |
| `bench/grid.kin` | 7 | 11 | Nested list `b[rr][cc]` with computed modulo indices `rr = (r + dr + n) % n` |
| `bench/matmul.kin` | 6 | 18 | Flattened 2D index `i * n + j` / `i * n + k` / `k * n + j` (`Mul` + `Add` overflow checks + bounds checks) |
| `bench/state.kin` | 6 | 7 | Modulo index `idx = step % out.len` and arithmetic in `update_xs` / `next_state` |
| `bench/alloc.kin` | 4 | 9 | Fixed loop `0..16` / `1..16` on dynamically pushed list (`xs.len` not statically proven to be 16) |
| `bench/sieve.kin` | 2 | 5 | Inner sieve loop uses `while j <= n` (not `each`), keeping `panic_index` on `c[j]` and `over` on `j += i` |
| `bench/words.kin` | 1 | 5 | Modulo index `(i * 7 + 3) % vocab.len` in setup loop + `counts` accumulation |
| `examples/editor.kin` | 157 | 55 | Nested text/line indexing, `while` loops, and computed cursor offsets |
| `examples/chess.kin` | 65 | 150 | Board indexing with computed offsets (`sq + dir`), `while` ray-casting loops, move-generation arithmetic |
| `examples/reader.kin` | 65 | 36 | `while` scanning loops and dynamic slice/line indexing |
| `examples/expenses.kin` | 40 | 61 | Table/list indexing and integer arithmetic in reporting loops |

## Deep Dive: `bench/nested.kin` (lines 11–13)

```kin
each r in 1..n - 1
    each c in 1..n - 1
        grid[r][c] = (grid[r - 1][c] + grid[r + 1][c] + grid[r][c - 1] + grid[r][c + 1]) / 4
```

1. **Why 18 `panic_index` checks remain:**
   - `grid` is `[[int]]`. Even when the outer `grid[r]` check is known to be within `n`, each inner row `grid[r]` is an independent list whose length is not statically tied to `n`. Therefore every `[c]`, `[c - 1]`, and `[c + 1]` access emits `panic_index`, and the outer `grid[r - 1]` / `grid[r + 1]` checks are also re-emitted inside the inner `c` loop.
2. **Why 23 `over` checks remain:**
   - Every `r - 1`, `r + 1`, `c - 1`, `c + 1` emits `over Sub` / `over Add`, plus 3 `over Add` checks for summing the 4 neighbors.
3. **Measured cost:**
   - On `nested.kin` (256×256 × 100 steps), `kin build` takes **7 ms** vs C++ `-march=native` **5 ms** (+40% overhead, ~2 ms) — largely from the inner-loop `panic_index` and `over` branches preventing tighter vectorization.
   - On `particles.kin` (200k × 100 steps), `kin build` takes **28–30 ms** vs Rust **13–22 ms**. This is not the checks: the loop that runs has none. What is left is the layout: every particle is an object of its own, so the fields of neighbours cannot be computed together (see `LAYOUT.md`).
