# text: working with text
keys: text string strings str format parse split words tekst napis słowa formatowanie calculator kalkulator parser tokenizer lexer json evaluator expression
```kin
start
 s="Ala ma kota"
 say "{s} has {s.len()} letters, pi is {3.14159:.2}, {{braces}}"
 each word in s.split(" "):say word.upper.pad_right(8)+"|"
 say s[..3],s.find("ma")??-1,s.replace("kota","psa")
 if s.contains("ma") and s.starts_with("Ala"):say ["a","b"].join(", ")
 out=""
 each c in s.chars # each c is a text
  out=c+out
 say out
```
Also: `count(part) find_last(part) is_digits() is_letters() trim_start() trim_end()`, `lower trim lines ends_with repeat(n) pad_left(n) columns()` (width in a terminal). Escapes: `\n \t \" \\ \{ \u{1f600}`. `ord("a")` is 97, `chr(97)` is "a". `s.bytes()` is [int], `bytes_text(v)` is text?. A `"{"` alone is a plain brace.
Text has no `s[i]`. A parser or scanner makes a list once, `cs = s.chars()`, and then uses `cs[i]` and `cs.len()`. Compare characters as text: `c >= "0" and c <= "9"`.
Many lines, without the indentation of the closing quotes; `r"""` takes them as they are, without `{x}`:
```kin
start
 name="Ann"
 say """
        Dear {name},
            "quotes" are fine here.
        """
```
A part is `s[2..5]`, `s[2..]` or `s[..5]`, the same as `s.slice(2, 5)`; ends that are too far are cut to the text.
