# Short and readable
A program can be written with fewer signs. It means exactly the same, and an AI model pays for every sign it reads or writes, so this is the form it should use. You can turn one into the other at any time.

| Command | What it does |
|---|---|
| `kin short main.kin` | shows the program with the fewest signs |
| `kin nice main.kin` | shows it easy to read |
| `kin short main.kin -w` | writes it to the file; the same for `nice` |

Comments stay. If the result were a different program, you would get an error and not the program.

## The same thing, shorter

| Short | Long |
|---|---|
| `if x < 0: give 0` | `if x < 0` and `give 0` on the next line |
| `x > 0 ? "yes" : "no"` | `if` and `else` in four lines |
| `s[2..5]`, `s[2..]`, `s[..5]` | `s.slice(2, 5)` and so on |
| `xs.len`, `s.upper` | `xs.len()`, `s.upper()` |
| `xs.empty` | `xs.len() == 0` |
| `key is "up" or "w"` | `key == "up" or key == "w"` |
| `key is not "up" or "w"` | `not (key == "up" or key == "w")` |
| `xs.filter(it > 2)` | `xs.filter(to(x) x > 2)` |
| `Point(x, y)` | `Point(x: x, y: y)` |
| `thing Point(x: int, y: int = 0)` | a line for every field |
| `kind Color(Red, Mix(a: int))` | a line for every case |

```kin
thing Point(x: int, y: int = 0)

to sign(n: int) -> text
    if n < 0: give "minus"
    give n > 0 ? "plus" : "zero"

start
    x = 3
    xs = [4, 1, 3]
    say Point(x), sign(-2), sign(0)
    say xs.len, xs[1..], xs.filter(it > 2), "kinetica"[..3]
    word = "up"
    if word is "up" or "down": say "a direction"
```

- After `:` comes one action. Two actions need a block below, without `:`.
- An `else` after a one-line `if` stands on the next line.
- `it` is the value that the function gets. Inside another `filter` or `map` it is the value of the inner one.
- One space is enough for a block, and signs need no spaces round them: `x=a*2`.

## One function at a time

| Command | What it does |
|---|---|
| `kin read main.kin` | the list of what is in the file |
| `kin read main.kin total` | shows the function `total` |
| `kin edit main.kin` | puts the functions you give as input in the place of the old ones, adds new ones, and checks the file |
| `kin edit main.kin drop total` | takes `total` out |

If the new function has a mistake in its writing, the file stays as it was.
