# Loops and lists
## Repeating
```kin
start
    each i in 0..3
        say "round {i}"
    left = 3
    while left > 0
        say "{left}..."
        left -= 1
    say "start!"
```
`0..3` counts 0, 1, 2. When you do not need the number, write `repeat 3`. `break` leaves a loop, `continue` goes to its next round.

## Lists
```kin
start
    shopping = ["tea", "bread"]
    shopping.push("milk")
    shopping[0] = "coffee"
    each item in shopping
        say "- {item}"
    say shopping.len(), shopping.contains("milk")
    last = shopping.pop() ?? "nothing"
    say last, shopping
```
- The first place in a list has number 0.
- All elements have the same type. A list of numbers is `[int]`, a list of texts `[text]`.
- A new empty list needs its type: `names: [text] = []`.
- Going outside the list stops the program with the line and the number, so nothing breaks quietly.

## Doing something with every element
```kin
thing Product
    name: text
    price: num

start
    all = [Product(name: "tea", price: 9.5), Product(name: "bread", price: 4.0), Product(name: "milk", price: 3.2)]
    all.sort(to(p) p.price)
    cheap = all.filter(to(p) p.price < 5.0)
    say cheap.map(to(p) p.name).join(", ")
    say "together {all.map(to(p) p.price).sum():.2}"
```
| Method | Result |
|---|---|
| `xs.sort(to(x) x.price)` | puts the list in order, by what you say |
| `xs.filter(to(x) x > 2)` | a new list with the elements that fit |
| `xs.map(to(x) x * 2)` | a new list made from every element |
| `xs.sum()`, `xs.min()`, `xs.max()` | one value from the whole list |

`to(p) p.price` is a tiny function: it gets one element `p` and gives back its price.

## Joining lists

```kin
start
    xs = [1, 2] + [3]
    xs += [4, 5]
    say xs
```
