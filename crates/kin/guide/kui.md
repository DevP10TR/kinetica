# kui: apps in the terminal or in a window from ready parts: buttons, fields, lists, tables, tabs
keys: kui app tui textual application desktop gui window form button field input checkbox slider list table tabs card sidebar notes settings dark theme okno aplikacja przycisk formularz pole suwak tabela karty notatki ustawienia todo
Parts go from top to bottom. A part takes the present value and gives back the new one, so keep it: `name = kui.input("Name", name)`.
```kin
start
 todos=["buy milk","call Ann"]
 text=""
 chosen=0
 dark=true
 kui.open("Todo",640,420)
 while kui.show() # draws a frame; false when the window is closed
  if dark:kui.theme("dark")
  else:kui.theme("light")
  kui.side(170) # a column on the left, until `end`
  kui.title("Todo")
  dark=kui.toggle("Dark",dark)
  kui.end()
  kui.row() # next to each other, until `end`
  text=kui.input("What to do",text)
  if kui.button("Add") and text!=""
   todos.push(text)
   text=""
   kui.message("Added") # shown at the bottom for 3 seconds
  kui.end()
  chosen=kui.list("todos",todos,chosen,200)
  if kui.button("Remove") and chosen<todos.len:todos.remove(chosen)
```
kui.open(title, w, h)   kui.show() -> flag   kui.close()   kui.theme("dark" or "light")   kui.accent(color)
kui.title(text)   kui.text(text)   kui.space(h)   kui.line()   kui.progress(0.5)   kui.message(text)
kui.button(label) -> flag   kui.link(label) -> flag: true in the frame of the click
kui.input(label, text) -> text   kui.area(label, text, lines) -> text
kui.check(label, on) -> flag   kui.toggle(label, on) -> flag   kui.slider(label, value, from, to) -> num
kui.choose(label, options, chosen) -> int   kui.tabs(names, chosen) -> int
kui.list(name, items, chosen, h) -> int   kui.table(name, headers, rows, chosen, h) -> int
kui.tree(name, lines, chosen, h) -> int: two spaces before a line for every step inward, `+ ` before a name: closed at first   kui.chart([num], h)
kui.row()   kui.card()   kui.side(w)   kui.box(style)   each until kui.end()
Colors, round corners: `kin learn style`. Panels, code, menus, search: `kin learn editor`. Talks with AI, markdown, pictures: `kin learn chat`.
In the terminal: `kui.terminal(title)` instead of `kui.open`; all parts stay the same. ctrl+q closes it.
Two parts of one kind need different labels. Tab moves between parts. All of `draw` works too. Letters by their place: `kin learn shell.grid`.
Test without a window: KIN_WINDOW="640x420 wait3 @300,40 t e a wait2 save:a.png close" kin run main.kin
