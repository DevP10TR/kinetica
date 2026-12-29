# terminal: how the Kinetica terminal is made and how to change it
keys: terminal emulator console tabs konsola karty
It is a Kinetica program in `terminal/`; build it with `kin build terminal/main.kin -o terminal/terminal.exe`.
main.kin    window, tabs, menu, mouse, copying. `PROFILES` is the list of programs in the menu
look.kin    the page with the settings (ctrl+,): `SCHEMES` of colors, `FONTS`, cursor, the shortcut in the Start menu
grid.kin    the cells, and the codes that programs send (`feed`); colors are in `NAMES`, `FRONT`, `BACK`
keys.kin    what a program gets for a key (`bytes`)
icons.kin   all icons; add a function with `draw.icon`
The first tab is the Kinetica shell (`kin` without arguments): it runs Kinetica code, `kin` commands without `kin`, and its own commands. Commands of Windows, cmd and PowerShell do not exist in it.
Its own short commands: `go FOLDER` (`go back`, `go` alone: home), `up`, `show` (names and sizes, `show FILE`: its text), `add FOLDER`, `copy FILE [PLACE]`, `move FILE PLACE`, `name FILE NEW`, `bin FILE` (recycle bin), `find TEXT [PLACE]`, `files NAME`, `size`, `open FILE`, `run FILE`, `clear`. Computer: `programs`, `end NAME`, `net [ADDRESS]`, `get ADDRESS [FILE]`, `now`, `info`, `set [NAME = VALUE]`. Between them: `show | find a > b.txt`. Background: `bg COMMAND`, `bg`, `wait N`, `out N [WORD]`, `stop N`, `wait 5s`. Other programs are added once: `link git python`, `link NAME = FILE OR COMMAND`, `links`, `unlink NAME`. `kin do` for agents still runs everything.
Icons in text and in full-screen programs: `kin learn icons`.
`terminal.exe COMMAND` runs a command in the first tab. Keys: ctrl+shift+t new tab, ctrl+shift+w close, ctrl+tab next, ctrl+c copies selected text, ctrl+v pastes, ctrl+= and ctrl+- size, ctrl+, settings; tabs are moved with the mouse, ctrl+shift+f find (F3 next), ctrl+shift+k or `clear` an empty page.
Test without a window (a program needs real time, so use `sleep`):
KIN_WINDOW="1115x628 wait3 sleep:2000 wait3 l s enter sleep:900 wait3 save:a.png close" terminal/terminal.exe
