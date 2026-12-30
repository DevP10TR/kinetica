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

## Sorting
```kin
thing Player
    name: text
    points: int

start
    xs = [3, 1, 2]
    xs.sort()
    say xs
    xs.sort(-it)
    say xs
    all = [Player(name: "Cy", points: 5), Player(name: "Ann", points: 5), Player(name: "Bo", points: 7)]
    all.sort(it.name)
    all.sort(-it.points)
    say all.map(it.name)
```
```out
[1, 2, 3]
[3, 2, 1]
["Bo", "Ann", "Cy"]
```
- `sort` changes the list and gives nothing: not `ys = xs.sort()`, but `ys = xs` and then `ys.sort()`.
- Equal elements keep their order. So sort by the less important thing first, then by the more important one.

## All methods
| Method | Gives |
|---|---|
| `xs[i]` | the element; a place that is not there stops the program (R03) |
| `xs.first`, `xs.last` | `T?` |
| `xs.push(x)`, `xs.insert(i, x)` | adds at the end, or at a place |
| `xs.pop()` | `T?`: takes the last one out |
| `xs.remove(i)` | takes out by place, not by value |
| `xs.len`, `xs.empty`, `xs.contains(x)` | |
| `xs.index(x)` | `int?`: the first place of a value |
| `xs.find(it > 2)` | `T?`: the first element that fits |
| `xs.any(..)`, `xs.all(..)`, `xs.count(..)` | about the elements that fit |
| `xs.filter(..)`, `xs.map(..)` | a new list |
| `xs.sum`, `xs.min()`, `xs.max()` | the last two give `T?`: a list may be empty |
| `xs.unique` | a new list without the second of equal ones |
| `xs.reverse()`, `xs.sort()` | change the list |
| `xs.join(", ")` | one text from a list of texts |
| `xs[1..3]` | a new list, cut to what is there |

`push` and `pop` cost almost nothing. `insert(0, x)` and `remove(0)` move all other elements, so a long queue is faster with a number that goes on: `x = queue[at]`, `at += 1`.
