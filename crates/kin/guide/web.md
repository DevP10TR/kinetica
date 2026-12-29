# web: websites from ready parts, without HTML
keys: web page website site webpage page web app frontend browser button form input login chat blog shop visitor online strona witryna internet formularz przycisk czat sklep logowanie gość
`web.run` calls your function once for every visitor, on a thread of its own: its variables belong to that visitor. Parts work like those of `kui`.
```kin
to visit()
 text=""
 while web.show() # draws the page again after everything that happens
  web.side() # menu on the left, until `end`
  web.link("Home","/")
  web.link("About","/about")
  web.end()
  if web.path()=="/about"
   web.title("About")
   web.text("Made with `Kinetica`, **no HTML**.")
   continue
  web.title("Shopping")
  web.row() # next to each other, until `end`
  text=web.input("What",text)
  if web.button("Add") and text!=""
   shared.push("list",text) # seen by all visitors
   text=""
   web.message("Added")
  web.end()
  each item in shared.list("list")
   web.card()
   web.text(item)
   if web.button("Remove"):shared.remove("list",item)
   web.end()

start
 shared.file("list.txt") # keeps the shared values
 if not web.run(8080,visit):say "port 8080 is busy"
```
web.title(t) heading(t) text(t) note(t) code(t, "kin") line() space(h) list([text]) table([text], [[text]]) progress(0.5)
web.link(t, "/path" or "https://...") image("a.png", width; 0: as it is) file(t, path) a download, icon(size, color, paths) as draw.icon
web.button(t) -> flag   web.ask(label, text) password(label, text) area(label, text, lines) -> text
web.check(label, on) toggle(label, on) -> flag   slider(label, x, from, to) -> num   choose(label, [text], i) tabs([text], i) -> int
web.search(label): finds among the links below it   web.html(t): your own HTML, only if you must
Until web.end(): web.row() card() side() columns(n), where each card is one cell. web.wide(): use the whole width
web.theme("dark" or "light", else as the system) accent(color) back(color) name(title of the tab) message(t)
web.path() -> text   web.go("/path")   web.refresh(seconds): again without a click, to show what others did
web.keep(name, text), web.kept(name) -> text: remembered by this browser, visible to its owner: no secrets
shared.get(name) -> text  set(name, text)  add(name, n) -> int  push(name, text)  list(name) -> [text]  remove(name, text) -> flag
web.run(port, f) only this computer, web.run_all(port, f) the whole network; false if the port is busy
web.write("site.html", f) -> flag: all pages that links reach in one file, for any host; buttons do nothing there
Test without a browser: KIN_WEB="/ ; input What=milk ; click Add ; /about" kin run main.kin   (second `Remove`: click Remove~2)
Animations, boxes, colors, pictures: `kin learn web.look`. An API, your own HTML, or data from other sites: `kin learn web.server`.
