# Functions
A function is a piece of a program with a name. You write it once and use it many times.
```kin
to with_tax(price: num, percent: num) -> num
    give price * (1.0 + percent / 100.0)

to greet(name: text)
    say "Hi {name}"

start
    greet("Ola")
    say "{with_tax(100.0, 23.0):.2}"
```
- Every parameter has a type: `price: num`.
- `-> num` says what comes back. A function that gives nothing back leaves it out.

## Changing what you were given
A function gets copies. When it should change the original, both sides say `mut`, so nobody is surprised:
```kin
to add_twice(mut xs: [int], n: int)
    xs.push(n)
    xs.push(n)

start
    numbers = [1]
    add_twice(mut numbers, 7)
    say numbers
```

## A function as a value
You can put a function into a variable, a list, a map or a thing, and give it to another function:
```kin
to plus(a: num, b: num) -> num
    give a + b
to times(a: num, b: num) -> num
    give a * b

to show(name: text, f: to(num, num) -> num)
    say "6 {name} 7 = {f(6.0, 7.0)}"

start
    actions = {"+": plus, "*": times}
    each name, f in actions
        show(name, f)
```

A small function needs no name: `to(a) a * 2`. When Kinetica cannot know the type, say it: `to(a: num) a * 2.0`.

## Functions that remember
A function sees the variables around it. It keeps the values that they had when it was made:
```kin
to adder(n: int) -> to(int) -> int
    give to(x) x + n

start
    add5 = adder(5)
    say add5(1), add5(10)

    steps = [add5, to(x) x * 2]
    each step in steps
        say step(3)
    say steps[1](4)
```
It can read these variables but not change them.

A longer one gets a name and stands inside of another function. It may call itself:
```kin
start
    prices = {"tea": 3, "milk": 2}
    to cost(what: text, count: int) -> int
        if count == 0: give 0
        give (prices.get(what) ?? 0) + cost(what, count - 1)
    say cost("tea", 4)
```

## Values you may leave out
```kin
to box(width: int, height: int = 1, mark: text = "#")
    each _ in 0..height
        say mark.repeat(width)

start
    box(5)
    box(5, 2)
    box(3, mark: "*")
```

## More than one result
```kin
to divide(a: int, b: int) -> (int, int)
    give a / b, a % b

start
    whole, rest = divide(17, 5)
    say "{whole} and {rest} left"
    whole, rest = rest, whole
    say whole, rest
```

The values also have places, counted from 0. The place is a plain number, not a variable:
```kin
start
    prices = [("tea", 3), ("milk", 1), ("bread", 2)]
    prices.sort(it[1])
    say prices[0][0]
```
```out
milk
```

## Several files
- `use shapes` at the top of a file reads `shapes.kin` from the same folder. Then you can call its functions.
- `use lib/shapes` reads it from the folder `lib`, `use ../shapes` from the folder above.
- Two files may use the same names. A name means the one of its own file first; `shapes.area(x)` says which one you want.
- A name that begins with `_`, like `to _step(n: int)`, belongs to its own file; no other file can use it.

## Functions for any type

A capital letter in the parameters stands for any type. Every call finds out what it is, and the compiler makes a separate fast function for it.

```kin
to keep(xs: [T], ok: to(T) -> flag) -> [T]
    out: [T] = []
    each x in xs
        if ok(x)
            out.push(x)
    give out

start
    say keep([1, 2, 3], to(x) x > 1)
    say keep(["a", "bb"], to(x) x.len() == 1)
```

If the body does something that a type cannot do, the error shows the line in the body and the types of the call.
