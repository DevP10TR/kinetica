<p align="center"><img src="docs/logo.svg" width="96" alt="The logo of Kinetica: two waves"></p>
<h1 align="center">Kinetica</h1>
<p align="center">A small, fast language for people and for AI models.<br>Terminal tools, apps, websites, drawings and 3D worlds, from one file.</p>

> [!WARNING]
> **This is a demo, not a finished language.** It is an early version, for Windows x86-64 only. The words of the language stay as they are from version 0.9 on, but there will be bugs. Please do not use it for anything important.
>
> This project is not connected with Kinetica, the database company.

```kin
to grade(points: int) -> text
    if points > 90
        give "great"
    else
        give "good"

start
    results = {"Ann": 96, "Bo": 72}
    each name, points in results
        say "{name}: {grade(points)}"
```

## What is in it

- **One file.** `kin.exe` holds the compiler, the shell, the library, the guide and an editor.
- **Machine code.** Programs become a standalone `.exe`. In our small tests they run about as fast as C++ and Rust.
- **Errors with the repair.** An error has a line and a reason, and often a fix that `kin fix F1` puts in.
- **Two ways to write.** `kin nice` makes a program easy to read, `kin short` gives it the fewest tokens for an AI model.
- **Written in itself.** The [compiler](compiler/README.md), from text to register code, is written in Kinetica.

Five modes, with the same few words everywhere:

| Mode | For |
|---|---|
| `shell` | terminal programs and scripts |
| `kui` | apps in the terminal or in a window |
| `web` | websites and APIs, without HTML |
| `draw` | graphics, icons and windows |
| `world` | 3D |

![A 3D scene with solids, light and shadows](docs/pictures/world.png)

*3D: [examples/planets.kin](examples/planets.kin)*

![A form with fields, switches, a slider and buttons](docs/pictures/parts.png)

*Ready parts for apps: [examples/parts.kin](examples/parts.kin)*

![The editor with a Kinetica program](docs/pictures/editor.png)

*The editor, `kin code`. It is an early draft.*

Larger programs, each in one file: [chess against the computer](examples/chess.kin), [a spreadsheet with formulas](examples/sheet.kin) and [a board of tasks with accounts and a database](examples/board.kin).

## Errors with the repair

```text
$ kin check shop.kin
E216 shop.kin:5:15 unknown name `totl`
  fix F1: total

$ kin fix F1 shop.kin
OK
```

## Get it

Download the zip from [Releases](https://github.com/DevP10TR/Kinetica/releases), unpack it and open `kin.exe`. It needs nothing else. The file is not signed yet, so Windows may warn at the first start.

```text
kin.exe run examples/guess.kin
kin.exe doc
kin.exe install
```

## Build it yourself

Needs Rust (MSVC) and LLVM 23.1.7 for Windows unpacked in `third_party/llvm`; without LLVM everything but `kin build` works.

```text
cargo build --release
target/release/kin.exe run tests/all.kin
```

Then:

```text
target/release/kin.exe run examples/guess.kin
target/release/kin.exe run examples/planets.kin
target/release/kin.exe doc
```

Learn it from the [guide](docs/pages/01_start.md), or look into the [examples](examples).

<details>
<summary>All commands</summary>

```text
kin                      open the shell; it also runs every program and command
kin into [FOLDER]        put the language into a project: AGENTS.md and `.kin` with kin.exe
kin install              the command `kin`, icons, a double click, the terminal (`install off` undoes it)
kin update               the newest release; `kin update back` returns to the one before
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

</details>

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

Everything up to the machine code is written in Kinetica, in [compiler](compiler/README.md), and compiles itself. So is everything that the command `kin` does, the shell and the debugger for editors, in [commands](commands/README.md), and the library that programs run on, in [library](library/README.md): memory, lists, texts, threads, windows, 3D, and the linker that writes `.exe` files. Only Cranelift, LLVM and about 600 lines of Rust around them are not.

- Assignment copies. Inside, values are shared and copied only when one of them changes, so memory is freed exactly, without a garbage collector and without cycles.
- The linker is a part of the commands, so building needs no other program or SDK, and what comes out has no code but that of Kinetica and yours.

## VS Code

`kinetica.vsix` is part of every [release](https://github.com/DevP10TR/Kinetica/releases): colors, errors while you write, repairs, help over a word, formatting and a debugger. In VS Code open Extensions, `...`, "Install from VSIX". Its source is in [editors/vscode](editors/vscode). Other editors can use `kin check FILE --editor` and `kin debug-server` (Debug Adapter Protocol).

## What is missing

Until these are done, this stays a demo:

- a signed `kin.exe`
- Linux and macOS
- programs that run for weeks, tested under load, and a security review of `web`
- a finished editor

A `mut` list inside a list is checked on every access, so nested lists are slower than flat ones.

## Help

Bug reports and ideas are welcome in the issues. You may fork the project and send a pull request without asking first.

## License

Kinetica is free to use, also in a company, and your programs belong to you: you may sell them. The language itself belongs to its author. Everyone may fork it and send improvements; publishing a changed Kinetica as a product of its own is not allowed. So the source is open to read, but this is not an "open source" license in the usual sense. See [LICENSE](LICENSE) (a draft) and, for LLVM, Cranelift and other parts, [THIRD_PARTY.md](THIRD_PARTY.md).
