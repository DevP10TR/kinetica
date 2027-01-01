# Several things at once
Three ways, from the simplest:

| You want | Use | What you get |
|---|---|---|
| the same work for every element of a list | `parallel(f, xs)` | a list of results, in the order of the list |
| something slow while the program goes on | `t = bg f(x)` | a task: `t.done`, `t.wait`, `t.stop` |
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

## Waiting only for some time, and stopping
```kin
to count_up(n: int) -> int
    done = 0
    while done < n
        sleep(10)
        done += 1
    give done

start
    quick = bg count_up(2)
    slow = bg count_up(100000)
    say quick.wait(5000) ?? -1
    say slow.wait(50) ?? -1
    slow.stop
    say slow.wait(5000) == none, error()
```
```out
2
-1
true the task was stopped
```
- `t.wait(ms)` waits at most so many milliseconds. It gives `T?`: `none` when the task is still busy, and it goes on. For a task without a result it gives `true` or `false`.
- `t.stop` asks the task to end and does not wait for it. The task ends at the next round of one of its loops, when a function calls itself, or in the middle of a `sleep`.
- What takes long without a loop of your own ends first: `web.get`, `process.run`, `parallel`. Then the task stops.
- A stopped task has no result. `t.wait(ms)` gives `none`, and `error()` says why. `t.wait` without a time stops the program with R15, unless the task gives a `T?` or nothing.
- A task that has ended already keeps its result; `t.stop` does nothing then.
- Whatever the task was writing stays half done, for example a file. Let such a task look at something itself and end in peace.
- Some memory of a stopped task may stay in use until the program ends. Do not stop thousands of tasks with large lists in them.
- Only programs with `.stop` in them look for it in loops of tasks. All others lose no speed.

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

## Programs on several computers
With `net` programs talk to each other: online games, chats, servers of your own. A message is one line of text. One program waits, the others connect:
```kin
to answer(id: int)
    while let line = net.line(id)
        net.send(id, "you said {line}\n")
    net.close(id)

to wait_for_all()
    if let door = net.listen_all(7777)
        while let id = net.accept(door)
            bg answer(id)
    else: say error()

start
    if args().first == "host": wait_for_all()
    else if let id = net.open("127.0.0.1", 7777)
        net.send(id, "hello\n")
        say net.line(id) ?? "gone"
```
`net.listen` lets in only programs of this computer, `net.listen_all` those of others too. [Online games](26_online.md) and `kin learn net` have a small game for several players. Nothing is encrypted, so send no passwords.

## What it costs
Starting a task and waiting for it costs a few thousandths of a millisecond. Lists and maps are not copied when a task begins, only when somebody changes them.
