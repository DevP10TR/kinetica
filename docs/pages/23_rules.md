# The rules of the language
The other pages teach. This one says exactly what is true, for the moments when you must be sure. Every rule has a number, and every number has a test that runs with every release: `docs/rules.kin` and `docs/rules.txt`. A new rule gets a new number; no number ever means something else.

## 1. How a program is written
- **1.1** A file is text in UTF-8. Its name ends with `.kin` or `.kinx`.
- **1.2** A line is one statement. Inside of `( )`, `[ ]` and `{ }` it may go on in the next line.
- **1.3** A block is indented deeper than the line it belongs to. All its lines begin at the same place. Four spaces or one are both fine.
- **1.4** Tabs are no indentation.
- **1.5** A block of one statement may stand behind `:` on the same line.
- **1.6** `#` begins a comment that goes to the end of the line.
- **1.7** Names have letters, digits and `_`, and do not begin with a digit. Big and small letters are different.
- **1.8** These words can never be names: `if else while for in return break continue and or not true false none let mut const fn struct`.
- **1.9** Letters that cannot be seen or that turn the direction of a line are refused, also in comments. So is a name that mixes Latin letters with others that only look like them.

## 2. What stands in a file
| Line | Meaning |
|---|---|
| `use shapes` | everything of `shapes.kin` |
| `const LIMIT = 3` | a value that never changes |
| `type Month = int if it >= 1 and it <= 12` | numbers or texts that fit a condition |
| `thing Point(x: int, y: int = 0)` | data with fields |
| `kind Shape(Dot, Circle(r: num))` | one of several cases |
| `to area(w: int, h: int) -> int` | a function |
| `start` | here the program begins |
| `test "adds"` | runs with `kin test` |

- **2.1** Nothing else stands at the left edge of a file.
- **2.2** The order does not matter: a function may use one that stands below.
- **2.3** A name exists once in its file. Only functions may share one, when the types of their first parameters differ.
- **2.4** A program begins at `start` and ends when `start` ends. `start` and the tests of a file that is used do not run.
- **2.5** A `const` is a number, a text, a flag, or a list, map or thing of them. Nothing can change it.
- **2.6** A function, variable or constant of a program cannot be called like one of these: `say abs min max sqrt floor len parallel append_file args ask bits_num bytes_text clock copy_file current_dir delete_file exit file_exists file_size file_time from_url join_path list_dir make_dir num_bits parent_dir parse_int parse_num program_path random read_bytes read_file rename_file sleep write_bytes write_file`. This list never grows.
- **2.7** All other names of the language are free. What the program defines comes before what the language has: with an own `to upper(s: text)`, `s.upper` means that one, as long as its parameters fit; inside of itself `upper` means the one of the language. So a word that comes with a later version never changes a program that works.

## 3. Several files
- **3.1** `use shapes` reads `shapes.kin` from the folder of this file, `use lib/shapes` from `lib`. What stands in it can be called `area` or `shapes.area`.
- **3.2** When several files have a name, the one of the same file is meant, then the one of a file that this file uses. If there are two, the program must say which: `shapes.area`.
- **3.3** A name that begins with `_` can only be used in its own file.
- **3.4** Every file is read once. Two files may use each other.

## 4. Types
| Type | Values |
|---|---|
| `int` | whole numbers from -9223372036854775808 to 9223372036854775807 |
| `uint` | whole numbers from 0 to 18446744073709551615 |
| `num` | fractions with 64 bits (IEEE 754), about 15 exact digits |
| `byte` | whole numbers from 0 to 255 |
| `i16`, `u16`, `i32`, `u32` | whole numbers with 2 and 4 bytes, `u` without a sign |
| `f32` | fractions with 32 bits, about 7 exact digits |
| `flag` | `true` and `false` |
| `text` | letters of Unicode |
| `[T]` | a list |
| `{K: V}` | a map |
| `{T}` | a set: every value once |
| `(A, B)` | several values together: `p = (1, "a")`, `n, s = p` |
| `T?` | a T or `none` |
| `to(A, B) -> R` | a function |
| `bg T` | work in the background that gives a T |
| your things, kinds and types | what you wrote |

- **4.1** The numbers of a type have exactly these limits.
- **4.2** A variable has one type from its first value to its end.
- **4.3** No value changes its type by itself. A number that you write in the program, such as `1`, takes the type its place needs; a variable does not.
- **4.4** `int(x)` and `uint(x)` cut the fraction off, and stop the program with R04 when the number does not fit.
- **4.5** `byte`, `i16`, `u16`, `i32`, `u32` and `f32` are types of places: of fields, lists and variables. What is read from them is an `int` or a `num`, so every calculation is one with those.
- **4.6** A number that does not fit into such a place stops the program with R04; `n & 255` cuts it. An `f32` is rounded to the nearest one.
- **4.7** A `type` with a condition is a type of places too. A value is checked when it is put there: one that stands in the program before it starts (E214), others with R18. What is read from it is an ordinary value.
- **4.8** A key of a map and a value of a set can be anything but a `num`, a map or a function.
- **4.9** A `T?` is no T. It becomes one with `if let`, `??` or `?`.
- **4.10** Two things with the same fields are two different types.

## 5. Variables
- **5.1** The first `x = 1` makes the variable. It lives to the end of its block.
- **5.2** `b = a` copies, also lists, maps and things with all in them. A change of `b` never changes `a`. Copying costs little: the computer copies only when one of the two is changed.
- **5.3** Parameters, loop variables and names from `if let` cannot be changed.
- **5.4** A function changes a value of its caller only when both say `mut`. The same variable cannot be given to two `mut` parameters.
- **5.5** There are no global variables, only `const`.
- **5.6** The type of a variable must be clear from its first value, or written: `xs: [int] = []`.

