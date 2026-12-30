# Helping with Kinetica

You need not ask before: fork the project, change something and send a pull request. For a new word of the language or another large change, open an issue first, so that nobody works in vain.

## Without writing a compiler

- **Write a program** and tell us where the language stood in your way. That is the most useful thing now.
- **Report errors that do not help.** An error should name the place, the reason and, if possible, the repair.
- **Correct the guide** in [docs/pages](docs/pages) or add an example to [examples](examples).

## Where things are

| Folder | What is in it |
|---|---|
| [compiler](compiler/README.md) | from text to register code |
| [commands](commands/README.md) | what `kin` does, the shell, the debugger |
| [library](library/README.md) | what programs run on: memory, lists, texts, windows, 3D |
| [crates/kin](crates/kin) | about 600 lines of Rust around Cranelift and LLVM |
| [tests](tests) | tests of the whole program |

## Build and test

You need Windows x86-64 and Rust (MSVC). For `kin build` and all tests, unpack LLVM for Windows in `third_party/llvm`; the version stands in [the workflow](.github/workflows/kinetica.yml).

```text
cargo build --release
target/release/kin.exe run tests/all.kin
```

One file of tests: `target/release/kin.exe run tests/all.kin web`.

The compiler and the library are written in Kinetica, and `kin.exe` holds them ready-made. After a change in `compiler` or `commands` make the first of these anew, after one in `library` the second, then build again:

```text
target/release/kin.exe parts seed compiler/seed.kin compiler/kin.seed
target/release/kin.exe parts library library/all.kin library/kin.library
cargo build --release
```

After a change in the compiler do this until the file stays the same, which usually takes two or three rounds. The check on GitHub makes the compiler once more and compares.

## What makes a change easy to accept

- It does one thing, and its message says why.
- What it repairs has a test that failed before.
- Names, comments and messages are in English, short and plain.
- If it is about speed, it comes with numbers from before and after.

By sending a change you agree with section 3 of the [license](LICENSE): it stays yours, and the author may use it as a part of Kinetica under any license.

Please keep to the [rules of conduct](CODE_OF_CONDUCT.md).
