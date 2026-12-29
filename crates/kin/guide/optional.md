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
There are no exceptions. A function that can fail returns `T?`, or a `text?` with the error text, or both: `-> (int, text)`. After a built-in function `error()` tells the reason.
