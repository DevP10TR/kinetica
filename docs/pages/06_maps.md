# Maps
A map finds a value by a key, like a dictionary: a word leads to its meaning.
```kin
start
    stock = {"tea": 5, "milk": 2}
    stock["bread"] = 7
    stock["tea"] -= 1
    say stock.get("sugar") ?? 0
    if stock.contains("milk")
        say "we have milk: {stock["milk"]}"
    each name, count in stock
        say "{name}: {count}"
```
- `stock.get("sugar")` may find nothing, so `?? 0` says what to use then.
- `stock["sugar"]` on a missing key stops the program.
- A key can be a `text`, `int`, `uint` or `flag`, a thing, a kind, a list, or several values in brackets: `board[(x, y)]`.
- An empty map needs its types: `stock: {text: int} = {}`.

## A place on a board
```kin
start
    board: {(int, int): text} = {}
    board[(2, 3)] = "tower"
    say board.get((2, 3)) ?? "empty"
    each place, piece in board
        x, y = place
        say "{piece} at {x}, {y}"
```

## Sets
A set has every value only once. It is quick to ask whether something is in it:
```kin
start
    fruit = {"apple", "pear"}
    fruit.add("plum")
    if fruit.contains("pear")
        say "there is a pear"
    if not fruit.add("apple")
        say "the apple was there already"
    more = {"pear", "fig"}
    say fruit + more
    say fruit - more
    say fruit & more
```
- `a + b` has everything of both, `a - b` what is only in `a`, `a & b` what is in both.
- `fruit.list` gives a list, `fruit.remove("pear")` takes a value out.
- An empty set needs its type: `seen: {int} = {}`.

## Counting words
```kin
start
    count: {text: int} = {}
    each word in "to be or not to be".split(" ")
        count[word] = (count.get(word) ?? 0) + 1
    say count
```
