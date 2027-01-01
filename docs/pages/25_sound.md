# Sound and game pads

## The first sound
A sound can be written as a few words. No file is needed.
```kin
start
 sound.play("square 300>700 120")
 sound.wait()
```
This is the sound of a jump. `square` is the shape, `300>700` is the pitch, which goes up, and `120` is the time in milliseconds.

`sound.play` does not wait. So a program that ends at once needs `sound.wait()`, or nobody hears anything.

## Shapes and pitches
| Shape | It sounds like |
|---|---|
| `sine` | a soft whistle |
| `triangle` | a flute |
| `square` | an old video game |
| `saw` | a buzzing string |
| `noise` | wind, steps, an explosion |

A pitch is a number from 20 to 20000, or a note: `c4`, `f#5`, `eb3`. A `-` is silence.
Put commas between tones, and you have a melody:
```kin
start
 sound.play("triangle c4 200, e4 200, g4 200, c5 400")
 sound.wait()
```

## Files and music
```kin
start
 music=sound.loop("music.mp3")
 sound.volume(music,0.3)
 sound.wait()
```
- `sound.loop` plays again and again, until `sound.stop(music)`.
- Windows reads `wav`, `mp3`, `m4a` and `flac`.
- A long file takes a moment to read. `sound.load("music.mp3")` does it before it is needed.

## Change what plays
`sound.play` and `sound.loop` give a number. With it you change this one sound.

| Write | It does |
|---|---|
| `sound.volume(id,0.5)` | half as loud; `0` as the number means everything |
| `sound.pan(id,-1)` | only on the left; `1` is the right |
| `sound.speed(id,2)` | twice as fast and high, good for engines |
| `sound.stop(id)` | ends it |
| `sound.playing(id)` | tells whether it still plays |

## Game pads
Pads of Xbox and PlayStation work without any preparation. The first player has the number 0.
```kin
start
 draw.open("Pad",640,400)
 x=320.0
 y=200.0
 while draw.show()
  x+=pad.x(0)*6
  y+=pad.y(0)*6
  if pad.key(0)=="a":sound.play("square 300>700 120")
  draw.clear("black")
  draw.circle(x,y,20,pad.held(0,"b")?"red":"yellow")
```
- `pad.x` and `pad.y` are the left stick, `pad.x2` and `pad.y2` the right one. They go from -1 to 1.
- `pad.key(0)` gives every press once. `pad.held(0,"a")` is true as long as the button is down.
- `pad.shake(0,0.8,0.3,200)` shakes an Xbox pad for 200 milliseconds.
- On a PlayStation pad `a` is the cross, `b` the circle, `x` the square and `y` the triangle.
