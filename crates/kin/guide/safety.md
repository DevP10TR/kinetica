# safety: passwords, input of others, what the language guards
keys: safety safe security secure password passwords login injection xss csrf attack token secret bezpieczeństwo bezpieczny hasło hasła logowanie
```kin
thing User(name:text,kept:text)

to sign_in(users:[User],name:text,word:text)->flag
 if let u=users.find(it.name==name):give hash.check(word,u.kept)
 give false

start
 users=[User(name:"Ann",kept:hash.password("blue horse"))]
 say sign_in(users,"Ann","blue horse"),sign_in(users,"Ann","x")
 say hash.secret(16).len
```
- Passwords: `hash.password`, `hash.check`. Never keep them as they are, nor as `hash.text`.
- Tokens, codes, names of sessions: `hash.secret(16)`, never `random`.
- Databases: values only through `?`: `db.rows(id,"select * from t where name=?",[name])`.
- Pages of KUI escape every text themselves. In `web.send(html)` do it with `web.escape(s)`.
- A path from a visitor: never `read_file(web.query("f"))`; allow names from a list.
- `process.run(words)` with text of others: do not; `&` in it starts another program.
- `json.read` gives `none` for broken data: handle it, do not `!` it away.
- Hidden letters, and names with letters that only look Latin, are the error E126, also in comments and packages.
- Guarded always: places in lists (R03), numbers too large (R01), missing values (types), no shared variables between threads.
- Code you do not trust: `kin run --only files,web app.kin` (also `check`, `build`). Rights: `files` (in this folder), `disk` (all files), `web`, `programs`, `dll`, `env`, `none`. A word without its right is E127 before the start, a file outside R17.
- A package gets only the rights in `packages.txt`. `kin add` asks a person when it wants some; never add `--allow` on your own.
- `programs` and `dll` go around all others. Not guarded: endless loops, memory.
