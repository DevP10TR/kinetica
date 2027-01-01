# Drawing
`draw` makes pictures, icons and windows with the same functions. The point 0, 0 is at the top left, y goes down.

## A picture in a file
```kin
start
    draw.canvas(200, 120, 2)
    draw.clear("white")
    draw.round(10, 10, 180, 100, 12, "#3b82f6")
    draw.circle(60, 60, 30, "yellow")
    draw.text(104, 48, "Sun", 20, "bold white")
    say draw.save("sun.png")
    say delete_file("sun.png")
```
```out
true
true
```
- `draw.canvas(width, height, dots)`: 2 dots for every unit make a picture of 400 by 240.
- The end of the name says what is saved: `.png` or `.svg`.
- Colors: names such as `red`, `"#rrggbb"`, `"#rrggbbaa"` with aa for how solid it is, and `"yellow to orange"` for a change from top to bottom.

## Lines and shapes
```kin
start
    draw.canvas(100, 100, 1)
    draw.start(10, 90)
    draw.to(50, 10)
    draw.to(90, 90)
    draw.close()
    draw.fill("green")
    draw.start(0, 50)
    draw.curve(30, 0, 70, 100, 100, 50)
    draw.stroke(3, "black")
    say draw.look(20).lines.len > 0
```
```out
true
```
A path begins with `start`, goes on with `to` and `curve`, and is shown by `fill(color)` or `stroke(width, color)`. `draw.path("M2 2l20 20")` takes the text of `d` from an SVG file. `draw.look(48)` gives the picture as letters: a program without eyes can check it.

## Moving and turning
`draw.shift(x, y)`, `draw.turn(degrees)` and `draw.scale(s)` hold for all that is drawn later. Put them between `draw.push()` and `draw.pop()`:
```kin
start
    draw.canvas(100, 100, 1)
    each i in 0..12
        draw.push()
        draw.shift(50, 50)
        draw.turn(i * 30)
        draw.rect(-1, -45, 2, 10, "black")
        draw.pop()
    say draw.save("clock.svg")
    say delete_file("clock.svg")
```
```out
true
true
```

## A window
```kin
start
    draw.open("Move with the arrows", 400, 300)
    x = 200.0
    while draw.show()
        if draw.held("left")
            x -= 3.0
        if draw.held("right")
            x += 3.0
        draw.clear("#101418")
        draw.circle(x, 150, 20, "#3b82f6")
```
- The loop runs once for every picture on the screen, usually 60 times in a second.
- `draw.key()` gives a key that was just pressed, `draw.held(key)` tells whether it is down.
- Try it without a window: `KIN_WINDOW="400x300 wait5 right wait5 look close" kin run main.kin`.

Ready buttons, fields and lists: `kin learn kui`. 3D: `kin learn world`. The graphics card draws it when Windows has one with Direct3D 11, else the processor; the program stays the same. `KIN_CARD=off` turns the card off, for example to compare.

Pictures go on solids wherever a color goes, and fog hides what is far away:
```kin
start
    world.open("Yard")
    world.fog(40)
    world.add("floor 60 grass.png tile 3", 0, 0, 0)
    world.add("box 2 wood.png", 0, 0, 0)
    world.play()
```

A world may be much larger than what one sees. Solids out of the picture, gone in fog or behind one
large box or wall are left out before anything is drawn, so they cost almost nothing; their shadows
still fall into the picture. One picture takes 500000 triangles: a box has 12, a ball 1152.
`tile 3` repeats the picture every 3 units; without it there is one on each side. Clear parts of a .png are holes, good for fences and leaves.
