# Kinetica and Blood

Kinetica after 0.11.0 (large blocks of memory used again, one look into a map for counting, rows looked up once before a loop) against Blood 0.0.28 for Windows (`--release`), on one core of one computer, in turns for 75 seconds, 30 December 2026. Milliseconds, the best run of each. Less is better. Both check whole numbers for overflow and lists for their ends. All answers were the same.

| task | Kinetica 0.11.0 | Kinetica now | Blood | now faster |
|---|---:|---:|---:|---|
| fib | 270 | 273 | 821 | Kinetica 3x |
| search: a word in 49 MB | 1.08 | 1.09 | 2.36 | Kinetica 2.2x |
| words: counting in a map | 1.52 | 0.91 | 1.36 | Kinetica 1.5x |
| text: short texts | 15.2 | 15.3 | 22.1 | Kinetica 1.45x |
| sort: 2 million numbers | 7.4 | 7.3 | 9.7 | Kinetica 1.33x |
| nested | 7.1 | 5.4 | 6.9 | Kinetica 1.26x |
| matmul | 43.9 | 44.8 | 55.0 | Kinetica 1.23x |
| map: numbers | 49.6 | 44.3 | 48.8 | Kinetica 1.10x |
| json | 9.3 | 8.4 | 8.7 | Kinetica 1.04x |
| sieve | 71.6 | 69.4 | 71.3 | Kinetica 1.03x |
| particles | 14.6 | 14.5 | 14.5 | equal |
| nbody | 130.5 | 130.6 | 126.4 | Blood 1.03x |

`fib` wins because the compiler copies a recursive function into itself; it says little about other programs. `sort` uses `Vec.sort_u64`; the general `Vec.sort` of Blood needs about 480.

The programs are `*.kin` here; the same ones in Blood are not a part of this repository.
