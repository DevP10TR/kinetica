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