## 6. Numbers
- **6.1** A result that does not fit into `int` or `uint` stops the program with R01. Numbers never wrap around.
- **6.2** `/` of whole numbers cuts off the fraction: `-7 / 2` is `-3`. `%` has the sign of the left number: `-7 % 2` is `-1`. A zero on the right stops the program with R02.
- **6.3** Fractions follow IEEE 754: `1.0 / 0.0` is infinite, and a `num` that is no number is not equal to itself.
- **6.4** `<<` and `>>` move by 0 to 63 bits, others stop with R12. `>>` of an `int` keeps the sign.
- **6.5** `0xff`, `0b11` and `1_000` are whole numbers; a number with a point is a `num`.
- **6.6** A `num` as text has as many digits as it needs to be read again without a change, and a point, `5.0`, or a power of ten, `1e21`, so that it is never taken for a whole number. `{x:.2}` rounds to two digits. `round` goes away from zero at the half.

## 7. Operators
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

- **7.1** Operators hold their values in the order of this table.
- **7.2** Comparisons cannot be chained: `a <= x and x <= b`.
- **7.3** Values are computed from left to right.
- **7.4** `and`, `or`, `??` and `c ? a : b` compute only what they need.
- **7.5** `==` compares everything inside of lists, maps, things and kinds.
- **7.6** `<` works for numbers and text. Text is compared by the numbers of its letters in Unicode, so `"Z" < "a"`.
- **7.7** `x is a or b` is true when x equals one of them; `x is not a or b` when it equals none.

## 8. Loops and choices
- **8.1** `if`, `while` and `c ? a : b` need a `flag`; a number or a list is not one.
- **8.2** `0..5` leaves out the 5, `0..=5` has it. When the end is smaller than the beginning, the loop does nothing. Both ends are computed once.
- **8.3** `each x in xs` goes over the list as it was when the loop began.
- **8.4** `match` takes the first case that fits. For a kind all cases must be there, or `else`; for numbers and text always `else`.
- **8.5** `break` ends the innermost loop, `continue` goes on with its next round.

## 9. Lists, maps and text
- **9.1** The first place is 0. A place that does not exist stops the program with R03, a key that does not exist with R08. `get`, `first`, `last` and `find` give `none` instead.
- **9.2** `xs[a..b]` never stops the program: it is cut to what is there.
- **9.3** The length of a text is the number of its Unicode letters, not of its bytes.
- **9.4** A text never changes; `+=` makes a new one.
- **9.5** Maps and sets keep the order in which their keys were added. A new value for an old key does not move it.
- **9.6** `sort` leaves equal values in the order they had.

## 10. Things and kinds
- **10.1** A thing is made with all its fields by name; one with `=` may be left out. Names of variables that are called like the fields are enough: `Point(x, y)`.
- **10.2** A kind is exactly one of its cases. What a case holds is only reached through `match`.
- **10.3** A thing cannot contain itself, except in a list, a map or a `T?`.
- **10.4** A thing with only numbers and flags lies in memory as a `struct` of C: each field at a multiple of its own size, in the order of the program, and the whole is a multiple of its largest field. `flag` and `byte` have 1 byte, `i16` and `u16` 2, `i32`, `u32` and `f32` 4, all others 8.

## 11. Functions
- **11.1** Every way through a function with `->` ends with `give`, or in a loop without an end.
- **11.2** Values go to the parameters in their order, or by name: `f(b: 1, a: 2)`. None gets two. A parameter with `=` may be left out.
- **11.3** `x.f(a)` is `f(x, a)`.
- **11.4** A function inside of a function sees the variables around it as they were when it was made, and cannot change them.
- **11.5** A big letter as a type, as in `to first(xs: [T]) -> T?`, stands for any type. Every call makes clear which one.
- **11.6** A value that nobody uses is a mistake: `3 + 4` alone on a line. What a function gives may be left.
- **11.7** Functions may call themselves. Too many calls inside of calls stop the program with R05.

## 12. Errors
There are no exceptions.

- **12.1** A mistake that the checker sees has a code with E. Such a program does not start at all.
- **12.2** What can fail in a good program gives `T?`: reading a file, finding, `parse_int`. `f()?` takes the value, or ends the function with `none`; in `start` it stops the program with R13.
- **12.3** `x ?? error("why")` takes the value or ends the function with a reason, `give error("why")` ends it; `error()` tells the last reason.
- **12.4** A mistake that shows only while the program runs has a code with R. The program stops, tells the file, the line and the column, and ends with exit code 1. What it printed before is there. Nothing in the program can catch it.
- **12.5** In a website such a mistake ends only the visitor who caused it.

## 13. Several things at once
- **13.1** `parallel` and `bg` get copies of their values. No two of them see the same variable, so none can disturb another. Only `shared` keeps values for all, for websites.
- **13.2** What they print may come in any order; what `parallel` gives has the order of the list.
- **13.3** When the program ends, everything in the background ends too.

## 14. Memory
- **14.1** A value goes away when nothing uses it any more, at that moment, without pauses.
- **14.2** It cannot be used after that, and nothing outside of a list can be read. Only functions from a `.dll` are outside of this rule.

## 15. Rights
- **15.1** `kin run --only files` and the like limit a program before it starts (E127), and its paths while it runs (R17).

## What stays the same
From version 0.9 on the words and rules of this page are frozen: new things may come, but a program that works will go on working through all versions 1.x. If a mistake must be corrected in a way that programs notice, `kin convert` rewrites them. The programs of all versions since 0.9 are tried again with every release (`tests/old.kin`). Not frozen are the words of messages, the exact dots of a picture, how fast something is, and what `kin learn` prints.
