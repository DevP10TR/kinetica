# Tests: does it still work?
A test checks your functions. You run all of them after every change, and you know at once what broke.
```kin
to initials(name: text) -> text
    give name.split(" ").map(to(w) w.slice(0, 1).upper()).join("")

test "takes the first letters"
    expect initials("ann lee") == "AL"
    expect initials("bo") == "B"

start
    say initials("ola nowak")
```
- `kin test main.kin` runs them and prints `OK 1 tests`.
- When something is wrong, it says where, what you expected and what came out.
- `kin run` and `kin build` leave tests out, so they cost nothing.

## Random values
You try the values that you think of. Mistakes sit where nobody thinks of. Give a test values, and it runs 100 times with random ones, first small, then larger:
```kin
to largest(v: [int]) -> int
    most = v[0]
    each x in v
        if x > most: most = x
    give most

test "nothing is larger"(v: [int])
    if v.empty: give
    expect v.all(it <= largest(v))
```
Had `most` begun with 0, you would read what broke it: `with v=[-1]`. Every type works, also your own things, kinds and maps. The values are the same every time; `kin test main.kin --rounds 5000` tries more.

## Time and internet that a test makes up
```kin
to rate() -> num?
    t = web.get("https://bank.example/rate")?
    give parse_num(t)

test "reads the rate"
    test.web("https://bank.example/rate", 200, "4.25")
    expect rate() == 4.25
    test.web("https://bank.example/*", 0, "")
    expect web.get("https://bank.example/other") == none
    expect test.asked().len == 2

test "a day goes by at once"
    test.time("2026-12-31 10:00")
    sleep(24 * 60 * 60 * 1000)
    expect time.text(time.now(), "DD.MM.YYYY") == "01.01.2027"
```
- After `test.time` the clock stands still, and only `sleep` moves it, without waiting.
- After `test.web` nothing goes to the internet. The status 0 means that there is no connection. An address without an answer fails and says so.
- `test.asked()` lists what your program asked for.
- Every test begins with the real time and the real internet again.

## What no test runs
`kin test main.kin --lines` tells it for every file: `main.kin 92%, not run: 14 20-23`. A line counts as run when all of it has run. `start` and the tests themselves are left out.

## Warnings
`kin check` also tells what does nothing: code after `give`, a value that nobody reads, `x == x`, a function that nobody calls. These have the letter W and stop no program. A name that begins with `_` is left alone.

## Look inside a running program
`kin debug` stops a program before a line, so you see what is in every variable.
```text
kin debug main.kin 4
```
It stops before line 4 and waits. Press Enter to run one line. Write the name of a variable to see all of it.

| Write | It does |
|---|---|
| Enter | runs this line and stops at the next one |
| `in` | goes into the function that is called |
| `out` | goes on until the function ends |
| `go` | goes on to the next stop |
| `stop 12` | also stops before line 12 |
| `all` | shows every variable |
| `calls` | shows which function called which |
| `quit` | ends the program |

- Without a number it stops at the first line.
- Words for your program come after `--`, as in `kin debug main.kin 4 -- notes.txt`.

## What takes the time
`kin time` runs a program and then tells where the time went. So you make the right place faster, and do not guess.
```text
kin time main.kin
```
```text
1.18 s
 self   all      calls  function
  84%  100%          1  start main.kin:3
  16%   16%  238617778  f main.kin:1
 self   line
  84%   main.kin:5  s=(s+f(s))%1000
```

- `self` is the time in the function itself, `all` also counts the functions that it calls.
- `calls` tells how often the function was called.
- Waiting counts too, for the line that waits.
- A program that does not end, such as a game or a website, tells it when you press `Ctrl` with `C` or close it.
- Words for your program come after the name: `kin time main.kin notes.txt`.

## In VS Code
The file `kinetica.vsix` from the page of the releases teaches VS Code Kinetica. Open Extensions, then `...`, then "Install from VSIX".
- Mistakes are marked while you write, and `Ctrl` with `.` repairs those that have one clear repair.
- Click left of a line number to stop there, then press `F5`. Values are shown next to the program.
