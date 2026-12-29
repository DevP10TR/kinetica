# data: JSON, dates and time
keys: json parse serialize api data date dates time day month year calendar timestamp weekday deadline now today error reason dane data daty czas kalendarz dzień miesiąc rok termin zegar godzina
```kin
thing User(name:text,age:int,tags:[text])

start
 text=json.write([User(name:"Ann",age:30,tags:[])])
 users:[User]?=json.read(text) # the type says what to read
 if let us=users:say us[0].name
 else:say error() # JSON [0].age: expected a whole number, got "x"
 reply="\{\"user\": \{\"names\": [\"Ann\", \"Bo\"]\}\}"
 say json.get(reply,"user.names.1")??"-",json.items(reply,"user.names")
 now=time.now()
 say time.text(now,"Day, DD Month YYYY hh:mm:ss")
 due=time.add(now,2,"weeks")
 if let day=time.read("24.12.2026","DD.MM.YYYY")
  say (day-now)/86400,"days",due>day,time.part(day,"weekday")
```
json.write(any value) -> text   json.read(text) -> T?: a missing field is 0, "", false or [], a wrong type gives `none`; unknown fields are ignored
json.get(text, path) -> text? one value without a thing, "" is the whole   json.items(text, path) -> [text] each item of a list, as JSON; a text without quotes
A file that cannot be read may still be repaired: `rename_file(path, path + ".bad")` before you save over it.
A time is an `int`: seconds since 1970. Everything is shown and read in the time zone of the computer.
time.now()   time.text(t, format) -> text   time.read(text, format) -> int?   format: YYYY MM DD hh mm ss Month Day
time.add(t, n, unit) -> int: seconds minutes hours days weeks months years; n may be negative
time.part(t, what) -> int: year month day hour minute second weekday (Monday is 1) yearday
error() -> text: why the last built-in function gave `none` or false (files, web, json, time).
