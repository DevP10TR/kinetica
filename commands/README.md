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
| what they ask Windows for | `windows.kin` |
| paths and programs, for all of them | `places.kin` |

`run.kin` gets the name of a command and its words from `kin.exe`. All of this is compiled into the same file as the compiler, `compiler/kin.seed`: after a change make it again, as [the compiler](../compiler/README.md) tells.

`kin test commands/tests.kin` runs their tests.

The other commands are still in Rust, in `crates/kin/src`.
