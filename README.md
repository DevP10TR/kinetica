<p align="center"><img src="docs/pictures/banner.png" alt="Kinetica: a small, fast language for people and for AI models"></p>

<p align="center">
  <a href="https://github.com/DevP10TR/kinetica/releases"><img src="https://img.shields.io/github/v/release/DevP10TR/kinetica?include_prereleases&label=release&color=3b82f6" alt="The newest release"></a>
  <a href="https://github.com/DevP10TR/kinetica/actions/workflows/kinetica.yml"><img src="https://github.com/DevP10TR/kinetica/actions/workflows/kinetica.yml/badge.svg?branch=main" alt="Build and tests"></a>
  <img src="https://img.shields.io/badge/Windows-x86--64-3b82f6" alt="For Windows x86-64">
  <img src="https://img.shields.io/badge/written_in-Kinetica-3b82f6" alt="Written in Kinetica">
</p>

<p align="center">
  <b><a href="https://github.com/DevP10TR/kinetica/releases">Download</a></b> ·
  <a href="docs/pages/01_start.md">Guide</a> ·
  <a href="examples">Examples</a> ·
  <a href="#speed">Speed</a> ·
  <a href="#community">Community</a> ·
  <a href="CONTRIBUTING.md">Help with it</a>
</p>

<p align="center">Terminal tools, apps, websites, drawings and 3D worlds. One file, nothing to set up.</p>

```kin
to grade(points: int) -> text
    if points > 90: give "great"
    give "good"

start
    results = {"Ann": 96, "Bo": 72}
    each name, points in results
        say "{name}: {grade(points)}"
```

> [!NOTE]
> **An early version, for Windows x86-64 only.** The words of the language stay as they are from version 0.9 on, but there will be bugs, so please do not use it for anything important yet. Not connected with Kinetica, the database company.

## Why Kinetica

