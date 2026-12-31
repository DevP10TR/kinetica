# functions: every built-in function
keys: generic generics template any type bit bits bitwise hex shift dowolny typ bity callback callbacks function functions builtin builtins math random time sleep clock funkcje matematyka losowe czas dice kostka simulation symulacja
say a, b, ...   ask(prompt) -> text   input() -> text: all lines that are left   exit(code)   args() -> [text]
text(x)  int(x)  uint(x)  num(x)  byte(x)   parse_int(s) -> int?   parse_num(s) -> num?
abs(x)  min(a, b)  max(a, b)   sqrt(num)  floor(num)  pow(num, num) -> num
sin cos tan (radians)  atan2(y, x)  exp  log  round  ceil: all num; your own names may replace these
random(from, to) -> int, both ends included   clock() -> num in ms   sleep(ms)
parallel(f, xs, more...) -> [result], on all cores; `t = bg f(x)`, `t.wait`: `kin learn parallel`
A function is a value too: `f = double`, a parameter `f: to(int) -> int`, a thing field `action: to()`; call it as `f(3)`. It cannot change its arguments. `to(x) x * 2` is a function without a name; `to(x: int) x * 2` where the type is not known. Where a function of one value is needed, `it * 2` is enough. A function can stand in lists, maps and things: `fs[0](3)`, `m["add"](1, 2)`, and be a result: `to adder(n: int) -> to(int) -> int`. It sees the variables around it, with the values they had when it was made, and cannot change them. A longer one stands inside of a function: `to add(x: int) -> int` and its block; it may call itself.
Any type: a capital letter, `to keep(xs: [T], ok: to(T) -> flag) -> [T]`, `to change(xs: [T], f: to(T) -> R) -> [R]`. Each call finds out what T is; what the body does must work for it. One name for several types: `to noise(c:Cat)`, `to noise(d:Dog)`; a call goes by the type of the first value, also inside of a function for any T.
Bits of int and uint: `a & b`  `a | b`  `a ^ b`  `~a`  `a << n`  `a >> n`, also `&=`, `<<=`. `num_bits(x)`, `bits_num(n)`: the bits of a num. Numbers: 0xff  0b1010  1_000_000
Windows and drawing: `kin learn draw`, `kin learn draw.window`. Other programs: `kin learn process`.
Default values and names: `to box(w: int, h: int = 1)`, then `box(3)` or `box(h: 2, w: 3)`.
Methods: `x.f(a)` is `f(x, a)` for any function of yours whose first parameter has the type of x; with `mut` it changes x.
Several results: `to f() -> (int, text)`, `give 1, "a"`, `n, s = f()`; `_` leaves one out. A value too: `p=(1,"a")`, `each x,y in [(1,2),(3,4)]`, the type `(int,text)`. Swap: `a, b = b, a`.
Files: `kin learn files`. Text and list methods: `kin learn text`, `kin learn lists`.
