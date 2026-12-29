# icons: your own small icons in a terminal, as large as you say
keys: icon icons terminal tui screen small size symbol button ikona ikony terminal mała rozmiar przycisk
An icon is one line high, like a letter, and two cells wide, which makes a square. Never use blocks, braille or `shell.paint` for icons: they need many cells. Write SVG paths in a square of 24 units; one path can have a color of its own, `"#ffffff M4 12h16"`:
```kin
const TRASH=["M4 7h16","M9 7v-3h6v3","M6 7l1 13h10l1 -13","M10 11v5","M14 11v5"]
const DONE=["M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0 -18z","M8 12l3 3l5 -6"]

start
 say icon(DONE,"x")+" finished" # in a line of text
 each line in icon(TRASH,"d",size:3).lines # 3 lines high, 6 cells wide
  say line+" text next to it"
 shell.grid("Icons")
 while shell.next_key()==""
  shell.icon(2,1,1,"green",DONE,"x") # x, y, lines, style, paths, instead
  shell.put(5,1,"finished","") # 2 cells and a space
  shell.icon(2,3,4,"red on #202020",TRASH,"d") # larger: 4 lines, 8 cells
  shell.show()
 shell.close()
```
The last text (`"x"`) stands there when a terminal shows no pictures.
Pictures work in the Kinetica terminal and in Windows Terminal from version 1.22. Look at your screen: `KIN_SCREEN="80x24 wait2 save:a.png" kin run main.kin` makes a picture of it.
Useful: plus `M12 5v14` `M5 12h14`; cross `M6 6l12 12` `M18 6l-12 12`; check `M5 12l5 5l9 -10`; circle `M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0 -18z`; pencil `M4 20h4l11 -11l-4 -4l-11 11z` `M13 7l4 4`.
Whole example: `examples/todo_terminal.kin`.
