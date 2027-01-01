# Library, databases and packages
Many functions are always there. More of them wait in modules: write `use` at the top.
```kin
use lists
use stats

start
    words = "to be or not to be".split(" ")
    say words.tally()
    say mean([1.0, 2.0, 6.0])
```
| Module | What is in it |
|---|---|
| `lists` | groups, counting, pieces, shuffling, combinations, a queue by importance |
| `maths` | primes, factors, angles, numbers in other bases |
| `stats` | mean, median, deviation, correlation |
| `rooms` | players of an online game |
| `texts` | wrapping, tables, slugs, how different two texts are |
| `csv` | tables of spreadsheets, settings files |
| `folders` | all files in a folder, zip |
| `matrix` | multiplying matrices, solving equations |
| `big` | whole numbers of any size |

All functions: `kin learn library`.

## A database
A database is one file. Inside works SQLite, which is a part of Windows, so there is nothing to install.
```kin
start
    b = db.open("people.db") ?? -1
    if b < 0
        say error()
        exit(1)
    db.run(b, "create table if not exists people (name text, age integer)", [])
    db.run(b, "insert into people values (?, ?)", ["Ann", "30"])
    each row in db.rows(b, "select name, age from people where age > ?", ["20"]) ?? []
        say row[0], row[1]
    db.close(b)
```
Always give values through `?`. Then nobody can change the command by writing something strange into a field.
Rows become things with `db.json` and `json.read`: `kin learn db`. A whole program: `examples/expenses.kin`.

## Packages
A package is a folder with Kinetica files that somebody else can use:
```
kin add ../shapes
kin add https://github.com/NAME/PROJECT
```
`kin packages` shows the catalog of packages that others share, `kin packages chart` those about charts, and `kin add NAME` takes one. To put yours in, open a pull request with one line in [packages/catalog.txt](https://github.com/DevP10TR/kinetica/blob/main/packages/catalog.txt). A company can have a list of its own: `KIN_CATALOG` names a file or an address.

Then write `use shapes`. The files lie in the folder `packages`, and `packages.txt` remembers where they came from, the exact version and a sum of all files. `kin remove shapes` takes one away.

| Write | It does |
|---|---|
| `kin add ann/shapes@1.2.0` | takes this version (the tag `v1.2.0` of the project) |
| `kin add ann/shapes` again | takes the newest |
| `kin add` | brings back what is missing, always the same files as the first time, and tells what was changed |

Give `packages.txt` to others together with your program; they write `kin add` and have the same as you. If somebody put other files into the same version, you get an error and not the files.
A package is a program of another person. It gets only the rights that you agreed to, such as `web` or `files`: see the chapter about safety.

## Functions of Windows and of other languages
Windows and many programs keep their functions in `.dll` files. One line with `from` instead of a body makes such a function yours.
```kin
to screen(which: int) -> int from "user32.dll GetSystemMetrics"
to nap(ms: int) from "kernel32.dll Sleep"

start
    say "the screen has {screen(0)} x {screen(1)} dots"
    nap(10)
```
- After the name of the file stands the name of the function in it. You can leave it out when yours has the same name.
- The file is looked for in Windows and next to your program.
- The types must be those of its description: `int` for `int`, `DWORD` and `LONG`, `uint` for handles, addresses and sizes, `num` for `double`, `flag` for `BOOL`, `text` for text.
- Kinetica cannot check a library. With wrong types it may stop your program or change its memory, so read its description first.
