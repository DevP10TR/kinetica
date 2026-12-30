# Kinetica and Blood

Kinetica (after 0.10.3, with faster loops, maps, sorting and JSON) against Blood 0.0.28 for Windows (`--release`), on one core of one computer, in turns for 50 seconds, 30 December 2026. Milliseconds, the best run of each. Less is better. Both check whole numbers for overflow and lists for their ends. All answers were the same.

| task | Kinetica after 0.10.3 | Blood | faster |
|---|---:|---:|---|
| fib | 266 | 804 | Kinetica 3x |
| search: a word in 49 MB | 1.04 | 2.04 | Kinetica 2x |
| text: short texts | 15.1 | 21.7 | Kinetica 1.4x |
| sort: 2 million numbers | 7.3 | 9.2 | Kinetica 1.26x |
| matmul | 43.1 | 54.0 | Kinetica 1.25x |
| particles | 13.5 | 13.9 | Kinetica 1.03x |
| map: numbers | 49.0 | 48.0 | Blood 1.02x |
| nested | 6.9 | 6.75 | Blood 1.03x |
| nbody | 127.7 | 124.4 | Blood 1.03x |
| sieve | 70.6 | 68.5 | Blood 1.03x |
| json | 9.0 | 8.6 | Blood 1.05x |
| words: counting in a map | 1.49 | 1.31 | Blood 1.14x |

`fib` wins because the compiler copies a recursive function into itself; it says little about other programs. `sort` uses `Vec.sort_u64`; the general `Vec.sort` of Blood needs about 480.

The programs are `*.kin` here and [blood/kinbench.blood](blood/kinbench.blood). To repeat it, build them and run `python bench/blood/compare.py`.
