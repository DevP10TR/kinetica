# shell: programs in the ordinary terminal, line by line: colors, tables, questions, progress
keys: shell terminal console cli script command line color colour table choose menu question progress bar text output kinx skrypt terminal kolor tabela pytanie postęp
```kin
start
 name=ask "Name? "
 say shell.color("Hello {name}","bold green")
 n=shell.choose("What to do?",["Copy","Count"]) # arrows and enter; -1 when nothing was chosen
 if n<0:exit(1)
 each i in 0..=100
  shell.progress("Working",num(i)/100.0) # one line that fills up
  sleep(10)
 shell.table(["File","Size"],[["a.txt","12"],["long.txt","4"]])
```
shell.color(text, style) -> text: `bold dim underline reverse`, a color, `on` a color, as in "bold white on #1f6feb"
shell.clear() empties the terminal
Without a terminal (into a file, for an AI agent) all of it is plain text, and `choose` reads a number.
Save it as `NAME.kinx` and a double click runs it. Commands inside: `kin learn process`. Options: `kin learn cli`.
Every letter by its place, for games: `kin learn shell.grid`. Apps with buttons, lists and panes: `kin learn kui`.
