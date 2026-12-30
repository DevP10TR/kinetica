# Several things at once
Three ways, from the simplest:

| You want | Use | What you get |
|---|---|---|
| the same work for every element of a list | `parallel(f, xs)` | a list of results, in the order of the list |
| something slow while the program goes on | `t = bg f(x)` | a task: `t.done`, `t.wait` |
| other programs or websites while the program goes on | `bg.run`, `bg.ask` | a number; its text comes in parts |

No variable is ever shared. Every task gets copies, so there are no locks and nothing can be spoiled by two tasks at the same moment.

## A list on all cores
```kin
to primes(from_: int, below: int) -> int
    n = 0
    each x in max(from_, 2)..below
        ok = true
        d = 2
        while d * d <= x and ok
            ok = x % d != 0
            d += 1
        if ok
            n += 1
    give n

to part(k: int, size: int) -> int
    give primes(k * size, (k + 1) * size)

start
    say parallel(part, [0, 1, 2, 3], 5000)
    say parallel(part, [0, 1, 2, 3], 5000).sum
```
```out
[669, 560, 525, 508]
2262
```
- The function gets one element, then the values that stand after the list.
- Cut large work into some more parts than there are cores. A part that takes less than 0.01 ms is not worth it.
- The function cannot have `mut` parameters, draw, or read input: E227 says so.

## One task in the background
```kin
to slow(n: int) -> int
    sleep(50)
    give n * n

start
    one = bg slow(3)
    say "going on"
    say one.wait
    many = [1, 2, 3].map(bg slow(it))
    say many.map(it.wait)
```
```out
going on
9
[1, 4, 9]
```
- `t.wait` waits and gives the result, as often as you ask. `t.done` never waits.
- The type of a task is `bg int`; a list of them is `jobs: [bg int] = []`.
- In an app ask `t.done` once in every frame. `t.wait` before that would freeze the window.
- When the program ends, its tasks end too. Wait for those that matter.
- An error in a task, such as a division by zero, stops the whole program and names the line.

## Other programs
```kin
start
    id = bg.run("echo hello")
    out = ""
    while bg.running(id)
        out += bg.read(id)
        sleep(5)
    out += bg.read(id)
    say out.trim, bg.code(id)
```
```out
hello 0
```
`bg.read` gives what is new, or `""`. `bg.stop(id)` ends the program with all that it started. `bg.ask("POST", url, headers, body)` asks a website the same way, and `bg.find(folder, word)` looks for a word in all files.

## What it costs
Starting a task and waiting for it costs a few thousandths of a millisecond. Lists and maps are not copied when a task begins, only when somebody changes them.
