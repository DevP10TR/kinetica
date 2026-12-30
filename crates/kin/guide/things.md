# things: your own data, and changing it in functions
keys: struct structs class classes object objects method data model tree node struktura klasa obiekt todo
```kin
thing Task(title:text,done:flag,parent:Task?)

to finish(mut t:Task):t.done=true

start
 a=Task(title:"write",done:false,parent:none)
 b=a # a copy
 b.parent=a
 finish(mut b)
 tasks=[a,b]
 finish(mut tasks[0])
 tasks[1].title="check"
 say tasks[0].done,a.done,b==a
 say b
```
For any type: `thing Stack(items:[T]=[])`, a value `s:Stack(int)=Stack()`, a function `to push(mut s:Stack(T),x:T):s.items.push(x)`. `Pair(a:1,b:"x")` finds its types itself.
`b.finish()` is the same as `finish(mut b)`: a method is a function whose first parameter has this type. On one line: `thing Point(x: int, y: int = 0)`. `Point(x, y)` takes the variables x and y. A field may have a default value: `tags: [text] = []`. Loop variables are read-only: to change elements, use `each i in 0..tasks.len()` and `tasks[i]`.
