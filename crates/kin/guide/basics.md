# basics: program structure, variables, control flow
keys: basic basics start syntax variable variables loop loops if while for constant begin podstawy składnia zmienne pętla guess
```kin
const LIMIT=3

start
 name=ask "Name: " # text; a new name creates a variable
 count:uint=0 # a type is optional
 while count<3:count+=1
 if name=="" or name=="?":say "no name"
 else if name.len>20:say "long name"
 else:say "Hi {name}, {count} {1.0 / 3:.2}"
 each i in 0..LIMIT # 0 1 2; `0..=3` includes 3
  if i==1:continue
  say i,i*2
 repeat 2 # when the number of the round does not matter
  say "again"
```
A variable lives in its block: give it a value before `if` to use it after.
Integers never wrap: overflow, division by zero and bad indexes stop the program with a position.
`/` on integers drops the fraction. Mixed types need `num(n)`, `int(x)`, `uint(n)`, `text(x)`; plain numbers adapt. `byte` is 0..255 for lists and fields: `data:[byte]=[]`; what you read from it is an int. So are `i16 u16 i32 u32`, and `f32` is read as a num: `kin learn files`.
