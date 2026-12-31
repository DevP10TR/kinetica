# Values and text
A value has a type. You rarely write types, because Kinetica sees them, but it helps to know them.

| Type | What it is | Example |
|---|---|---|
| `int` | a whole number | `42`, `-7` |
| `uint` | a whole number that is never below zero | `count: uint = 0` |
| `byte` | a whole number from 0 to 255, for long lists | `data: [byte] = []` |
| `i16`, `u16`, `i32`, `u32`, `f32` | numbers that take 2 or 4 bytes, for long lists, files and other languages | `samples: [i16] = []` |
| `num` | a number with a fraction | `3.14` |
| `flag` | yes or no | `true`, `false` |
| `text` | text | `"tea"` |

## Variables
```kin
start
    price = 2.5
    pieces = 4
    total = price * num(pieces)
    say "total: {total:.2}"
    pieces += 1
    say pieces
```
- A new name creates a variable, the same name later changes it.
- A variable keeps its type. `pieces` stays a whole number.
- Whole numbers and fractions do not mix by themselves: `num(pieces)` turns 4 into 4.0.
- `{total:.2}` shows two places after the point.

## Calculating
`+ - * /` work as you expect, `%` is what is left after dividing. Dividing whole numbers drops the fraction: `7 / 2` is 3, `7.0 / 2.0` is 3.5.

A number that gets too large, or a division by zero, stops the program and names the line. It never gives a wrong result in silence.

## Text
```kin
start
    text = "  Good morning, Anna  "
    clean = text.trim()
    say clean.upper(), clean.len()
    say clean.contains("Anna"), clean.replace("Anna", "Tom")
    each word in clean.split(" ")
        say word
    letters = clean.chars()
    say letters[0], clean.slice(0, 4)
```
Text cannot be opened with `text[0]`. A part is `text[0..4]`; for single letters make a list first with `chars()`.

## Long texts

A text on many lines stands between `"""`. The indentation of the closing quotes is taken away, and `{x}` works as usual.

```kin
start
    name = "Ann"
    say """
        Dear {name},
            thank you.
        """
```

`r"""` keeps every letter as it is.

## Bits

`0xff` is a hexadecimal number, `0b1010` a binary one. `&` keeps the bits that both numbers have, `|` the bits of either, `^` those that differ, `~` turns all of them, `<<` and `>>` move them.

```kin
start
    color = 0xff8800
    say color >> 16, (color >> 8) & 0xff, color & 0xff
```
