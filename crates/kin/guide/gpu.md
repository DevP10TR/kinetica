# gpu: calculations on the graphics card
keys: gpu graphics card compute shader cuda opencl hlsl fast massive simulation numbers vector tensor karta graficzna obliczenia
```kin
start
 xs:[num]=[]
 each i in 0..100000:xs.push(num(i)/1000.0)
 r=gpu.run("sin(a[i])*b[0]+b[1]",[xs,[2.0,1.0]],xs.len) # [num]?
 if r==none:say error()
 say (r??[]).len
 steps="float s=0; for(uint k=0;k<100;k++) s+=cos(a[i]*k); return s;"
 say (gpu.run(steps,[xs],xs.len)??[]).len
```
gpu.run(formula, lists, n) -> [num]?: calculates the formula for every `i` from 0 to n-1, all at the same time. The lists are `a` to `h` in it, `len_a` to `len_h` how long they are; `n`, `PI`.
The formula is HLSL, like C: one expression, or several lines with `return`. Types `float int uint`, `float s = 0;`, `for`, `if`, `x ? y : z`, `(float)i`; functions sin cos tan exp log sqrt pow abs min max floor frac clamp lerp. A wrong one gives none, and `error()` has the line and place.
- 32 bits for each number: 7 digits. For exact results stay with `parallel`.
- Worth it from some 100,000 places with long formulas: the lists travel to the card and back. Otherwise `parallel(f, xs)`: `kin learn parallel`.
- One place cannot see the result of another. Several steps: several calls, each with the list of the one before.
- A matrix is one list: `a[row*len_b+k]`. Windows stops a formula after about two seconds: take a smaller n.
- Without a card the processor calculates the same, only slower.
