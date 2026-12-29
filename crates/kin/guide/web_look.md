# web.look: animations, boxes, colors and drawings of a website
keys: web website animation animate motion motions animacja animacje ruch hover scroll transition landing hero gradient style css beautiful ładna strona look design colors logo moving
```kin
to wave(ahead:num,color:text)
 each i in 0..=60
  x=num(i)*4.0
  y=60.0-40.0*sin((num(i)*6.0+ahead)*0.0174533)
  if i==0:draw.start(x,y)
  else:draw.to(x,y)
 draw.stroke(6,color)

to visit()
 while web.show()
  web.wide()
  web.style("page","#e8eaf0 on #0b0d12 accent #6ba1ff") # letters on background
  web.style("button","bold white on #2563eb to #7c3aed round 20") # a color that changes
  web.motion("draw 1500 float") # until `end`: the lines draw themselves, then it floats
  draw.canvas(240,120,1)
  wave(0.0,"white")
  wave(90.0,"#3b82f6")
  web.drawing(320) # what `draw` made, 320 wide; 0: as it is
  web.end()
  web.motion("rise blur 700 each 120") # its parts come one after another
  web.title("Kinetica")
  web.text("Fast and small.")
  if web.button("Start"):web.go("/start")
  web.end()
  web.motion("rise 500 each 80 over lift") # when they are scrolled into view
  web.columns(3)
  each t in ["One","Two","Three"]
   web.card()
   web.heading(t)
   web.end()
  web.end()
  web.end()

start:web.run(8080,visit)
```
web.motion(words), until `web.end()`. Appearing, also several together: fade rise fall left right grow blur draw (lines of icons and drawings)
 then a number: milliseconds. `wait 300` before it starts, `each 80` between one part and the next
 Under the mouse: `over lift`, `over grow`, `over glow`. Without an end: `float` `pulse` `spin` `flow` (light runs along lines), then milliseconds for one round
 Changing to another page glides by itself. `still`: nothing on this page moves. People who switched animations off in their system see none.
web.box(style), until `web.end()`: `web.box("center on #161b22 to #1f2937 round 20 pad 40")`
web.style(part, style): the words of `kin learn style`, as in `kui`. Parts: page bar title text weak link button input list head card tabs check slider progress line code menu message; `button over`, `button Send` for one
web.drawing(width): each visitor has a picture of their own, so draw it in every round
web.bar(): a line at the top that stays, until `web.end()`; put one `web.row()` in it   web.contents(): "On this page" at the right, made of the headings
web.tile("/path"), until `web.end()`: a card that is a link as a whole, for `web.columns`
In a `web.row` a box with `wide 260` keeps its width and a box without it takes the rest; on a phone they go below each other
Only on websites, words of a style: `mono` letters of one width, `size 72` letters (smaller on a phone), `white into #6ba1ff` letters that change color, `glow #2563eb` light around
A color can be two, for the light and the dark theme: `web.style("page", "#0f172a|#e6edf3 on #ffffff|#0b0d12")`; also in web.box, web.icon and web.accent
Blocks of `web.code` have a button that copies them.
