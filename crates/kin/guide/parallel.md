# parallel: use all processor cores
keys: parallel thread threads concurrent async core cores fast performance wątki wątek równolegle szybko
```kin
to count(n:int,step:int)->int
 sum=0
 each i in 0..n:sum+=i%step
 give sum

start
 sums=parallel(count,[1000,2000,3000],7) # count(1000, 7), count(2000, 7), ...
 say sums # in the order of the list
```
The function gets one element of the list and then the other arguments. It cannot have `mut` parameters, draw on the screen or read input. There are no locks and no shared state: combine the results afterwards. Worth it when one call takes over 0.01 ms. A function as a value works too: `parallel(to(x) x * n, xs)`.

`bg` starts one call and goes on. The task has the type `bg T`:
```kin
to load(name:text)->int?
 give read_file(name)?.len

start
 t=bg load("a.txt")
 all:[bg int?]=["b","c"].map(bg load(it))
 if not t.done:say "still busy"
 say t.wait??0, all.map(it.wait) # wait gives the result, as often as you ask
```
The task works with copies of its values. When the program ends, tasks end too: `t.wait` first. Same limits: no screen, no input. In an app ask `t.done` once in every frame. Commands and AI models: `kin learn bg`.
