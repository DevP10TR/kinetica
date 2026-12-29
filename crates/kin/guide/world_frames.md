# world.frames: 3D drawn by hand in every frame, for shapes and cameras of your own
keys: frames mesh triangle triangles vertices lamp matrix pick siatka trójkąt

Most programs need `kin learn world`. Here call `world.start` every frame. It clears the picture and the list of bodies.
Add bodies, then call `world.draw` to render them. You can call `draw.*` after that to draw 2D on top.
The y axis goes up. Angles are in degrees. Colors work like in `draw`.

```kin
start
 draw.open("world",800,600)
 spin=0
 while draw.show()
  world.start("#1b2430")
  world.camera(0,2,8,0,0.5,0)
  world.light(0.4,1,0.3,0.9)
  world.glow(0.25)
  world.floor(12,"#3a4a3a","#2f3d2f")
  world.push()
  world.shift(-2,0.75,0)
  world.turn_y(spin)
  world.box(1.5,1.5,1.5,"#e05c40")
  world.pop()
  world.push()
  world.shift(2,0.75,0)
  world.ball(0.75,"#4aa3ff")
  world.pop()
  world.draw()
  draw.text(10,10,"hello 3d",16,"#ffffff")
  spin+=1
```

Functions:
- `world.start(bg)` new frame, default camera and light
- `world.camera(x, y, z, look_x, look_y, look_z)` eye and target
- `world.zoom(deg)` field of view, default 60
- `world.light(x, y, z, strength)` sun direction and strength
- `world.glow(strength)` light from everywhere
- `world.lamp(x, y, z, strength, color)` point light, at most 8
- `world.box(w, h, d, color)` `world.ball(r, color)` `world.tube(r, h, color)` `world.cone(r, h, color)` `world.ring(r, thick, color)` `world.floor(size, color, color2)`
- `world.triangle(x1,y1,z1, x2,y2,z2, x3,y3,z3, color)` `world.mesh(points, faces, color)` `world.line(x1,y1,z1, x2,y2,z2, width, color)`
- `world.push()` `world.pop()` `world.shift(x, y, z)` `world.turn_x(deg)` `world.turn_y(deg)` `world.turn_z(deg)` `world.scale(f)`
- `world.shine(amount)` `world.smooth(on)` `world.see(amount)` transparency
- `world.shadow(on)` sun shadows
- `world.draw()` render into the picture
- `world.pick(mouse_x, mouse_y)` body number under the mouse, -1 if none
- `world.name(n)` number for the next bodies, kept until changed
- `world.save(path)` writes .obj and .mtl, true on success
- `world.load(path)` reads an .obj once, returns its number or -1
- `world.model(id, color)` draws a loaded model
