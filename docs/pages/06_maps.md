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
- A key can be a `text`, `int`, `uint` or `flag`.
- An empty map needs its types: `stock: {text: int} = {}`.

## Counting words
```kin
start
    count: {text: int} = {}
    each word in "to be or not to be".split(" ")
        count[word] = (count.get(word) ?? 0) + 1
    say count
```
