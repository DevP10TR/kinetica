# Windows, websites, 3D
All of this is built in. Try the examples with `kin run`, and read more with the topic in the last column.

| You want | Example | Topic |
|---|---|---|
| a tool or a script in the terminal, line by line | | shell |
| an app for a window or the terminal, with buttons and lists | `examples/todo.kin` | kui |
| a website | `examples/website.kin` | web, web.look |
| a server for other programs (API) | | web.server |
| a 3D world or game | `examples/planets.kin`, `examples/gem.kin` | world, world.frames |
| a 2D game or your own drawing in a window | `examples/icons.kin` | draw, draw.window |
| a terminal program that places every letter itself | `examples/files.kin` | shell.grid |

## A terminal program
`shell` is the ordinary terminal: text goes from top to bottom.
```kin
start
    n = shell.choose("What do you drink?", ["Tea", "Coffee"])
    if n < 0
        exit(1)
    say shell.color("Good choice", "bold green")
    shell.table(["Drink", "Price"], [["Tea", "2.50"], ["Coffee", "3.10"]])
```
Apps with buttons, lists and panes are made with `kui`, also when they run in a terminal.

## An app in a few lines
```kin
start
    kui.open("Counter", 320, 200)
    n = 0
    while kui.show()
        kui.title("Clicked {n} times")
        if kui.button("Click me")
            n += 1
```
The loop runs again for every picture. `kui.button` draws the button and says whether it was just clicked.

## A website, without HTML
```kin
to visit()
    count = 0
    while web.show()
        web.title("Hello")
        web.text("This page is written in Kinetica.")
        if web.button("Like")
            count += 1
        web.text("You clicked {count} times.")

start
    if not web.run(8080, visit)
        say "port 8080 is busy"
```
`visit` runs once for every visitor, so `count` is their own number. The parts have the same names as those of an app. The browser gets HTML in the end, because it knows nothing else, but Kinetica writes it.

This documentation is such a website too: `docs/site.kin`. `web.write` turns a site into one file that any host can serve.

Parts can move, without any extra code for it: between `web.motion("rise 500 each 80 over lift")` and `web.end()` they rise one after another and lift under the mouse.

## 3D
```kin
start
    world.open("My world")
    world.add("floor 12 #2f6b3a", 0, 0, 0)
    box = world.add("box 1.5 red", -2, 0, 0)
    ball = world.add("ball 0.7 blue shine 0.6", 2, 0, 0)
    ball.jump(2, 1200)
    while world.show()
        if box.clicked
            box.go(0, 0, 3, 800)
        if box.hits(ball)
            box.color("orange")
```
You add a solid once and it stays. `jump`, `spin`, `go`, `follow` and `join` move it on their own. The mouse turns the camera, the wheel comes nearer, and light and shadows are ready.

## All processor cores
```kin
to work(n: int) -> int
    sum = 0
    each i in 0..n
        sum += i % 7
    give sum

start
    say parallel(work, [1000000, 2000000, 3000000])
```

## In the background
`bg` before a call starts it and goes on at once:
```kin
to work(n: int) -> int
    sum = 0
    each i in 0..n
        sum += i % 7
    give sum

start
    task = bg work(50000000)
    say "I can do something else now"
    say "result: {task.wait}"

    many = [100, 200, 300].map(bg work(it))
    say many.map(it.wait)
```
- `task.done` says whether it is ready, `task.wait` waits and gives the result.
- The task gets copies of its values, so two tasks can never spoil something for each other.
- A list of tasks has the type `[bg int]`; tasks that give nothing are `bg`.
- When the program ends, its tasks end too.
