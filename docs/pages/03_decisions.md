# Decisions
## if
```kin
start
    age = parse_int(ask("Your age: ")) ?? 0
    if age >= 18
        say "welcome"
    else if age > 0
        say "come back later"
    else
        say "that is not an age"
```
Comparisons are `== != < <= > >=`. Join them with `and`, `or`, `not`.

One `=` gives a value, two `==` compare.

## match
When one value has many possible answers, `match` is shorter and clearer:
```kin
start
    day = 6
    match day
        1..=5
            say "work"
        6, 7
            say "weekend"
        else
            say "there is no such day"
```
- `1..=5` means from 1 to 5. `1..5` would stop before 5.
- `6, 7` means either of them.
- `else` is for everything that is left. Numbers and text always need it, so no value is ever forgotten.

`match` is even better together with your own list of possibilities: see the page about kinds.
