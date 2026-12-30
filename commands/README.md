# The commands of kin.exe, written in Kinetica

| Command | File |
|---|---|
| `kin learn`, `kin explain` | `learn.kin` |
| `link`, `links`, `unlink` in the shell | `links.kin` |
| `kin add`, `kin remove` | `packages.kin` |
| `go up show add copy bin move name find files open size` | `files.kin` |
| `programs end net get now info set` | `computer.kin` |
| `kin do`, `bg`, `jobs`, `wait`, `out`, `stop` | `jobs.kin` |
| `kin into`, `kin install` | `setup.kin` |
| `kin update` | `update.kin` |
| `kin check`, `fix`, `short`, `nice`, `read`, `edit`, `convert` | `program.kin` |
| `kin live`, `kin hook`, `kin check --editor` | `live.kin` |
| `kin run`, `debug`, `test`, `build`, `open`, `code`, `doc` | `start.kin` |
| the shell | `prompt.kin` |
| what a line in the shell means | `meaning.kin` |
| typing a line: history, tab, jobs below | `typing.kin` |
| one PowerShell that stays | `session.kin` |
| `kin debug-server`, for VS Code and others | `debugger.kin` |
| the linker: writes `.exe` files, the library and the seed | `image.kin` |
| the guide and other texts inside of `kin.exe`, made with `kin parts texts compiler/kin.texts` | `pack.kin` |
| what they ask Windows for | `windows.kin` |
| paths and programs, for all of them | `places.kin` |

`main.kin` gets the words after `kin`. When a program has to run it gives finished code to `kin.exe` (`crates/kin/src/jit.rs`), where Cranelift makes machine code of it. All of this is compiled into the same file as the compiler, `compiler/kin.seed`: after a change make it again, as [the compiler](../compiler/README.md) tells.

`kin test commands/tests.kin` runs their tests.
