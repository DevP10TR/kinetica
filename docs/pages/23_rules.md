# The rules of the language
The other pages teach. This one says exactly what is true, for the moments when you must be sure. The rules here are checked by tests with every release.

## How a program is written
- A file is UTF-8 text and ends with `.kin` or `.kinx`.
- A line is one statement. Inside of `( )`, `[ ]` and `{ }` it may go on in the next line.
- A block is indented deeper than the line it belongs to. All its lines begin at the same place. Four spaces or one are both fine, tabs are not.
- A block of one statement may stand behind `:` on the same line.
- `#` begins a comment that goes to the end of the line.
- Names have letters, digits and `_`, and do not begin with a digit. Big and small letters are different.
- These words can never be names: `if else while for in return break continue and or not true false none let mut const fn struct`.

## What stands in a file
| Line | Meaning |
|---|---|
| `use shapes` | everything of `shapes.kin` |
| `const LIMIT = 3` | a value that never changes: numbers, text, flags, and lists, maps and things of them |
| `thing Point(x: int, y: int = 0)` | data with fields |
| `kind Shape(Dot, Circle(r: num))` | one of several cases |
| `to area(w: int, h: int) -> int` | a function |
| `start` | here the program begins |
| `test "adds"` | runs with `kin test` |

Their order does not matter: a function may use one that stands below. A name exists once in its file. When several files have it, the one of the same file is meant, then the one of a file that this file uses; if there are two, `shapes.area` says which. A name that begins with `_` can only be used in its own file.

## Types
| Type | Values |
|---|---|
| `int` | whole numbers from -9223372036854775808 to 9223372036854775807 |
| `uint` | whole numbers from 0 to 18446744073709551615 |
| `byte` | whole numbers from 0 to 255; one byte in a list. Every calculation with it is one with `int` |
| `i16`, `u16`, `i32`, `u32` | whole numbers with 2 and 4 bytes, `u` without a sign; every calculation with them is one with `int` |
| `f32` | fractions with 32 bits, about 7 exact digits; every calculation with it is one with `num` |
| `num` | fractions with 64 bits (IEEE 754), about 15 exact digits |
| `flag` | `true` and `false` |
| `text` | letters of Unicode; it never changes, `+=` makes a new one |
| `[T]` | a list |
| `{K: V}` | a map; a key is anything but a `num`, a map or a function |
| `{T}` | a set: every value once, in the order in which it came |
| `(A, B)` | several values together: `p = (1, "a")`, `n, s = p` |
| `T?` | a T or `none` |
| `to(A, B) -> R` | a function |
| `bg T` | work in the background that gives a T |
| your things and kinds | what you wrote |

- A variable has one type from its first value to its end.
- No value changes its type by itself. A number that you write in the program, such as `1`, takes the type its place needs; a variable does not.
- `int(x)` cuts the fraction off. `int(x)` and `uint(x)` stop the program when the number does not fit.

## Variables
- The first `x = 1` makes the variable. It lives to the end of its block.
- `b = a` copies, also lists, maps and things with all in them. A change of `b` never changes `a`. Copying costs little: the computer copies only when one of the two is changed.
- Parameters, loop variables and names from `if let` cannot be changed.
- A function changes a value of its caller only when both say `mut`. The same variable cannot be given to two `mut` parameters.
- There are no global variables, only `const`.

## Numbers
- A number that does not fit into a `byte`, `i16`, `u16`, `i32` or `u32` stops the program with R04; `n & 255` cuts it. An `f32` is rounded to the nearest one.
- The fields of a thing with only numbers and flags lie in memory as in a `struct` of C.
- A result that does not fit into `int` or `uint` stops the program with R01. Numbers never wrap around.
- `/` of whole numbers cuts off the fraction: `-7 / 2` is `-3`. `%` has the sign of the left number: `-7 % 2` is `-1`. A zero on the right stops the program with R02.
- Fractions follow IEEE 754: `1.0 / 0.0` is infinite, and a `num` that is no number is not equal to itself.
- `<<` and `>>` move by 0 to 63 bits; `>>` of an `int` keeps the sign.

## Order of operators
From the strongest to the weakest. In one row they go from left to right.

| Operators | |
|---|---|
| `f(x)  x.f  xs[i]  f()?` | |
| `-x  ~x` | |
| `*  /  %` | |
| `+  -` | |
| `<<  >>` | |
| `&` | |
| `^` | |
| a single upright line | bits: or |
| `==  !=  <  <=  >  >=  is  is not` | cannot follow one another |
| `not` | |
| `and` | |
| `or` | |
| `??` | `x ?? 1 == 1` is `x ?? (1 == 1)`: use brackets |
| `c ? a : b` | |

- Values are computed from left to right.
- `and`, `or`, `??` and `c ? a : b` compute only what they need.
- `==` compares everything inside of lists, maps, things and kinds. `<` works for numbers and text. Text is compared by the numbers of its letters in Unicode, so `"Z" < "a"`.

## Loops and choices
- `if`, `while` and `c ? a : b` need a `flag`; a number or a list is not one.
- `0..5` leaves out the 5, `0..=5` has it. When the end is smaller than the beginning, the loop does nothing.
- `each x in xs` goes over the list as it was when the loop began.
- A map gives its keys in the order in which they were added. A new value for an old key does not move it.
- `match` takes the first case that fits. For a kind all cases must be there, or `else`; for numbers and text always `else`.

## Lists, maps and text
- The first place is 0. A place that does not exist stops the program with R03, a key that does not exist with R08. `get`, `first`, `last` and `find` give `none` instead.
- `xs[a..b]` never stops the program: it is cut to what is there.
- The length of a text is the number of its Unicode letters, not of its bytes.

## Functions
- Every way through a function with `->` ends with `give`, or in a loop without an end.
- Values without a name come first, then those with a name. A parameter with `=` may be left out.
- `x.f(a)` is `f(x, a)`.
- A function inside of a function sees the variables around it as they were when it was made, and cannot change them.
- A big letter as a type, as in `to first(xs: [T]) -> T?`, stands for any type. Every call makes clear which one.

## Errors
There are no exceptions.

- A mistake that the checker sees has a code with E. Such a program does not start at all.
- What can fail in a good program gives `T?`: reading a file, finding, `parse_int`. `f()?` takes the value, or ends the function with `none`. `x ?? error("why")` takes the value or ends the function with a reason, `give error("why")` ends it; `error()` tells the last reason.
- A mistake that shows only while the program runs has a code with R. The program stops, tells the file, the line and the column, and ends with exit code 1. It cannot be caught. In a website it ends only the visitor who caused it.

## Several things at once
- `parallel` and `bg` get copies of their values. No two of them see the same variable, so none can disturb another. Only `shared` keeps values for all, for websites.
- What they print may come in any order; what `parallel` gives has the order of the list.
- When the program ends, everything in the background ends too.

## Memory
A value goes away when nothing uses it any more, at that moment, without pauses. It cannot be used after that, and nothing outside of a list can be read. Only functions from a `.dll` are outside of these rules.

## What stays the same
From version 0.9 on the words and rules of this page are frozen: new things may come, but a program that works will go on working through all versions 1.x. If a mistake must be corrected in a way that programs notice, `kin convert` rewrites them. Not frozen are the words of messages, how fast something is, and what `kin learn` prints.
