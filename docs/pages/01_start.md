# Start here
Kinetica is a programming language for people and for AI models. It has few words of its own, runs about as fast as C++ and Rust in our small tests, and becomes one `.exe` file that needs nothing else.

Everything is in one file, `kin.exe`: the compiler, the terminal commands, the library and the guide. There are no packages to install.

## Your first program
Write this into a file called `hello.kin`:
```kin
start
    name = ask "What is your name? "
    say "Hello, {name}!"
```
Run it:
```
kin run hello.kin
```
- `start` is where every program starts.
- The lines that belong to it are moved to the right by 4 spaces. There are no brackets or colons around them.
- `ask` asks a question and gives back the answer as text.
- `{name}` inside quotes puts a value into the text.

## The commands you need
| Command | What it does |
|---|---|
| `kin run hello.kin` | runs the program at once |
| `kin check hello.kin` | looks for mistakes, prints `OK` when there are none |
| `kin fix all` | repairs the mistakes that have one clear repair |
| `kin build hello.kin` | makes `hello.exe`, which you can give to anyone with Windows |
| `kin live hello.kin` | checks again every time you save |
| `kin into shop` | puts Kinetica into the folder `shop`: `AGENTS.md` for AI models and the language itself in `.kin`. Without a name: into this folder |
| `kin install` | the command `kin`, icons for `.kin` and `.kinx`, a double click and the terminal; `kin install off` undoes it |
| `kin update` | the newest version from GitHub, taken only with the signature of the author; `kin update back` returns to the one before. An installed Kinetica looks once a day by itself when you open its shell, and the next window has the new version; `kin update off` stops that, `kin update on` begins it again |
| `kin learn "a todo list"` | shows how to write what you describe |
| `kin explain E204` | says more about one error |

## When something is wrong
Kinetica checks the whole program before it starts. An error names the file, the line and the column, and often the repair:
```
E204 hello.kin:3:11 expected text, got int
  fix F1: text(...)
```
Run `kin fix F1` and the repair is made for you.
