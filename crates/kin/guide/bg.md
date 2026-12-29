# bg: work while the screen goes on: commands, AI models, searching files
keys: background async await thread threads concurrent agent agents subagents streaming stream model llm api search grep files freeze tło tle równolegle agenci szukanie zacina
Nothing here waits. `start` gives a number; ask for its new text once in every frame. Any number of them can run.
```kin
start
 ids=["one","two","three"].map(to(name) bg.run("echo {name}"))
 texts=ids.map(to(id)"")
 each frame in 0..500
  each i in 0..ids.len:texts[i]+=bg.read(ids[i]) # what is new, or ""
  if not ids.any(to(id) bg.running(id)):break
  sleep(10) # an app draws here instead
 say texts.map(to(t) t.trim)
```
bg.run(command) -> int                      a command of the system shell; its output and errors
bg.ask("POST", url, headers, body) -> int   like `web.ask`; the answer comes in parts, for models that stream
bg.find(folder, word) -> int                all files with a word, any case; lines `path\tline\tcolumn\ttext`; skips .git, node_modules and such
bg.read(id) -> text     bg.running(id) -> flag   false when it ended and all is read
bg.code(id) -> int      exit code, HTTP status (0: no connection) or number of lines found; -1 until known
bg.stop(id)             ends it and all that it started; tasks also end with the program
A program that needs keys or a screen: `process.start`. Your own function: `t = bg work(x)`, `t.done`, `t.wait`: `kin learn parallel`.
