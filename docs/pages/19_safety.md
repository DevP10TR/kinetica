# Safety
What the language guards by itself, what you have to do, and what it does not promise.

## What cannot go wrong
| Mistake | What happens instead |
|---|---|
| reading past the end of a list | the program stops with R03 and the line |
| a number too large for its type | the program stops with R01 |
| using a value that is missing | the compiler does not allow it: `T?` has to be handled |
| using memory that was freed | there are no pointers and no `free` in the language |
| two threads changing one variable | `bg` gets copies; common values go through `shared` |

These checks stay in programs made with `kin build`.

## Passwords
```kin
start
    kept = hash.password("blue horse")
    say hash.check("blue horse", kept), hash.check("Blue horse", kept)
    say kept.split(" ")[0..2]
```
```out
true false
["pbkdf2-sha256", "600000"]
```
- Keep the text that `hash.password` gives, for example in a database. The password itself is not in it.
- Two people with the same password get different texts, because each has random letters of its own in it.
- One check takes about 0.15 s on purpose: whoever steals the texts needs as long for every guess.
- `hash.text(word, "sha256")` is not for passwords: it is so fast that millions can be tried in a second.

## Random letters
| Function | For |
|---|---|
| `random(1, 6)` | games, samples, tests |
| `hash.secret(16)` | names of sessions, codes in links, keys |

`random` begins with a number that Windows gives, but who sees enough of its numbers can compute the next ones.

## Databases
Values go through `?`, never into the text of the command:
```kin
start
    id = db.open(":memory:") ?? 0
    db.run(id, "create table t(name text)", [])
    evil = "x'); drop table t; --"
    db.run(id, "insert into t values(?)", [evil])
    say db.value(id, "select count(*) from t", []) ?? "gone"
```
```out
1
```

## Websites
- Pages made with KUI escape every text, so nobody can put a script into a name.
- With `web.send` you write the HTML yourself: put texts of others through `web.escape`.
- Cookies are `HttpOnly` and `SameSite=Lax`; with https also `Secure`.
- A request may have 10 MB, its header 32 KB; more is refused.
- Keys of maps fall on other places in every run, so that a visitor cannot easily choose keys that make a map slow.
- `web.open` and `web.run` speak http. On the internet call `web.secure` first, or put a server with https before it, such as Caddy or nginx.

## Code that hides something
Letters can be invisible, turn the direction of a line around, or look like a Latin letter and be another one. Code with them can show one thing and do another, to people and to AI models alike. Kinetica does not take them, not even in comments: the error is `E126`, and `kin fix` removes them. Letters of every language stay fine in names and texts, and emoji too. When a text needs such a letter, write `\u{200b}`, so that everybody sees it.

## Rights
A program can normally do all that you can. When you did not write it, or a model wrote it, say what it may use:
```
kin run --only files,web app.kin
```
| Right | It allows |
|---|---|
| `files` | files in the folder where the program starts, and in the folders below |
| `disk` | all files |
| `web` | the internet, websites of its own, connections |
| `programs` | other programs and commands |
| `dll` | functions from `.dll` files, and memory without checks |
| `env` | variables of the environment, and the clipboard |
| `none` | nothing of these |

A word that needs another right is the error `E127`, before the program starts. A path that leads out of the folder ends the program with `R17`. `kin check` and `kin build` take `--only` too; a built program keeps its limit on files.
`programs` and `dll` are as strong as all rights together: a program that is started knows no limits, and neither does a `.dll`.

Packages have rights as well. `kin add` finds out what the code of a package needs and asks you. Without a person there it adds nothing and says what to write, for example `kin add ann/maps --allow web`. `packages.txt` keeps the answer, and a new version that wants more asks again. Files of a package are not held in a folder: for that start the program with `--only`.

## Packages and other programs
- `packages.txt` keeps the exact version and the sum of all files. Changed files are not taken.
- A package has only the rights that you gave it; see below.
- `process.run` gives its text to Windows. Never put text of others into it.
- Functions from a `.dll` work without the checks of the language.

## Not promised
- Nobody outside has examined Kinetica yet; the author has looked for holes, and what was found is in the notes of the releases. Do not build a bank with it.
- `kin update` compares the SHA-256 of the new program with the one that GitHub shows. That finds damaged files; it does not help when somebody steals the account of the author there. So nothing is installed by itself: you decide when. The shell asks GitHub at most once an hour which version is the newest, and tells nothing about you; `kin update off` ends that.
- A server takes at most 1000 connections, and 100 from one computer, websockets too; each with a body of up to 10 MB and a form of up to 1000 fields. Connections of this computer itself are not limited, for a proxy may stand there. `KIN_VISITS=300` sets another number, which then counts for all, and `KIN_VISITS=0` no limit: for a proxy on another computer. Many computers together can still use up all places; against that only a service in front helps. Connections of `net.accept` are counted by nobody but your program.
- A package with few rights may call functions of your other packages, and those work with their own rights.
- An endless loop is not stopped, and a program may use all the memory there is.
