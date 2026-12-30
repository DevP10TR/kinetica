# Kinetica and Blood

Kinetica (after 0.10.2, with the faster library) against Blood 0.0.28 for Windows (`--release`), on one core of one quiet computer, in turns, 30 December 2026. Milliseconds, best of 7; the medians were within 1 ms, except for `fib` in Blood (822). Less is better. Both check whole numbers for overflow and lists for their ends. All answers were the same.

| task | Kinetica 0.10.2 with the new library | Blood | faster |
|---|---:|---:|---|
| fib | 278 | 813 | Kinetica 2.9x |
| search: a word in 49 MB | 1.0 | 2.1 | Kinetica 2x |
| text: short texts | 17 | 21.8 | Kinetica 1.3x |
| matmul | 44 | 54.8 | Kinetica 1.2x |
| sieve | 72 | 70.5 | same |
| nested | 7 | 6.9 | same |
| map: numbers | 60 | 46.6 | Blood 1.3x |
| nbody | 188 | 125.8 | Blood 1.5x |
| sort: 2 million numbers | 13.5 | 8.7 | Blood 1.6x |
| json | 15 | 8.7 | Blood 1.7x |
| particles | 29 | 13.8 | Blood 2.1x; the flat lists are not in this version |
| words: counting in a map | 3 | 1.3 | Blood 2.3x |

`fib` wins because the compiler copies a recursive function into itself; it says little about other programs. `sort` uses `Vec.sort_u64`; the general `Vec.sort` of Blood needs about 480.

The programs are `*.kin` here and [blood/kinbench.blood](blood/kinbench.blood). To repeat it, build them and run `python bench/blood/compare.py`.
