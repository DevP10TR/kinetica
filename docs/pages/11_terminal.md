# The terminal, for you and for AI
`terminal/terminal.exe` is our own terminal, written in Kinetica. It understands Kinetica code and has commands of its own. Commands of Windows, such as `dir` or `ipconfig`, do not exist in it; when you type one, it tells you the Kinetica one.

A line starts with the folder you are in. The wave `~` is blue, and turns red after a command that failed.
```
C:\Kinetic ~ go examples
C:\Kinetic\examples ~ 2 + 2
4
C:\Kinetic\examples ~ go E:\My games
E:\My games ~ show | find .txt
```
The name of a folder alone, such as `E:\My games`, goes there too. You may also type `/` instead of `\`.

`terminal.exe` is a program with its own window. Start it with a double click; no other terminal is needed.

Tasks in the background: our terminal shows them behind the button next to "minimize". In Windows Terminal the tab says how many run, and they are listed under the line where you type.

## Your own icons
`icon(paths, "x")` in a line of text and `shell.icon(...)` in a full-screen program show an icon as high as one line; the program may ask for more lines. They are real pictures in our terminal and in Windows Terminal from version 1.22. `shell.paint` shows drawings and photos the same way. See `examples/todo_terminal.kin` and `kin learn icons`.

`Ctrl+Shift+F` looks for a word in everything that was printed.

| Command | What it does |
|---|---|
| `go games`, `go back`, `up` | changes the folder |
| `show`, `show notes.txt` | what is in the folder, the text of a file |
| `clear` | an empty screen; `Ctrl+L` does the same |
| `add games` | makes a folder |
| `copy a.txt`, `move a.txt games` | makes a second one, puts it somewhere else |
| `name a.txt b.txt`, `bin a.txt` | gives it another name, puts it into the recycle bin |
| `find hello`, `find hello a.txt` | lines with this text in all files here, or in one |
| `files photo`, `size` | files with this word in their name, how much room everything takes |
| `open a.pdf`, `open .` | opens it in its program, opens the folder in a window |
| `programs`, `end notepad` | what runs on the computer, ends it |
| `net`, `net example.com` | your address in the network, does that computer answer |
| `get https://a.com/b.zip b.zip` | fetches a file from the internet |
| `now`, `info`, `set` | the time, the computer, variables for programs |
| `run game.kin` | runs a program |
| `bg npm run dev` | starts something and lets it run in the background |
| `bg`, `jobs all` | what is running in this window, or everywhere |
| `wait 1`, `wait 5s` | waits for bg 1, waits five seconds |
| `out 1`, `out 1 error` | what bg 1 printed, only the lines with that word |
| `stop 1` | ends bg 1 |

Signs between commands: `show | find kin` gives what one prints to the next, `find error > list.txt` writes it to a file, `check a.kin && run a.kin` runs the second when the first is fine.

## Your programs
Nothing from Windows works by itself. You decide what belongs here, once:
```
C:\Kinetic ~ git status
`git` is not added here; type: link git
C:\Kinetic ~ link git python npm
C:\Kinetic ~ link notes = E:\My notes\notes.exe
C:\Kinetic ~ links
C:\Kinetic ~ unlink python
```
`link NAME = FILE OR COMMAND` works for every file and every command, also one of Windows.

## Your own start.bat, in Kinetica
A line that starts with `$` runs a command. The rest of the program is ordinary Kinetica, so it can ask, decide and repeat:
```kin
start
    say "Starting..."
    if not file_exists("node_modules")
        $ npm install
    port = ask "Port: "
    $ set PORT={port}
    $ npm run dev
```
- A command that fails stops the program and names the line.
- `kin run start.kinx` runs it, `kin build start.kinx` makes `start.exe`.
- After `kin install` a double click runs `.kinx` files. The window stays open until you press Enter, so you can read what happened. A `.kin` file opens in the program that you choose in Windows; the editor of Kinetica is the command `kin code FILE`.

## For AI agents
An agent uses one command instead of bash and PowerShell:
```
kin do "git status"
kin do "npm test"
kin bg "npm run dev"
kin out 1 error
```
- The output has no colors, no repeated lines and at most 60 lines, so it costs few tokens. The rest can be searched with `out`.
- The exit code stays the same as that of the command.
- It never hangs: after 100 seconds the command goes on in the background, and the agent gets its number.
- A mistake gives one line, never a help text.
- `$x = 3; $x * 2`, `dir | findstr a` and Kinetica code all work in the same place.

`kin learn "what I build"` gives a model only the page it needs. `kin hook` checks every file that an agent changes; `kin learn agents` shows how to connect it. The whole guide in one file is `llms.txt`.
