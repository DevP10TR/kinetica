# Kinetica

A compiled language with its own short words, made first of all for AI models. It checks code while it is being written. One file, `kin.exe`, holds the compiler, the shell, the library and the guide. Early version: the language can still change.

```text
kin                      open the shell; it also runs every program and command
kin into [FOLDER]        put the language into a project: AGENTS.md and `.kin` with kin.exe
kin install              the command `kin`, icons, a double click, the terminal (`install off` undoes it)
kin run FILE             run at once
kin build FILE           make a fast standalone .exe
kin check FILE           OK, or up to three exact errors
kin fix F1               apply a suggested fix
kin live FILE            check on every save
kin live --stream FILE   check text while it is still being written
kin learn "TASK"         the parts of the guide that a task needs
kin read FILE [NAME]     what is in a file, or one function
kin edit FILE            replace or add functions given as input, then check
kin short FILE           the same program with the fewest tokens (kin nice: easy to read)
kin test FILE            run the `test "name"` blocks, tells only failures
kin convert FILE         write code of the first version in the present words
kin open start.kinx      run a script like start.bat, keep its window open
kin code [FILE]          the editor
kin explain E204         more about one error
kin do "COMMAND"         any command, for AI agents: short output, exit code, never stuck
kin doc                  the documentation, a website written in Kinetica (docs/site.kin)
```

Icons are written in the code with SVG paths: `examples/icons.kin`, `kin learn draw`. `terminal/` is a terminal with tabs, written in Kinetica.

The documentation is written in `docs/pages`; `kin run docs/site.kin write` makes `docs/book.txt` for `kin doc` and `docs/llms.txt`; `kin run docs/site.kin html` makes `docs/index.html` for a web host.

Five modes: the shell, `kui` (apps in the terminal or a window), `web` (sites and APIs), `draw` (graphics, icons, windows) and `world` (3D). `.kin` is code, `.kinx` is a script that a double click runs.

Built in: JSON, dates, `https`, text patterns, websites without HTML, windows, 3D, tests. Examples: `examples/website.kin`, `examples/calculator.kin`, `examples/guess.kin`, `examples/parts.kin` (all ready parts, in the terminal or in a window), `examples/files.kin` (a file manager), `examples/todo_terminal.kin` (small icons in a terminal).

## License

Kinetica is free to use, also in a company, and your programs belong to you. The language itself belongs to its author. Everyone may fork it and send improvements without asking; publishing a changed Kinetica as a product of its own is not allowed. See `LICENSE` and, for LLVM, Cranelift and other parts, `THIRD_PARTY.md`.

## The language in one look

```kin
use lib/shapes

thing Item
    name: text
    price: num = 1.0

kind State
    Open
    Closed(day: text)

to total(items: [Item]) -> num
    give items.map(to(i) i.price).sum()

start
    name = ask "Name? "
    each i in 0..3
        say i, name
    repeat 2
        say "again"
    $ npm install
```

The same with fewer tokens, as an AI model should write it (`kin short`):

```kin
kind State(Open,Closed(day:text))

to total(items:[Item])->num:give items.map(it.price).sum

to size(n:int)->text:give n>9?"big":"small"
```

Everything else is common: `if else while match break continue and or not mut const test expect`.

## Speed

Best of 5 runs in ms, on one core of one computer (`python bench/run.py`). C++ is clang 23 `-O3 -std=c++20`, "native" adds `-march=native`; Rust is 1.99 `opt-level=3`.

| program | C++ | C++ native | Rust | `kin build` | `kin run` |
|---|---|---|---|---|---|
| sieve | 74 | 78 | 74 | 72 | 83 |
| nbody | 200 | 190 | 178 | 189 | 205 |
| fib | 490 | 493 | 488 | 281 | 364 |
| matmul | 84 | 47 | 89 | 46 | 286 |
| text | 31 | 33 | 22 | 24 | 24 |
| map | 140 | 132 | 95 | 92 | 98 |

How to read it: Kinetica checks integer overflow and list indexes in all of them. `fib` wins because the compiler copies a recursive function into itself a few times. `matmul` wins over the plain builds because every program also contains a version for processors with AVX2; C++ with `-march=native` is as fast. `map` uses each language's standard hash map; special libraries for C++ and Rust are faster than those. Small programs like these do not show that every program will be faster.

`parallel(f, xs)` uses all cores: `bench/cores.kin` needs 464 ms on one core and 24 ms on 24 threads.

## How it works

words → tree → types and errors → register code (reference counts, loop optimization) → machine code by Cranelift (for `run` and the shell) or LLVM (for `build`).

Everything up to the machine code is written in Kinetica, in [compiler](compiler/README.md), and compiles itself. Cranelift, LLVM, the linker and the library that programs run on are not.

- Assignment copies. Inside, values are shared and copied only when one of them changes, so memory is freed exactly, without a garbage collector and without cycles.
- `link` puts the compiled code into a small ready-made program, so building needs no linker or SDK.

## Building kin itself

Needs Rust (MSVC) and LLVM 23.1.7 for Windows unpacked in `third_party/llvm`; without LLVM everything but `kin build` works.

```text
cargo build --release
cargo test -p kin
```

`bin/kin.exe` is the copy that PATH points to; replace it after a build.

Test switches: `KIN_LEAKS=1` counts objects that were not freed, `KIN_SCREEN="80x24 down print q"` drives a `kui` program without a terminal, `KIN_WINDOW` does the same for a window (`kin learn draw.window`).

## Not done yet

Libraries of C, and support in other editors. Everything is built and tested on Windows x86-64 only. A `mut` list inside a list is checked on every access, so nested lists are slower than flat ones.
