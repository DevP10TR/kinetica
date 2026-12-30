# Memory Layout Experiment (`bench/layout.cpp`)

Comparison of three memory layouts for a list of 8-field `Particle` structs (`x, y, z, vx, vy, vz, mass, life` as `double`), compiled with `clang++ -O3 -march=native -std=c++20`, 15 alternating runs on Windows x86-64:

- **A (pointers, current Kinetica):** `std::vector<Particle*>` — list of addresses to separately heap-allocated structs.
- **B (flat AoS):** `std::vector<Particle>` — structs stored contiguously in one buffer.
- **C (SoA):** 8 separate `std::vector<double>` arrays, one per field.

## Results (best / median in ms)

| Benchmark | A: ptrs (now) | B: AoS (flat) | C: SoA (cols) | Speedup B vs A | Speedup C vs B |
|---|---:|---:|---:|---:|---:|
| 2/8 fields (`N=1,000`, 20k iters) | 10.35 / 10.85 | 8.09 / 8.37 | **6.56 / 6.69** | 1.30x | 1.25x |
| 7/8 fields (`N=1,000`, 20k iters) | 28.94 / 29.02 | **23.40 / 23.65** | 25.40 / 25.67 | 1.23x | 0.92x |
| 2/8 fields (`N=1,000,000`, 20 iters) | 73.74 / 76.97 | 37.72 / 38.58 | **7.25 / 7.63** | 1.99x | **5.06x** |
| 7/8 fields (`N=1,000,000`, 20 iters) | 149.45 / 154.82 | 42.07 / 43.37 | **39.24 / 39.98** | **3.57x** | 1.08x |
| sort by `x` (`N=100,000`) | 7.14 / 7.95 | **7.28 / 7.51** | 9.15 / 9.45 | 1.06x | 0.79x |
| random read 8 fields (1M lookups) | 3.43 / 4.86 | **2.81 / 3.24** | 3.10 / 3.47 | 1.50x | 0.93x |
| copy 1 struct to local var (1M) | 1.61 / 2.29 | 1.35 / 1.44 | **1.00 / 1.14** | 1.59x | 1.26x |

## Recommendation: **Choose B (flat contiguous AoS) as the default for `[Thing]`**

1. **Biggest win per unit of complexity:** Moving from A to B eliminates pointer chasing and gives **2.0x–3.6x** speedup on large loops, while also **winning** on sorting (`7.51 ms`), random reads (`3.24 ms`), and 7/8-field small-array loops (`23.65 ms`).
2. **Why not C (SoA) as the default:** C is dramatically faster (**5x over B**) only when a loop touches a small fraction of fields (2/8) on large arrays that exceed L2/L3 cache. On 7/8 fields it is nearly tied with B (+8%), and it **loses** on sorting (-21%) and random reads (-7%) due to permuting/indexing 8 separate arrays and higher compiler/runtime complexity.
3. **Practical path:** Switch `[Thing]` (for flat value things) from A to **B** first; if extreme data-oriented workloads need C later, expose it as an explicit opt-in layout rather than the default.
