# shell.grid: every letter of the terminal by its place: games, animation, own tables
keys: shell grid screen tui terminal app table interactive ui interface keyboard mouse animation dashboard editor game gra aplikacja animacje menu manager menedżer snake full
Apps with buttons and fields are easier with ready parts: `kin learn kui`. Here you draw the whole frame yourself, then `show`.
```kin
start
 items=[["tea","2.50"],["milk","1.25"]]
 selected=0
 wide=0.0
 shell.grid("Shop")
 while true
  w=shell.width()
  h=shell.height()
  animate wide to num(w) over 300 # num; moves a bit in every frame
  shell.frame("Shop",0,0,int(wide),h-1,true) # title, x, y, w, h, active
  shell.cells("items",2,1,int(wide)-4,h-3,["Name","Price"],items,selected)
  shell.put(1,h-1,"up/down choose, q quit","dim")
  shell.show() # draws, waits for the next frame
  key=shell.next_key() # "" when nothing was pressed
  if key=="q":break
  if key=="down":selected=min(selected+1,items.len-1)
  if key=="up":selected=max(selected-1,0)
  if shell.clicked()
   row=shell.row_at("items",shell.mouse_x(),shell.mouse_y())
   if row>=0:selected=row
 shell.close()
```
Keys: `a` `A` ` ` up down left right enter esc tab shift+tab backspace delete home end pageup pagedown f1 ctrl+s wheelup wheeldown. ctrl+c always quits.
Styles: `bold dim underline reverse`, a color, `on` a color: `"bold yellow on blue"`, `"#ff8800"`. Colors: black red green yellow blue magenta cyan white gray bright_red ...
Icons as small as a letter: `shell.icon(x, y, 1, "red", paths, "d")`, `kin learn icons`. More: `kin learn shell.grid.more`.
