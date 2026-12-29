# test: checking that code works
keys: test tests testing assert expect unit check verify debug testy sprawdzanie
```kin
to add(a:int,b:int)->int:give a+b

test "adds"
 expect add(2,2)==4
 expect add(-1,1)==0

start:say add(1,2)
```
`kin test main.kin` runs every test, also of imported files; `kin test main.kin adds` those with this word; `kin test` those of all files in the folder. It prints `OK 1 tests`, or only what failed:
FAILED adds
  T01 main.kin:5:5 expected 4, got 5
A test ends at its first failure, others go on. `run` and `build` leave tests out.
`expect` takes any flag; with `== != < <= > >=` it shows both values. The value you want stands on the right.
