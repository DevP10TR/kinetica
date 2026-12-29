# debug: stop a program and look at its variables
keys: debug debugger step breakpoint stop inspect trace variables stack debugowanie krok zatrzymaj zmienne podgląd
`kin debug main.kin` stops at the first line, `kin debug main.kin 12 30` before lines 12 and 30. At every stop it shows the line and the variables that are new or changed since the last look. Words for the program come after `--`: `kin debug main.kin 12 -- input.txt`.
```text
main.kin:7 total if item.price>3:sum-=off
  sum = 6.5
  item = Item(name: "cake", price: 4.0)
```
Enter or next: the next line   in: also into a function   out: back to the caller   go: to the next stop
stop 12, stop shapes.kin:12, stop (all stops)   clear 12, clear   all: every variable   NAME: one, whole   calls: how it came here   quit
Commands may also come from input, one in a line, so an AI model asks everything at once. When they end, the program runs to its end:
```text
printf 'go\nitems\ncalls\n' | kin debug main.kin 7
```
An error also tells the calls that led to it. A program that reads input itself takes its lines from the same place. Other threads (`bg`, `parallel`, visitors of a website) stop only at lines you named.
