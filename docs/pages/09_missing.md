# Values that may be missing
Text may not be a number, a file may not exist, a list may be empty. Then the type has a question mark: `int?` is a number or `none`.

Kinetica does not let you use such a value before you say what happens without it.
```kin
start
    text = ask "How many? "
    count = parse_int(text) ?? 1
    say "I take {count}"

    if let n = parse_int(text)
        say "you wrote the number {n}"
    else
        say "`{text}` is not a number"
```
- `value ?? 1` means: the value, or 1 when it is missing.
- `if let n = value` runs its block only when there is a value, and calls it `n`.

## Files
```kin
start
    if not write_file("note.txt", "buy tea\nbuy milk\n")
        say "cannot write here"
        give
    if let text = read_file("note.txt")
        each line in text.lines()
            say "* {line}"
    else
        say "the file is gone"
```
| Function | What it does |
|---|---|
| `read_file(path)` | the text of a file, or `none` |
| `write_file(path, text)` | writes a file, `false` when it fails |
| `append_file(path, text)` | adds to the end |
| `list_dir(path)` | what is in a folder |
| `copy_file(from, to)` | copies a file |
| `read_bytes(path)`, `write_bytes(path, bytes)` | files that are not text, as numbers from 0 to 255: `data: [byte] = read_bytes(path) ?? []` |
| `file_exists(path)`, `delete_file(path)`, `rename_file(from, to)`, `make_dir(path)` | the rest |

## Pass it on with `?`
Often a function cannot do anything without the value. Then `?` ends it, and it gives `none` too:
```kin
to total(path: text) -> int?
    sum = 0
    each line in read_file(path)?.lines()
        sum += parse_int(line)?
    give sum

start
    if let n = total("prices.txt")
        say "together {n}"
    else
        say "no total: {error()}"
```
- The function must be able to give `none`, so its result has a question mark: `int?`.
- In `start` a `?` without a value stops the program and prints the line and the reason.
- When `-`, `(` or `[` comes after it, put brackets round it: `(parse_int(a)?) - 1`.

A function that says yes or no works too: `write_file(path, text)?` goes on only when it worked.

## Why did it fail?
`error()` tells the reason of the last failure:
```kin
start
    if read_file("nothing.txt") == none
        say error()
```
Your own functions give a reason with `error("...")`:
```kin
to age(t: text) -> int?
    n = parse_int(t) ?? error("`{t}` is not a number")
    if n < 0
        give error("nobody is {n} years old")
    give n

start
    each t in ["7", "x", "-3"]
        if let n = age(t)
            say n
        else
            say error()
```
- `value ?? error("why")` takes the value, or ends the function with this reason.
- `give error("why")` ends it at once. The function gives `none`, or `false` when its result is a `flag`.
- `age(t) ?? error("line 3: {error()}")` puts something before the reason of another function.
- In `start` the program stops and prints the line and the reason.
