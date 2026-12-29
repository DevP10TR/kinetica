# habits: what to write instead of Python, Rust or JavaScript
keys: habits habit python rust javascript typescript java differences instead migrate translate port nawyki różnice przepisz zamiast
| Write | Not |
|---|---|
| `if x > 0` and an indented block, or `if x > 0: give 1` | `{ }`, `:` with a block below |
| `x = 1`, later `x += 1` | `let x`, `var x`, `mut x = 1`, `x++` |
| `to f(n: int) -> text` | `def`, `function`, a parameter without a type |
| `add(mut xs)` when the function changes `xs` | `&mut xs`, or expecting it to change by itself |
| `none`, `maybe ?? 0`, `if let x = maybe` | `null`, `None`, `unwrap()`, `try` |
| `each i in 0..xs.len()` | `range(len(xs))`, `enumerate(xs)` |
| `each key, value in m` | `m.items()` |
| `xs.len`, `s.upper`, `xs.empty` | `len(xs)`, `s.length`, `xs.len() == 0` |
| `xs.push(x)` | `xs.append(x)` |
| `s.trim`, `s.contains("a")` | `strip()`, `"a" in s` |
| `key is "up" or "w"`, `is not` | `key == "up" or key == "w"`, `key in ("up", "w")` |
| `s[..3]`, `s[2..]`, `s.chars[i]` | `s[:3]`, `s[i]` |
| `"{name}: {price:.2}"` | `f"..."`, `+ str(x)`, `format()` |
| `num(n) / 2.0` | `n / 2.0` with an integer variable `n` |
| `a and b`, `not a` | `&&`, `!a` |
| `Point(x: 1.0, y: 2.0)`, `Point(x, y)` from variables x and y | `Point(1.0, 2.0)`, `new Point` |
| `to move(mut p: Point)`, called `p.move()` | `class`, `self` |
| `a, b = f()`, `-> (int, text)` | `tuple`, `Tuple[int, str]` |
| `x: Config? = json.read(text)` | `json.loads(text)` |
| `a > b ? a : b` | `a if a > b else b` |
| `xs.filter(it > 2).map(f)` | `[f(x) for x in xs if x > 2]` |
| `xs.sort(it.price)`, `xs.sum` | `sorted(xs, key=lambda p: p.price)`, `sum(xs)` |
| `match x` with indented cases and `else` | `case`, `_`, `=>`, `switch` |
| `kind Color` with a case on each line | `class Color(Enum)`, text like `"red"` |
| `read_file(path)` gives `text?`: check it | `open(path)`, exceptions |

`b = a` copies lists, maps and things; changing `b` leaves `a` alone.
