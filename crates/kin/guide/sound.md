# sound: effects, music, game pads
keys: sound audio music effect wav mp3 play volume loop beep tone note melody mute gamepad pad controller xbox playstation joystick rumble dźwięk muzyka efekt głośność melodia kontroler wibracje
No files needed: a recipe is a shape, a pitch and milliseconds. Every tone fades by itself.
```kin
const JUMP="square 300>700 120"
const COIN="square b5 70, e6 250"
const BOOM="noise 2000>100 500"

start
 music=sound.loop("triangle c3 250, g3 250, a3 250, f3 250") # or "music.mp3"
 sound.volume(music,0.3)
 draw.open("Game",640,400)
 x=100.0
 while draw.show()
  if draw.key()==" " or pad.key(0)=="a":sound.play(JUMP)
  x+=pad.x(0)*5
  if x>600
   x=0
   sound.play(COIN)
   pad.shake(0,0.8,0.3,200)
  draw.clear("black")
  draw.circle(x,200,20,"yellow")
 sound.play(BOOM)
 sound.wait() # without it the end of the program cuts the sound off
```
Shapes: sine square triangle saw noise (the next tones keep it). Pitch: 20 to 20000, `c4` `f#5` `eb3`, `400>900` glides, `-` is silence. Files: wav mp3 m4a flac.
sound.play(text) -> int, starts at once, many at the same time   sound.loop(text) -> int, again and again. The number is for:
sound.volume(id, 0..1)   0 as id: everything   sound.pan(id, -1 left..1 right)   sound.speed(id, 2: twice as fast and high)   sound.stop(id)   0: all   sound.playing(id) -> flag
sound.load(text) -> flag   reads a long file before it is needed; false: `error()` tells why
sound.wait()   until all but loops has ended

Pads, players 0 to 3:
pad.x(n) y(n) -> num   left stick -1..1, down and right are positive   pad.x2(n) y2(n)   right stick   pad.lt(n) rt(n)   triggers 0..1
pad.key(n) -> text   a button that was pressed, like `draw.key()`; "" when none   pad.held(n, "a") -> flag   as long as it is down
Buttons: a b x y up down left right start back lb rb lt rt ls rs. On PlayStation pads a is the cross, b the circle, x the square, y the triangle.
pad.on(n) -> flag   is there one   pad.shake(n, strong, soft, ms)   0..1; only Xbox pads
Test: `KIN_SOUND=off` or `KIN_SOUND=save:a.wav`; `KIN_WINDOW="640x400 pad:a pad:x=0.5 wait10 q"` (`pad:lb=1` holds).
