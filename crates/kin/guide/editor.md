# editor: parts for big kui apps: panels, a field for code, search windows, menus, tabs, a terminal
keys: editor ide code syntax highlight panel panels pane split columns menu palette command commands shortcut shortcuts dialog tabs diff terminal shell tooltip edytor kodu panele okienko skrót skróty zakładki podpowiedzi
After `kui.terminal(title)`, or `kui.window(title, w, h)`: the same look in a window of its own.
```kin
start
 code="start\n    say 1\n"
 old=code
 kui.terminal("Editor")
 while kui.show()
  do=kui.commands(["Save  ctrl+s","Find a file  ctrl+p","Quit"])
  if do==1:kui.pop("files") # opens what has this name
  else if do==2:break
  kui.columns("main",[240,0]) # panels side by side; 0 takes the rest, below 0 keeps its size
  kui.pane("FILES")
  kui.text("main.kin")
  kui.end()
  kui.pane("")
  kui.mark("main.kin",2,"E204 a message at line 2")
  code=kui.code("main.kin",code,"kin",0) # h 0: all that is left
  kui.end()
  kui.end()
  pick=kui.palette("files","Open a file",["main.kin","notes.md  detail"])
  if pick>=0:kui.message("chosen {pick}")
  kui.status("line {kui.line_at("main.kin")}","ctrl+k all commands")
```
Panels: kui.columns(name, sizes)  kui.stack(name, sizes) (one above another), in them a kui.pane(title) for each size. One of them can lie in the other without a pane. Each until kui.end(). Borders move with the mouse, a panel scrolls.
These give the number of the line chosen in this frame, else -1. Two spaces: a detail or keys on the right, `-`: a line.
kui.commands(items): the keys work, ctrl+k opens a search   kui.menu(label, items)   kui.context(name, items): right click on the part before
kui.palette(name, hint, items): search   kui.results(name, hint, items): you search by kui.typed(name)   kui.confirm(name, text, buttons)
kui.question(name, text, start) -> text?   All but `commands`, `menu`, `context` open with kui.pop(name).
kui.key("ctrl+s") -> flag   kui.focus(name)   kui.tip(text): on the part before
kui.quit() -> flag: ctrl+q or the cross of the window; a program that asks for it is not closed, it ends its loop itself
kui.files(names, at) -> int: tabs with ×; then kui.closed() -> int
Code: kui.code(name, text, language or file, h) -> text: colors, undo, ctrl+f, ctrl+h, ctrl+space, ctrl+/, alt+up
kui.mark(name, line, text or "+" "~" "-" "stop" "now"), kui.suggest(name, items) before it   kui.word(name)   kui.picked(name)   kui.insert(name, text)
kui.line_at(name)   kui.column_at(name)   kui.gutter(name) -> int: the line whose number was clicked, or 0   kui.go(name, line, column)   kui.changes(name, old, new, language, h): a diff
kui.shell(name, command, h) -> flag: a terminal, "" is the shell of Kinetica   kui.send(name, text)   kui.stop(name)   kui.ready(name): it waits for a command
Styles: pane "pane head" split tab palette tip editor "editor chosen" number select found keyword string comment digit function type shell.
A whole editor: examples/editor.kin.
