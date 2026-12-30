# optional: values that may be missing (T?)
keys: optional option none null missing error errors parse number convert błąd błędy liczba calculator kalkulator
```kin
to half(n:int)->int?
 if n%2!=0:give none
 give n/2

start
 n=parse_int("42")??0 # default
 if let h=half(n):say "half is {h}"
 else:say "odd"
 if half(3)==none:say "no half"
```
`x = f()?` takes the value; when there is none, the function ends and gives `none`, so it must give a `T?`. In `start` the program stops with the reason.
```kin
to sum(path:text)->int?
 n=0
 each l in read_file(path)?.lines:n+=parse_int(l)?
 give n

start
 say sum("no.txt")??0,error()
```
Put `?` in brackets when `-`, `(` or `[` follows: `(f()?) - 1`. Not in the function of `map`, `filter`.
There are no exceptions. A function that can fail returns `T?` or `flag` and says why; `error()` tells the caller the last reason, also of built-in functions and of a `bg` task after `t.wait`.
```kin
to age(t:text)->int?
 n=parse_int(t)??error("`{t}` is no number") # takes the value or ends with this reason
 if n<0:give error("below 0: {n}")
 give n

start
 if let n=age("x"):say n
 else:say error()
 write_file("a.txt","hi")? # a flag: goes on only when it worked
```
`f(x) ?? error("page 3: {error()}")` adds to a reason. In `start` a reason stops the program: `R13 a.kin:3:9 page 3: ...`. `f(x) ?? g(x)` may be `none` too.