| | |
|---|---|
| **One file** | `kin.exe` holds the compiler, the shell, the library, the guide and an editor. |
| **Fast** | Programs become machine code in a standalone `.exe`, about as fast as C++ and Rust or faster in our [small tests](#speed). |
| **Safe by default** | No pointers, no null, no wrapped numbers. Lists are checked, memory is freed at once, without a garbage collector. |
| **Errors with the repair** | A line, a reason, and often a fix that `kin fix F1` puts in. |
| **Made for AI models** | A guide of 2 KB in `AGENTS.md`, `kin learn "TASK"` for the rest, and `kin short` for the fewest tokens. |
| **Written in itself** | About 95% of this repository is Kinetica: [compiler](compiler/README.md), [library](library/README.md), [commands](commands/README.md). |

## The editor

![The editor of Kinetica with a chess program, a list of files and a terminal](docs/pictures/editor.png)

`kin code` opens it. It is written in Kinetica itself, in one file: [examples/editor.kin](examples/editor.kin). It has tabs, search, errors while you write, a debugger, git and a terminal.

## Get it

Download the zip from [Releases](https://github.com/DevP10TR/kinetica/releases), unpack it and open `kin.exe`. The file is not signed yet, so Windows may warn at the first start.

```text
kin.exe run examples/guess.kin     run a program
kin.exe build examples/guess.kin   make a program that needs nothing else
kin.exe doc                        the documentation
kin.exe install                    the command `kin` everywhere, icons and the terminal
```

<details>
<summary>All commands</summary>

```text
kin                      open the shell; it also runs every program and command
kin into [FOLDER]        put the language into a project: AGENTS.md and `.kin` with kin.exe
kin install              the command `kin`, icons, a double click, the terminal (`install off` undoes it)
kin update               the newest release (`update back` undoes it; `update off` hides the mark in the shell)
kin run FILE             run at once
kin build FILE           make a fast standalone .exe (`--os`: a program that starts without Windows)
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

## Errors with the repair

```text
$ kin check shop.kin
E216 shop.kin:5:15 unknown name `totl`
  fix F1: total

$ kin fix F1 shop.kin
OK
```

## New in 0.18.4

- **The editor:** `enter` after a whole word ends the line. Before, `int` could become `uint` and `start` could become `starts_with`. `tab` takes the suggestion as before, and so does `enter` after the arrows.
- **The editor** no longer shows an error of a text that has changed since.
- **`kin doc`** names its real version on the first page; it still said 0.9.

## New in 0.18.3

- **Memory of servers:** a website lost about 9 KB with every new connection, so one that ran for weeks grew and grew. The same could happen where one thread made values and another one used them up. Now the memory is used again.
- **`web.get` and `web.ask`** keep their connections for the next question, and no longer leave handles of Windows behind for a while.
- **PostgreSQL** was tried against a real server, version 18.7: ways to sign in, encryption, types, large values, 400 questions from many threads, and connections that end in the middle.

## New in 0.18.2

- **Websites:** one computer gets at most 100 connections at the same time, open websockets too, so it cannot take all places. `KIN_VISITS=300` sets another number; with a proxy on another computer set `KIN_VISITS=0`. Connections from the computer of the server itself have no limit.

## New in 0.18.1

Safety. Please update if you use `web`, `net` or packages.

- **Passwords in headers:** when a server sent `web.ask` on to another one, headers such as `Authorization` went along. Now they stay with the server they were for.
- **Servers** cannot be filled up any more with announced but empty bodies, endless forms, tiny parts, slow encrypted connections or empty websocket messages. A visitor who takes nothing no longer holds up `net.send` for all others.
- **Packages** cannot take the name of a module such as `lists`, come only through `https` or ssh, and cannot steer the terminal with their text.

## New in 0.18.0

- **Words of other languages:** whoever writes `xs.size()`, `s.strip()`, `now()` or `json.dumps(x)` is told at once what it is called here, and often `kin fix` repairs it. About 190 habits from Python, JavaScript and Rust.
- **Every editor:** `kin lsp` gives errors, hints, help and repairs to Neovim, Helix, Zed, Sublime Text and others: [how to connect them](docs/EDITORS.md).
- **PostgreSQL:** `db.connect("postgres://...")`, then the same functions as for SQLite. Encrypted, without a driver.
- **Graphics card:** `gpu.run("sin(a[i])*b[i]", [xs, ys], n)` calculates a formula for a whole list at once.
- **Packages:** `kin packages` shows what others share, `kin add NAME` takes it. The list is new and still empty.
- **Faster:** `"{x:.2}"` takes a third of the time.

## New in 0.17.1

- **Faster 3D:** what nobody can see is not drawn: outside of the picture, in the fog, behind a large box. A town of 1800 bodies takes 19 ms a picture instead of 93.
- **Names:** a function of your program goes before a word of the language with the same name, so new words never break old programs.
- **`kin update`** has a cleaner screen.

## New in 0.17.0

- **Sound:** `sound.play("square 400>900 120")` needs no file. Also music in a loop from wav, mp3, m4a and flac.
- **Game pads:** sticks, buttons and triggers of Xbox and PlayStation pads for four players.
- **Online games:** `use rooms`, and players see each other in a few lines. Also WebSocket and UDP.
- **Encrypted websites:** `web.secure("site.pfx", password)` turns on https.

## Speed

![The speed of Kinetica 0.9, 0.10, 0.11 and 0.12 in nine small programs](docs/pictures/speed.png)

Every row has its own scale. `fib`, `sieve` and `matmul` stayed about the same since 0.9. [All numbers](bench/VERSIONS.md).

<details>
<summary>Beside C++ and Rust</summary>

Best of 5 runs in ms. C++ is clang 23 `-O3 -std=c++20`, "native" adds `-march=native`; Rust is 1.99 `opt-level=3`.

| program | C++ | C++ native | Rust | `kin build` | `kin run` |
|---|---|---|---|---|---|
| sieve | 74 | 76 | 75 | **69** | 85 |
| nbody | 197 | 187 | 176 | **129** | 201 |
| fib | 484 | 482 | 473 | **271** | 353 |
| matmul | 82 | 48 | 90 | **44** | 287 |
| text | 32 | 32 | 22 | **15** | 18 |
| map | 150 | 160 | 98 | **44** | 55 |

`fib` wins because the compiler copies a recursive function into itself a few times. `matmul` wins over the plain builds because every program also contains a version for processors with AVX2. `map` uses the standard hash map of each language; special libraries for C++ and Rust are faster than those. Small programs like these do not show that every program will be faster.

</details>

`parallel(f, xs)` uses all cores.

## How it works

```mermaid
flowchart LR
    A[words] --> B[tree] --> C[types and errors] --> D[register code]
    D -->|kin run| E[Cranelift]
    D -->|kin build| F[LLVM] --> G[linker] --> H[.exe]
```

All but the two boxes Cranelift and LLVM, and about 600 lines of Rust around them, is written in Kinetica and compiles itself. Assignment copies: inside, values are shared and copied only when one of them changes. So memory is freed exactly, without pauses and without cycles.

<details>
<summary>Build it yourself</summary>

Needs Rust (MSVC) and LLVM 23.1.7 for Windows unpacked in `third_party/llvm`; without LLVM everything but `kin build` works.

```text
cargo build --release
target/release/kin.exe run tests/all.kin
```

</details>

## VS Code

`kinetica.vsix` is part of every [release](https://github.com/DevP10TR/kinetica/releases): colors, errors while you write, repairs, help over a word, formatting and a debugger. In VS Code open Extensions, `...`, "Install from VSIX". Every other editor with the Language Server Protocol (Neovim, Helix, Zed, Sublime Text, Emacs, JetBrains) gets the same from `kin lsp`, and the debugger from `kin debug-server` (Debug Adapter Protocol): [how to connect them](docs/EDITORS.md).

## What is missing

What stays the same between versions, and what 1.0 waits for: [docs/STABILITY.md](docs/STABILITY.md).

- a signed `kin.exe`
- Linux and macOS
- programs that run for weeks, tested under load, and a security review of `web`
- a finished editor

## Community

Kinetica is young, so one person can change a lot in it.

- **Made something?** Show it in the [issues](https://github.com/DevP10TR/kinetica/issues), also if it is small.
- **Something is wrong or missing?** [Tell us](https://github.com/DevP10TR/kinetica/issues/new/choose). The shortest program that shows it helps most.
- **Want to change it yourself?** Fork it and send a pull request, without asking first. [CONTRIBUTING.md](CONTRIBUTING.md) says how to build and test.
- **Like the idea?** A star helps others to find it.

Please keep to the [rules of conduct](CODE_OF_CONDUCT.md), and tell about security holes [in private](SECURITY.md).

## License

Kinetica is free to use, also in a company, and your programs belong to you: you may sell them. The language itself belongs to its author. Everyone may fork it and send improvements; publishing a changed Kinetica as a product of its own is not allowed. So the source is open to read, but this is not an "open source" license in the usual sense. See [LICENSE](LICENSE) (a draft) and, for LLVM, Cranelift and other parts, [THIRD_PARTY.md](THIRD_PARTY.md).
