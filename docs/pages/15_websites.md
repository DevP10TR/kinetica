# Websites
There are two ways. With `web.run` you write a page from ready parts and never see HTML. With `web.open` you answer every request yourself, for an API or your own HTML.

## A page from parts
`web.run(port, visit)` calls your function once for every visitor. Its variables belong to that visitor alone, so there is no session to manage.
```kin
to visit()
    name = ""
    while web.show()
        web.title("Guests")
        name = web.input("Name", name)
        if web.button("Sign") and name != ""
            shared.push("guests", name)
            name = ""
            web.message("Thank you")
        each guest in shared.list("guests")
            web.text(guest)

start
    shared.file("guests.txt")
    if not web.run(8080, visit)
        say "port 8080 is busy"
```
- The loop runs again after everything that the visitor does.
- A part gets its present value and gives back the new one: `name = web.input("Name", name)`.
- Two parts of one kind need different labels.
- `web.row()`, `web.card()`, `web.side()` and `web.columns(3)` go on until `web.end()`.

## Several pages
```kin
to visit()
    while web.show()
        web.bar()
        web.row()
        web.link("Home", "/")
        web.link("About", "/about")
        web.end()
        web.end()
        match web.path()
            "/"
                web.title("Home")
            "/about"
                web.title("About")
            else
                web.title("There is no such page")

start
    web.run(8080, visit)
```
`web.go("/about")` sends the visitor to another page.

## What all visitors share
| Function | What it does |
|---|---|
| `shared.get(name) -> text`, `shared.set(name, text)` | one value |
| `shared.add(name, n) -> int` | adds to a number and gives the new one, also when two visitors click at the same moment |
| `shared.push(name, text)`, `shared.list(name) -> [text]`, `shared.remove(name, text) -> flag` | a list |
| `shared.file(path)` | keeps all of them in a file |

Pages of other visitors show a change after their next click, or with `web.refresh(5)` every five seconds. For more data use a database: `kin doc databases`.

## An API
```kin
thing Item
    name: text
    price: num

start
    items = [Item(name: "tea", price: 2.5)]
    if not web.open(8080)
        say "port 8080 is busy"
        exit(1)
    while web.next()
        if web.method() == "GET" and web.path() == "/items"
            web.send_json(json.write(items))
        else if web.method() == "POST" and web.path() == "/items"
            item: Item? = json.read(web.body())
            if let i = item
                items.push(i)
                web.status(201)
                web.send_json(json.write(i))
            else
                web.status(400)
                web.send_text(error())
        else if web.match("/items/:n")
            n = parse_int(web.part("n")) ?? -1
            if n >= 0 and n < items.len
                web.send_json(json.write(items[n]))
            else
                web.status(404)
                web.send_text("no such item")
```
- `web.next()` waits for a request. Answer it with one `web.send...`; without an answer the visitor gets 404.
- `web.status(code)` stands before the answer.
- What comes from outside goes into HTML only through `web.escape(text)`, and into SQL only through `?`.

## Encrypted, with https
Give the server a certificate before it opens, and every connection is encrypted.
```kin
start
 if not web.secure("site.pfx",env("SITE_PASSWORD")??""):say error()
 else if web.open_all(443):while web.next():web.send("<h1>Hello</h1>")
```
- It works the same before `web.run`.
- A certificate for your name comes for example from Let's Encrypt. `openssl pkcs12 -export -inkey key.pem -in cert.pem -out site.pfx` turns its files into one.
- `web.secure("","")` makes a certificate by itself, only for trying: browsers warn of it.
- Keep the password out of your code, as above.

## Trying it without a browser
`KIN_WEB` holds steps, and the program prints the pages as text:
```
KIN_WEB="/ ; input Name=Ann ; click Sign" kin run main.kin
KIN_WEB="GET /items ; POST /items {\"name\":\"milk\",\"price\":1.2}" kin run main.kin
```

## Asking other websites
`web.get(url)` gives a `text?`, `web.download(url, path)` a flag, and `error()` the reason. With headers or another method:
```kin
start
    reply = web.ask("POST", "https://example.com/api", ["Content-Type: application/json"], "[]")
    if let r = reply
        say r.status, r.text.len
    else
        say error()
```

## Limits
A body may have 10 MB, the headers 32 KB. `web.open` and `web.run` answer only this computer; `web.open_all` and `web.run_all` the whole network. There is no HTTPS in it: on the internet put a server such as Caddy in front.
