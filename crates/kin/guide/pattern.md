# pattern: find and replace with regular expressions
keys: pattern regex regexp match find replace extract validate email phone wildcard log grep wzorzec wyrażenia regularne szukaj zamień sprawdź
```kin
start
 s="Ann <ann@mail.com>, Bo <bo@x.org>"
 say s.find_all(r"\w+@[\w.]+") # ["ann@mail.com", "bo@x.org"]
 if let g=s.groups(r"(\w+)@(\w+)\.com") # the first match
  say g[0],g[1],g[2] # ann@mail.com ann mail
 say s.replace_all(r"<(\w+)@.*?>","[$1]") # Ann [ann], Bo [bo]
 say "2026-05-01".fits(r"\d{4}-\d\d-\d\d") # the whole text: true
```
`r"..."` is text without escapes and without `{x}`; only `\"` is a quote in it. Always write patterns this way.
`.` any letter   `\d` digit   `\w` letter, digit, _   `\s` space   `\D \W \S` the opposite   `[a-z_]` `[^,]` one of, none of
`* + ? {2} {1,3}` repeat, `*?` as few as possible   `a|b` or   `( )` group   `(?: )` without a group   `^ $` start and end of the text   `\b` edge of a word   `(?i)` at the start: ignore case
No pattern is slow, however odd the text. A wrong pattern is error E232, with the place.
For plain text use `contains`, `find`, `replace`, `split`.
