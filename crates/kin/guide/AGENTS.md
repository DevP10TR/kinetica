# Kinetica project

Kinetica (`.kin`, scripts `.kinx`) has its own words. It is not in your training: follow this file.

```kin
thing Item(name:text,price:num)

to total(items:[Item])->num
 sum=0.0
 each item in items:sum+=item.price
 give sum

start
 items=[Item(name:"tea",price:2.5)]
 items.push(Item(name:"milk",price:1.25))
 say "total: {total(items):.2}"
```

- Write short: 1 space per level, none round signs, one-line bodies `if x<0:give 0`; a block below has no `:`.
- `c ? a : b`, `s[2..5]`, `xs.len`, `xs.empty`, `k is "a" or "b"`, `xs.filter(it>2)`, `Point(x,y)` from variables x and y.
- No `let`, classes, exceptions or null. `x.f(a)` calls your `f(x, a)`.
- Types: `int uint num flag text [T] {K: V} T?`. `none`: empty `T?`.
- Optional: `if let x = maybe`, `maybe ?? 0`, or `f()?`: no value ends it with `none`.
- One letter: `cs=s.chars`, then `cs[i]`. `const` holds any value.
- `b = a` copies. A function changes an argument only with `mut`, in both places: `to add(mut xs: [int])`, `add(mut xs)`.
- `use lib/shapes` reads `lib/shapes.kin`.
- `and or not`, `else if`, `each i in 0..n`, `repeat 3`, `while`, `ask "Name? "`. `kind` and `match`: `kin learn kinds`.
- Background: `t=bg f(x)`, `t.wait`. `kin learn kui` (apps), `web`, `draw`, `world` (3D), `process`, `data` (JSON), `pattern`, `test`.
- These exist: `random(1, 6)`, `clock()`, `min max abs sqrt floor`, `s.lines()`, `s.split(x)`, `xs.sort(it.price)`, `map filter sum`. All: `kin learn functions`; one: `kin learn sort`.

Work loop:
1. `kin learn "what you build"` once, before writing.
2. Write, then `kin check main.kin`. `OK` means the types are right.
3. On an error, `kin fix F1` applies the suggested fix.
4. Change one function: `kin edit main.kin`, with only the new function as input. `kin read main.kin [NAME]` shows it.
5. `kin run main.kin`

Unclear: `kin explain E204`. Commands: `kin do "git status"`.
