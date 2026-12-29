# commands: programs like start.bat, lines with `$`
keys: kinx bat batch cmd script scripts start.bat start.kinx run commands launcher install setup deploy double click automation skrypt uruchom polecenia dwuklik
A line that starts with `$ ` runs a command of cmd, as it stands. It writes to the same window, and you can answer its questions.
```kin
start
 say "Starting..."
 if not file_exists("node_modules")
  $ npm install
 port=3000
 each name in ["api","web"]
  $ echo {name} on port {port}
 $ cd app
 $ set MODE=test
 $ npm run dev
```
`{x}` puts a value in; `{{` and `}}` are plain braces. `$ cd` and `$ set` stay in force for the lines after them.
A command that fails stops the program and names the line: `R10 start.kinx:4:9 exit 1: npm install`. When a failure is fine, or you need the output: `text = process.run("git status")`, then `process.code()`.
Call the file `start.kinx`: after `kin install` a double click runs it and keeps the window open, like `kin open start.kinx`. A `.kin` file opens in the program chosen in Windows; `kin code FILE` is the editor. The language is the same. `kin run start.kinx` runs it, `kin build start.kinx` makes `start.exe`.
