# Kinds and match
A kind is a list of the only possibilities. An order is new, or sent, or cancelled, and nothing else.
```kin
kind Order
    New
    Sent(day: text)
    Cancelled(why: text)

to describe(o: Order) -> text
    match o
        New
            give "we are packing it"
        Sent(day)
            give "it left on {day}"
        Cancelled(why)
            give "cancelled: {why}"

start
    orders = [Order.New, Sent("Monday"), Cancelled("too late")]
    each o in orders
        say describe(o)
```
- Every case is on its own line. A case can carry values, like the day.
- `match` looks which case it is and gives you the values.
- **If you forget a case, `kin check` tells you which one.** When you add a case next month, it shows every place that has to change.

Why not simply use the text `"sent"`? Because `"snet"` is also a text, and nobody would notice.

`Order.New` is the full name of a case. `New` alone is enough when only one kind has it, or when the type is clear.

## Cases inside cases
```kin
kind Calc
    Number(value: num)
    Add(a: Calc, b: Calc)
    Times(a: Calc, b: Calc)

to result(c: Calc) -> num
    match c
        Number(v)
            give v
        Add(a, b)
            give result(a) + result(b)
        Times(a, b)
            give result(a) * result(b)

start
    say result(Add(Number(2.0), Times(Number(3.0), Number(4.0))))
```

## A result or a reason
A kind can be for any type too:
```kin
kind Result
    Good(value: T)
    Wrong(why: text)

to half(n: int) -> Result(int)
    if n % 2 == 1
        give Wrong("{n} is odd")
    give Good(n / 2)

start
    each n in [3, 4]
        match half(n)
            Good(v): say v
            Wrong(w): say w
```
