# The library, written in Kinetica

What a program needs while it runs. The library was written in Rust (`crates/runtime`) and moves here piece by piece.

| File | What is in it |
|---|---|
| `maps.kin` | maps |
| `areas.kin` | filling shapes and lines with smooth edges |

`kin parts library library/all.kin library/kin.library` compiles it once, for old and new processors. The file is a part of `kin.exe` and of every program that `kin build` makes. A function `rt_NAME` is what compiled programs call `NAME`; it takes the place of one with that name in Rust. Small ones are also in `kin.library.hot`, as code before LLVM: `kin build` puts them right into the program.

The library works with addresses, through `mem.`. Nothing there is checked, and whole numbers go around at their ends instead of stopping the program: a wrong address breaks the program without a message. That is why only the library uses it.

After a change:

```
kin parts library library/all.kin library/kin.library
cargo build --release
kin test library/tests.kin
```
