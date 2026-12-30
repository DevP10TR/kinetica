# kinds: one of several cases, and `match`
keys: enum enums match case switch variant state kinds stan przypadek rodzaj wybór
```kin
kind Order(New,Sent(day:text,boxes:int),Cancelled)

to words(o:Order)->text
 match o
  New:give "packing"
  Sent(day,n) # names for the values, in order
   give "{n} boxes, {day}"
  Cancelled:give "cancelled"

start
 orders=[Order.New,Sent(day:"Monday",boxes:2)]
 each o in orders:say words(o),o==New
 match orders.len # also int, uint, text, flag
  0:say "none"
  1,2:say "few"
  3..10:say "some"
  else:say "many"
```
`kind Result(Good(value:T),Wrong(why:text))` is for any type: `to half(n:int)->Result(int)`.
A `match` on a kind needs every case or `else`; the checker names the missing ones. Numbers and text always need `else`. `match` is a statement, not a value. On one line: `kind Color(Red, Green, Mix(a: int))`; a case with one action: `Red: give 1`. A case may hold its own kind: `Add(a: Expr, b: Expr)`.
