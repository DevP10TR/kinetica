# lists: [T]
keys: list lists array arrays sort stack queue matrix grid table lista listy tablica sortuj sortowanie todo
```kin
start
 xs=[3,1,2]
 names:[text]=[]
 grid=[[0;10];5] # 5 rows of 10 zeros
 grid[2][3]=7
 xs.push(4)
 xs[0]=9
 last=xs.pop()??0 # pop gives T?
 first=xs.remove(0) # by index
 xs.insert(0,5)
 xs.sort() # numbers or text
 xs.sort(-it) # by a value; things: it.name
 big=xs.filter(it>2) # `it` is the element; `to(x) x > 2` is the same
 names=xs.map("no. {it}") # also the name of a function: xs.map(double)
 say big,names.join(", "),xs.sum,xs.max()??0,xs.min()??0
 say xs.any(it>2),xs.all(it>0),xs.count(it>2)
 say xs.find(it>2)??0,xs.first??0,xs.last??0,xs.index(5)??-1 # each gives T?
 xs=xs.unique # without the second of equal ones
 xs.reverse()
 say xs.len,xs.contains(5),xs[..2],last,first
 each x in xs:say x
 while let x=xs.pop():say x
 say names.empty,xs[1..3],xs[2..] # parts of a list; also of a text
```
For lookups by key use a map: `kin learn maps`. There are no comprehensions: use `filter` and `map`.
`a + b` joins two lists into a new one; `xs += ys` adds all of ys to xs.
Pairs: `ps=[("a",1),("b",3)]`, `ps.sort(-it[1])`, `each p in ps:say p[0]`; the place is a plain number. A map by its values: `ks=m.keys`, `ks.sort(-m[it])`.
