# type: numbers and texts that must fit a condition
keys: type types condition range limit valid validate validation constraint refinement newtype subtype month age percent email typ warunek zakres poprawne
```kin
type Month=int if it>=1 and it<=12
type Mail=text if it.contains("@")
thing Person(mail:Mail,born:Month)

to after(m:Month)->Month:give m%12+1

start
 p=Person(mail:"a@b.pl",born:12)
 p.born=after(p.born)
 n=40
 if n is Month:p.born=n
 else:say "{n} is no month"
 q:Person?=json.read(r"""
  {"mail":"x@y","born":13}
  """)
 if q==none:say error()
```
`type NAME=BASE if CONDITION`: BASE is int, uint, num or text, `it` is the value. Use it for fields, parameters, results, lists `[Month]`, maps, `T?`.
A value is looked at when it goes into such a place, so a Month is always right and functions need not check again. What you read from it is an ordinary int. A number written in the program is checked before it starts (E214); others stop it with R18: `13 is no Month: it>=1 and it<=12`.
For values from people or files ask first: `if n is Month`. `json.read` and `bytes.read` give `none`, and `error()` says where: `born: 13 is no Month`. `Month(n)` makes one where no place says the type.
`test "x"(m:Month)` gets only months.
