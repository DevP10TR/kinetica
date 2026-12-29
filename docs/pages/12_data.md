# Data: JSON, internet, dates, patterns
## JSON
Programs and websites give each other data as JSON. You describe the data as a thing, and Kinetica fills it in:
```kin
thing Song
    title: text
    minutes: num
    tags: [text]

start
    text = json.write([Song(title: "Blue", minutes: 3.5, tags: ["calm"])])
    say text
    songs: [Song]? = json.read(text)
    if let list = songs
        say list[0].title
    else
        say error()
```
- A field that is missing in the text becomes empty: `0`, `""`, `false`, `[]`.
- A field of a wrong type gives `none`, and `error()` says which one: `JSON [0].minutes: expected a number, got "x"`.
- One value without a thing: `json.get(text, "0.title")`.

## The internet
```kin
start
    if let page = web.get("https://example.com")
        say "{page.len()} letters"
    else
        say error()
```
| Function | What it does |
|---|---|
| `web.get(url)` | the text at this address, or `none` |
| `web.download(url, path)` | puts it into a file |
| `web.ask(method, url, headers, body)` | sends data; the answer has `status` and `text` |

## Dates
A moment is a number of seconds. You turn it into text and back:
```kin
start
    now = time.now()
    say time.text(now, "Day, DD Month YYYY, hh:mm")
    say time.text(time.add(now, 2, "weeks"), "YYYY-MM-DD")
    if let day = time.read("24.12.2030", "DD.MM.YYYY")
        say "{(day - now) / 86400} days left"
```

## Patterns
A pattern describes what a text looks like. `\d` is a digit, `\w` a letter, `+` means one or more:
```kin
start
    text = "Call 600 100 200 or write to ann@mail.com"
    say text.find_all(r"\d+")
    say text.replace_all(r"\w+@[\w.]+", "(hidden)")
    say "00-950".fits(r"\d\d-\d{3}")
```
Write patterns as `r"..."`. All signs: `kin learn pattern`.
