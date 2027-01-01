# world: 3D worlds with solids that move on their own
keys: texture picture fog tekstura faktura mgła world 3d 3D scene space render model obj solid object animate jump spin camera box ball cube sphere floor game physics collision click trójwymiar trójwymiarowy bryła kula sześcian kamera gra model
```kin
start
 world.open("My world")
 world.add("floor 12 #2f6b3a",0,0,0)
 red=world.add("box 1.5 red",-2,0,0)
 ball=world.add("ball 0.7 blue shine 0.6",2,0,0)
 moon=world.add("ball 0.2 white",3.4,0.5,0)
 moon.join(ball) # stays where it is and turns with it
 ball.spin(90) # degrees in a second
 ball.jump(2,1200) # height, milliseconds of one jump; repeats
 while world.show()
  if red.clicked:red.go(0,0,3,800) # to a place, in milliseconds
  if red.hits(ball):red.color("orange")
  draw.text(20,20,"Click the red box",18,"white") # 2D goes on top
```
The mouse turns the camera, the wheel comes nearer; light and shadows are ready. `world.play()` instead of the loop: only shows.
y goes up. A solid stands with its bottom at x, y, z, so y 0 is on the floor. Colors as in `draw`.

world.add(look, x, y, z) gives a Solid. Looks: `box SIZE` `box W H D` `ball R` `tube R H` `cone R H` `ring R THICK` (lies flat) `floor SIZE` `model ship.obj` `lamp STRENGTH` (at most 8)
 then a color (a floor can have two), `shine 0.5`, `see 0.5` (glass), `flat` (edges)
 or a picture: `box 2 wood.png` once on each side, `floor 60 grass.png tile 3` again every 3 units; .png .jpg .bmp .gif, clear parts are holes, a color before it tints it
Moves: s.at(x,y,z) at once   s.go(x,y,z,ms)   s.spin(speed)   s.turn(x,y,z) degrees   s.jump(height,ms), 0 stops
 s.follow(other,speed) walks after it until they touch   s.join(other)   s.size(2)   s.color("red")   s.remove()
Asks: s.x s.y s.z   s.moving   s.clicked   s.over (under the mouse)   s.hits(other)
World: world.sky(color)   world.view(around,above,distance): degrees, distance 0 fits everything   world.watch(s): the camera goes after it   world.fog(40): at this distance things are gone in the sky, 0 none
Keys: `if draw.held("left"):car.at(car.x-0.1,0,car.z)`. In a function: `to win(s:Solid)`.
Try without a window: `KIN_WINDOW="800x600 wait30 @400,300 save:a.png"`.
Large worlds: what is out of the picture, gone in fog or behind one large box or wall costs almost nothing. One picture takes 500000 triangles (a box 12, a ball 1152).
Your own shapes, lights and camera in every frame: `kin learn world.frames`.
