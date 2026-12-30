# Kinetica and Blood

Kinetica (branch `lists/flat`, after 0.10.1) against Blood 0.0.28 for Windows, on one core of one computer, in turns, 30 December 2026. Milliseconds, best / median; less is better. A game ran in the background, so differences under about 20% say nothing. For Blood the better of `--release` and `--release --opt 3 --lto thin` counts. Both check whole numbers for overflow and lists for their ends. All answers were the same.

| task | Kinetica | Blood | faster |
|---|---|---|---|
| fib | 437 / 517 | 1235 / 1384 | Kinetica 2.8x |
| sieve | 114 / 127 | 114 / 147 | same |
| matmul | 70 / 80 | 81 / 91 | same |
| text: short texts | 27 / 27 | 31 / 36 | same |
| nested | 8 / 11 | 9 / 11 | same |
| particles | 31 / 40 | 24 / 42 | not certain |
| nbody | 252 / 293 | 174 / 191 | Blood 1.5x |
| sort: 2 million numbers | 22 / 30 | 14 / 19 | Blood 1.6x |
| map: numbers | 159 / 292 | 87 / 133 | Blood 1.8x |
| words: counting in a map | 4 / 5 | 1.8 / 2.2 | Blood 2.3x |
| json | 52 / 54 | 13 / 15 | Blood 4x |
| search: a word in 49 MB | 17.5 / 20 | 3.4 / 5 | Blood 5x |

`fib` wins because the compiler copies a recursive function into itself; it says little about other programs. `sort` uses `Vec.sort_u64`; the general `Vec.sort` of Blood needs about 480.

The programs are `*.kin` here and [blood/kinbench.blood](blood/kinbench.blood). To repeat it, build them and run `python bench/blood/compare.py`.
