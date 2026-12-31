# The compiler of Kinetica, written in Kinetica

`kin.exe` uses this compiler for everything that reads a program: `run`, `build`, `check`, `test`, `live`, `fix`, `short`, `nice`, `read`, `edit`, `convert` and the shell. There is no other one.

| Part | Files |
|---|---|
| words of the text | `tokens.kin`, and `hidden.kin` for letters that hide something |
| tree of the program | `tree.kin`, `parser.kin`, `old.kin` (words of the first version) |
| types and errors | `types.kin`, `typed.kin`, `names.kin`, `scope.kin`, `collect.kin`, `lines.kin`, `values.kin`, `calls.kin`, `methods.kin`, `whole.kin` |
| register code | `lift.kin`, `uses.kin`, `lower.kin`, `compute.kin`, `code.kin` |
| code for LLVM | `llvm.kin` |
| the shell | `session_code.kin` |
| `short`, `nice`, `read`, `edit`, `convert` | `form.kin` |
| questions and answers | `desk.kin`: `kin.exe` sends a program as text and gets errors or code back |

## The seed

A compiler that is written in its own language needs a compiled copy of itself. That is `kin.seed`, which `kin.exe` holds inside. After a change here:

```text
cargo build --release
target/release/kin.exe parts seed compiler/seed.kin compiler/kin.seed
cargo build --release
target/release/kin.exe run tests/all.kin
```

If the change alters the code that programs get, make the seed twice: the second one is made by the new compiler. If a new seed does not work, `git checkout compiler/kin.seed` brings the last good one back.

## What is still in Rust

Only what touches the two code generators, about 550 lines in `crates/kin`:

- `jit.rs` gives register code to Cranelift, which makes machine code for `kin run`.
- `llvm.rs` gives text to LLVM (which is C++), which makes an object file for `kin build`.
- `main.rs` puts the library into memory and begins it. The rest, also the linker (`commands/image.kin`) and the start of programs (`library/start.kin`), is written in Kinetica. A program from `kin build` has nothing of Rust in it.

The first compiler was written in Rust. It made the first seed and was removed when the one here had taken over all of its work; both had made this compiler byte for byte the same.
