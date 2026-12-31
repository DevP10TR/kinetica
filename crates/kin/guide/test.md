# test: checking that code works
keys: test tests testing assert expect unit check verify debug random property fuzz mock fake pretend time clock coverage testy sprawdzanie losowe pokrycie udawany
```kin
to add(a:int,b:int)->int:give a+b

test "adds"
 expect add(2,2)==4
 expect add(-1,1)==0

test "adds in any order"(a:int,b:int)
 expect add(a,b)==add(b,a)

test "waits a day"
 test.time("2026-12-31 10:00")
 sleep(86400000)
 expect time.text(time.now(),"DD.MM.YYYY")=="01.01.2027"

test "without internet"
 test.web("https://a.com/rate",200,"4.25")
 expect web.get("https://a.com/rate")=="4.25"

start:say add(1,2)
```
A test with values runs 100 times with random ones, of any type also your own things; a failure shows small ones: `with a=0, b=-1`. `if v.empty:give` leaves some out. More: `kin test main.kin --rounds 5000`.
test.time(when): from here on time stands still, and `sleep` moves it at once; `time.now` and `clock` follow.
test.web(address, status, answer): what `web.get`, `web.ask`, `web.download`, `bg.ask` get; `*` at the end of an address for the rest, status 0 for no connection. All other addresses fail. test.asked() -> [text]: what was asked, like "GET https://a.com/rate".
`kin test main.kin --lines` also tells which lines no test has run.
`kin test main.kin` runs every test, also of imported files; `kin test main.kin adds` those with this word; `kin test` those of all files in the folder. It prints `OK 1 tests`, or only what failed:
FAILED adds
  T01 main.kin:5:5 expected 4, got 5
A test ends at its first failure, others go on. `run` and `build` leave tests out.
`expect` takes any flag; with `== != < <= > >=` it shows both values. The value you want stands on the right.
