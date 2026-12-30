# Kinetica project

Kinetica (`.kin`) has its own words. Follow this.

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
- `c ? a : b`, `s[2..5]`, `xs.len`, `xs.empty`, `k is "a" or "b"`, `xs.filter(it>2)`, `Point(x,y)` from variables.
- No `let`, classes, exceptions or null. `x.f(a)` calls your `f(x, a)`.
- Types: `int uint num flag text byte [T] {K: V} T?`. `none`: empty `T?`.
- Map: `m[k]` is the value, which must be there; `m.get(k)` is `T?`. Counting: `m[k]=(m.get(k)??0)+1`.
- Optional: `if let x=maybe`, `maybe??0`, only for a `T?`. `f()?` ends with `none`, `f()??error("why")` with a reason: `error()`.
- Letter: `cs=s.chars`, then `cs[i]`. `const` holds any value.
- `b = a` copies. A function changes an argument only with `mut`: `to add(mut xs:[int])`, `add(mut xs)`.
- `use lib/shapes` reads `lib/shapes.kin`.
- `and or not`, `else if`, `each i in 0..n`, `repeat 3`, `while`, `ask "Name? "`. `kind` and `match`: `kin learn kinds`.
- Background: `t=bg f(x)`, `t.wait`. `kin learn shell`, `kui` (apps), `web`, `draw`, `world` (3D), `data` (JSON), `pattern`, `test`.
- `random(1,6)`, `clock()`, `min max abs sqrt floor`, `s.lines`, `s.split(x)`, `xs.sort(it.price)`, `map filter sum`. All: `kin learn functions`; one: `kin learn sort`.

Work loop:
1. `kin learn "what you build"` once, before writing.
2. Write, then `kin check main.kin`.
3. On an error, `kin fix F1` applies the fix.
4. Change one function: `kin edit main.kin`, the new one as input.
5. `kin run main.kin`

More: `kin learn TOPIC` (short), `kin doc TOPIC` (everything), `kin doc find WORD`, `kin explain E204`.
