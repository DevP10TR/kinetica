# Things: your own data
A thing keeps values that belong together.
```kin
thing Task
    title: text
    done: flag
    minutes: int

to finish(mut t: Task)
    t.done = true

start
    tasks = [Task(title: "write", done: false, minutes: 30), Task(title: "rest", done: false, minutes: 10)]
    finish(mut tasks[0])
    each t in tasks
        mark = "[ ]"
        if t.done
            mark = "[x]"
        say "{mark} {t.title}"
    left = tasks.filter(to(t) not t.done).map(to(t) t.minutes).sum()
    say "{left} minutes left"
```
- You create one with all its fields named: `Task(title: "write", ...)`.
- `b = a` makes a copy. Changing `b` leaves `a` as it was.
- A field may have a value of its own: `done: flag = false`. Then you can leave it out.

## What a thing can do
You write ordinary functions. When the first parameter is your thing, you can also call the function with a dot:
```kin
thing Account
    owner: text
    money: num = 0.0

to pay(mut a: Account, how_much: num)
    a.money += how_much

to about(a: Account) -> text
    give "{a.owner} has {a.money:.2}"

start
    ola = Account(owner: "Ola")
    ola.pay(20.0)
    say ola.about()
```
There are no classes, and there is nothing to inherit. `ola.pay(20.0)` is a shorter way to write `pay(mut ola, 20.0)`.

## Things for any type
A capital letter stands for any type. One stack works for numbers, texts and everything else:
```kin
thing Stack(items: [T] = [])

to push(mut s: Stack(T), x: T)
    s.items.push(x)

to pop(mut s: Stack(T)) -> T?
    give s.items.pop()

start
    s: Stack(int) = Stack()
    s.push(1)
    s.push(2)
    say s.pop() ?? 0
```

## Values that must fit
A month is a number, but not every number is a month. `type` gives such values a name and a condition; `it` is the value:
```kin
type Month = int if it >= 1 and it <= 12
type Mail = text if it.contains("@")

thing Person
    mail: Mail
    born: Month

start
    p = Person(mail: "anna@site.pl", born: 3)
    p.born += 2
    say p.born + 100
    typed = 40
    if typed is Month
        p.born = typed
    else
        say "{typed} is no month"
```
```out
105
40 is no month
```
- A value is looked at when it goes into a variable, field, list, parameter or result of this type. So a function that takes a `Month` need not ask whether it is one.
- `p.born = 13` is the error `E214`, before the program starts. When only the running program knows the number, it stops with `R18`. Ask with `is` where a wrong value can come from a person.
- What you read from such a place is an ordinary number or text.
- The base is `int`, `uint`, `num` or `text`.
- `json.read` gives `none` when something inside does not fit, and `error()` says where: `born: 13 is no Month: it >= 1 and it <= 12`.

## The same word for different things
```kin
thing Cat(name: text)
thing Dog(age: int)

to noise(c: Cat) -> text
    give "{c.name} says meow"

to noise(d: Dog) -> text
    give "a dog of {d.age} years barks"

to twice(x: T)
    say x.noise, x.noise

start
    twice(Cat(name: "Tom"))
    twice(Dog(age: 3))
```
The type of the first value says which `noise` is meant. `twice` works for everything that has a `noise`.
