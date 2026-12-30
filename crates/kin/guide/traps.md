# traps: where models go wrong most often
keys: traps trap mistake mistakes pitfall pitfalls common wrong gotcha pułapki pułapka błędy pomyłki
```kin
thing Item(name:text,price:num)

to half(n:int)->int
 left=n # a parameter cannot be changed: copy it
 left/=2
 give left

to add(mut xs:[int]):xs.push(1)

to load(path:text)->[Item]? # `?` inside needs `T?` as the result
 items:[Item]?=json.read(read_file(path)?) # the type on the left says what to read
 give items

start
 n:{text:int}={}
 each w in ["a","b","a"]:n[w]=(n.get(w)??0)+1 # get gives T?, so it takes `??`
 say n["a"] # [ ] gives the value itself: never `n["a"]??0`
 xs=[3,1]
 add(mut xs) # `mut` in the call too
 xs.sort() # changes xs and gives nothing
 xs.sort(-it) # the other way round
 pair=(2,"b")
 k,name=pair # several values are taken apart, never pair[0]
 s="tea"
 say s[0..1],s.chars[0],half(k),name # a text has no s[0]
 say num(k)*1.5,"{num(k)/3.0:.2}" # int and num do not mix
 found=0 # made before the `if`, or it ends with the block
 if xs.len>1:found=xs[1]
 say found,(load("no.json")??[]).len
```
| Wrong | Right |
|---|---|
| `if x>0:` and a block below | `if x>0` and a block, or `if x>0:give 1` |
| `each i,x in xs` | `each i in 0..xs.len`, then `xs[i]`; pairs only from a map or a list of pairs |
| `ys=xs.sort()` | `ys=xs`, then `ys.sort()` |
| two things to sort by at once | sort by the less important one first, then by the other: equal ones keep their order |
| `seen.has(x)` | `seen.contains(x)`, for lists, maps, sets and texts |
| `s+=1` with a text | `s+="1"` or `s="{s}{n}"` |
| `7/2` for 3.5 | `7.0/2.0`; whole numbers drop the fraction |
| `x=none` | `x:int?=none` |
| `a==b==c`, `1<x<5` | `a==b and b==c` |
| `print`, `len(x)`, `append`, `null` | `say`, `x.len`, `push`, `none` |
| changing `b` after `b=a` and expecting it in `a` | assignment copies; pass it with `mut` |
| `ask` after the input has ended stops the program | stop at an empty line |
| `match` as a value | `c ? a : b`, or a function with `give` in each case |

Numbers that do not fit, a place outside of a list, a missing key and a division by zero stop the program: nothing goes on with a wrong value.
