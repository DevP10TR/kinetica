# web.server: APIs, answers in your own HTML, asking other sites (websites from ready parts: `web`)
keys: web server http html json cookie serve api request header rest endpoint https ssl tls certificate certyfikat websocket serwer ciasteczko sieć
Call `web.next()` in a loop: it waits for one request and makes it the current one; false means the server was closed. Answer it with one `web.send` `web.send_text` `web.send_json` `web.send_file` or `web.redirect`. A request left without an answer gets 404.
```kin
start
 if not web.open(8080) # 127.0.0.1 only; web.open_all(8080) lets others in
  say "port is busy"
  give
 say "open http://127.0.0.1:8080"
 while web.next()
  if web.path()=="/":web.send(web.page("Home","<h1>Hello</h1><p><a href=\"/item/3\">item 3</a></p>"))
  else if web.match("/item/:id") # the path without the query
   id=web.part("id")
   web.send(web.page("Item","<h1>Item {web.escape(id)}</h1>"))
  else if web.method()=="POST" and web.path()=="/add"
   web.set_cookie("last",web.form("name"))
   web.redirect("/")
  else
   web.status(404)
   web.send_text("not found")
 web.close()
```
web.open(port) -> flag   web.open_all(port) -> flag   web.close()
web.secure("site.pfx", password) -> flag   before open or run: https; "" "" makes a certificate for trying
web.socket() -> int?   WebSocket: `kin learn net`
web.next() -> flag   web.method() path() body() -> text   web.query(name) form(name) cookie(name) header(name) -> text
web.match("/item/:id") -> flag, then web.part("id") -> text   web.status(code) before answering
web.send(text)   web.send_text(text)   web.send_json(text)   web.redirect(path)   web.set_cookie(name, value) (HttpOnly)
web.send_file(path) -> flag   a file inside the folder of the program, with the right content type
web.page(title, body) -> text   a whole HTML page with a small style: light and dark, cards, forms, buttons, tables
web.escape(text) -> text for HTML   web.url(text) -> text percent encoding   web.live() -> text a script that reloads the page when the server restarted
Asking others: web.get(url) -> text?   web.download(url, path) -> flag   `error()` tells why it failed
web.ask("POST", url, ["Content-Type: application/json"], body) -> WebReply? with `status: int` and `text: text`
Test without a network: KIN_WEB="GET / ; POST /add name=tea&price=2" kin run main.kin
The body limit is 10 MB and headers 32 KB; slow clients do not block other clients.

```
