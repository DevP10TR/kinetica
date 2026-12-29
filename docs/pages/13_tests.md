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

## In VS Code
The file `kinetica.vsix` from the page of the releases teaches VS Code Kinetica. Open Extensions, then `...`, then "Install from VSIX".
- Mistakes are marked while you write, and `Ctrl` with `.` repairs those that have one clear repair.
- Click left of a line number to stop there, then press `F5`. Values are shown next to the program.
