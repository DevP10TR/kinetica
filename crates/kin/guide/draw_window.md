# draw.window: a real window for `draw`, with mouse and keys; clipboard
keys: draw window windows okno okna gui aplikacja graphics game gra mouse mysz keyboard animation animacja clipboard schowek paint snake okienko
Draw the whole frame every time with `kin learn draw`, then `show`.
```kin
to button(x:num,y:num,label:text)->flag
 over=draw.mouse_x()>=x and draw.mouse_x()<x+120.0 and draw.mouse_y()>=y and draw.mouse_y()<y+36.0
 color="blue"
 if over:color="bright_blue"
 draw.round(x,y,120,36,8,color)
 draw.text(x+16.0,y+8.0,label,15,"bold white")
 give over and draw.clicked()

start
 draw.open("Hello",640,400) # title, width, height
 x=40.0
 goal=40.0
 while draw.show() # shows the frame; false after closing
  key=draw.key() # "" when nothing was pressed
  if key=="esc":break
  if draw.held("right") # true as long as the key is down
   goal+=5.0
  animate x to goal over 200 # glides, a bit in every frame
  draw.clear("#1e1e2e")
  draw.circle(x,200,20,"orange")
  if button(40.0,40.0,"Move"):goal+=100.0
```
`show` comes first in the loop: it also reads the keys and the mouse for the next frame.
draw.width() height() -> num   the user can resize the window, so ask in every frame
draw.mouse_x() mouse_y() -> num   clicked() pressed() -> flag   wheel() -> num, up is positive
draw.right_clicked() -> flag   draw.pointer("text")   also "arrow", "hand", "wait"
Your own title bar: `draw.open_bare(title, w, h)`, then in every frame `draw.drag_area(x, y, w, h)` for the part that moves the window, and your buttons call draw.minimize() maximize() close(). maximized() -> flag
draw.title(text)   draw.focused() -> flag   draw.quit()
clipboard.get() -> text   clipboard.set(text) -> flag
Keys: `a` `A` ` ` up down left right enter esc tab backspace delete home end pageup pagedown insert f1 ctrl+c shift+tab ctrl+shift+v. One key per call: use `while` to read all.
Test without a window, one step per frame:
KIN_WINDOW="640x400 wait20 a @100,60 look save:a.png q" kin run main.kin
`@x,y` clicks, `press:x,y move:x,y up:x,y right:x,y wheel:1` move the mouse, `hold:right` and `release:right` hold a key, `look` prints the frame as letters, `save:` writes it, `close` closes the window, `sleep:500` waits in real time for another program.
