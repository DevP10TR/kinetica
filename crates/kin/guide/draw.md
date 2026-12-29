# draw: your own svg icons, shapes, curves and text; saves svg and png
keys: draw photo jpg sprite drawing icon icons svg png path picture image graphics shape shapes logo canvas chart ikona ikony ścieżka rysuj rysowanie obraz obrazek grafika wykres kształt
There are no ready icons: make each one as a function. The paths are the text of `d` in SVG, in a square of 24 units; lines are 2 wide with round ends.
```kin
to keyboard(x:num,y:num,size:num,color:text)
 draw.icon(x,y,size,color,["M2 8a2 2 0 0 1 2 -2h16a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-16a2 2 0 0 1 -2 -2l0 -8","M6 10l0 .01",  # a dot
  "M10 14l4 .01",])

to star(x:num,y:num,size:num) # filled, or with several colors
 draw.push() # remember the position
 draw.shift(x,y)
 draw.scale(size/24.0)
 draw.path("M12 2l3.1 6.3l6.9 1l-5 4.9l1.2 6.8l-6.2 -3.2l-6.2 3.2l1.2 -6.8l-5 -4.9l6.9 -1z")
 draw.fill("yellow to orange") # from top to bottom
 draw.pop() # back to the old position

start
 draw.canvas(24,24,10) # w, h, pixels per unit
 keyboard(0.0,0.0,24.0,"blue")
 say draw.look(48) # the picture as letters: check your icon
 say draw.save("keyboard.svg"),draw.save("keyboard.png")
```
To copy an SVG icon, take every `d="..."`, without the empty frame `M0 0h24v24H0z`. `kin check` finds mistakes in paths.
draw.clear(color)   draw.rect(x, y, w, h, color)   draw.round(x, y, w, h, corner, color)
draw.circle(x, y, r, color)   draw.line(x1, y1, x2, y2, width, color)
Path by hand: draw.start(x, y) to(x, y) curve(x1, y1, x2, y2, x, y) close(), then fill(color) or stroke(width, color)
draw.text(x, y, text, size, style)   x, y is the top left corner; style: "bold italic mono red"
draw.picture(x, y, w, h, "photo.jpg") -> flag   png, jpg, gif, bmp; w or h 0: as it is; false if it cannot be read
draw.font("Consolas") -> flag: another font for `mono`, "" the usual one; false if it is not installed
draw.text_width(text, size, style)   draw.text_height(size, style)   draw.snap(x) -> num: the nearest edge of a screen dot, for areas without a seam
draw.turn(degrees) clockwise around the current 0, 0; use it after `shift`
Plain numbers and int are fine for all sizes.
Colors: black red green yellow blue magenta cyan white gray orange pink purple brown bright_red ... none, "#rrggbb", "#rrggbbaa" (aa: 00 clear, ff solid).
In a window: `kin learn draw.window`. In a terminal: small icons `kin learn icons`, a large picture `shell.paint(x, y, w, h)`.
