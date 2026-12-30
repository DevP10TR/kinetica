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
