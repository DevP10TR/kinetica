# Functions of Windows and other libraries
A function from a `.dll` is written like your own, with `from` in the place of the body:
```kin
to GetTickCount64() -> uint from "kernel32.dll"
to longer(s: text) -> int from "kernel32.dll lstrlenW"

start
    say GetTickCount64() > 0, longer("hello")
```
```out
true 5
```
After the name of the file stands the name of the function; without it both are the same.

## Types
| In C | In Kinetica |
|---|---|
| `int`, `DWORD`, `LONG`: 32 bits | `int` |
| handles, pointers, `size_t`, 64 bits | `uint` |
| `double` | `num` |
| `BOOL`, `bool` | `flag` |
| `wchar_t*`, when the name in the file ends with W | `text` |
| `char*` in UTF-8 | `text` |

`float` and structs that are passed by value are not possible. A text is only lent for the call.

## Memory and structs
A struct is memory in which every number has its place:
```kin
to GetLocalTime(into: uint) from "kernel32.dll"

start
    time_ = dll.memory(16)
    GetLocalTime(time_)
    year = dll.read(time_, 2)
    month = dll.read(time_ + 2, 2)
    dll.free(time_)
    say year > 2000, month >= 1 and month <= 12
```
```out
true true
```
`dll.memory(n)` gives n bytes of zeros. `dll.read(at, 1|2|4|8)` and `dll.write(at, 1|2|4|8, value)` read and write whole numbers, `dll.read_text(at, wide)` a text. `dll.error()` is `GetLastError` of the last call. `dll.entry(f)` gives a place at which a library can call your function `f`.

## This part is not safe
Here the rules of Kinetica end. Nobody compares your types with those of the library. A wrong size, or memory that is used after `dll.free`, can damage the program without an error. Keep these calls in one small file, and free what you took.
