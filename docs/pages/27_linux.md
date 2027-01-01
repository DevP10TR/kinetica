# Programs for Linux
On Windows you can build a program for Linux:
```
kin build main.kin --linux
```
It makes one file without an ending, `main`. It works on every Linux with an x86-64 processor and needs nothing else there. Copy it, for example with `scp`, and start it:
```
chmod +x main
./main
```

## What works
Everything about values, and also files and folders, time, `bg` and `parallel`, `hash`, `net`, websites and servers with `web.run` and `web.next`, `env`, `args`, `process.run` and `$`. Commands are run by `/bin/sh`, so they are those of Linux.

An error names the same line as on Windows.

## What differs
| | |
|---|---|
| paths | `join_path` writes `/`; `\` in a path means the same as `/` |
| names of files | `A.txt` and `a.txt` are two files |
| `zip_folder`, `unzip` | need the programs `zip` and `unzip` |
| `sin`, `exp`, `pow` and such | the last of 17 digits can differ |

## Not there yet
Windows, apps in the terminal with `kui`, pictures, sound, databases, `web.get` and https, `delete_folder`, functions from `.dll`. The program says what is missing when it comes to that line. For https put a server like caddy or nginx in front of your own.

`kin` itself, with its editor and shell, still needs Windows. macOS comes later.
