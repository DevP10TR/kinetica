# Coming from Python
## The same thing in both
| Python | Kinetica |
|---|---|
| `def f(n):` | `to f(n: int) -> int` |
| `if x > 0:` | `if x > 0` |
| `elif` | `else if` |
| `range(10)` | `0..10` |
| `len(xs)` | `xs.len()` |
| `xs.append(x)` | `xs.push(x)` |
| `[f(x) for x in xs if x > 2]` | `xs.filter(to(x) x > 2).map(f)` |
| `sorted(xs, key=lambda p: p.price)` | `xs.sort(to(p) p.price)` |
| `sum(xs)`, `max(xs)` | `xs.sum()`, `xs.max()` |
| `f"{name}: {price:.2f}"` | `"{name}: {price:.2}"` |
| `d.get(k, 0)` | `d.get(k) ?? 0` |
| `for k, v in d.items():` | `each k, v in d` |
| `class` with data | `thing` |
| `class Color(Enum)` | `kind Color` |
| `match x: case 1:` | `match x`, then `1` |
| `return a, b`, `x, y = f()` | the same, with `-> (int, text)` |
| `def f(a, b=1):` | `to f(a: int, b: int = 1)` |
| `self.name`, `task.finish()` | `t.name`, `task.finish()` |
| `json.loads`, `json.dumps` | `x: T? = json.read(text)`, `json.write(x)` |
| `re.findall(r"\d+", s)` | `s.find_all(r"\d+")` |
| `requests.get(url).text` | `web.get(url)` |
| `datetime.now().strftime(...)` | `time.text(time.now(), "DD.MM.YYYY")` |
| `assert`, `pytest` | `expect`, `kin test` |
| `None` | `none`, only where the type has `?` |
| `try` / `except` | `if let`, `??`, `f()?` |
| `multiprocessing` | `parallel(f, xs)`, `bg f(x)` |
| `pip install` | not needed for windows, websites, 3D |
| `pyinstaller` | `kin build` |

## What Kinetica does better
- Mistakes are found before the program runs, with a repair where possible.
- A program is one small `.exe`. The other person installs nothing.
- Speed close to C++ and Rust in our tests, without a second language for the slow parts.
- Windows, websites, 3D and terminal programs without choosing a library.

## What Python can do and Kinetica cannot yet
Kinetica is young. Not everything that works in Python works here. This list is honest and will get shorter.

| Missing | What you can do now |
|---|---|
| XML | patterns |
| time zones other than your own | add the hours yourself |
| changing single dots of a picture | `draw.picture` shows it, `draw` paints over it, `draw.save` keeps it |
| sound | nothing yet |
| a function that changes the variables around it (`nonlocal`) | it can read them; give back the new value |
| tuples as values in lists and maps | a thing |
| exact decimals | count money in cents, as `int` |
| a debugger, support in editors | `kin check`, `kin test`, `say` |
| the 500,000 packages of Python, such as numpy or pytorch | start a Python program with `process.run` |
| Linux and Mac | only Windows for now |
