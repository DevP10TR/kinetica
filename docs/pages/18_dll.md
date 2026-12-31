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
| `float` | `f32` |
| `short`, `WORD`, `unsigned int`, `char` | `i16`, `u16`, `u32`, `byte` |
| `BOOL`, `bool` | `flag` |
| `int*`, `DWORD*` that the function writes to | `mut n: int` |
| a pointer to a struct | a thing with only numbers and flags |
| a pointer to an array | a list of numbers or of such things: `[f32]` |
| `wchar_t*`, when the name in the file ends with W | `text` |
| `char*` in UTF-8 | `text` |

Structs that are passed by value are not possible. A text, a thing and a list are only lent for the call.

## Structs and arrays
A thing that has only numbers and flags lies in memory as in C. With `mut` the function may write into it:
```kin
thing Rect(left: i32, top: i32, right: i32, bottom: i32)

to SetRect(mut r: Rect, left: int, top: int, right: int, bottom: int) -> flag from "user32.dll"
to UnionRect(mut all: Rect, a: Rect, b: Rect) -> flag from "user32.dll"

start
    a = Rect(left: 0, top: 0, right: 0, bottom: 0)
    SetRect(mut a, 1, 2, 30, 40)
    all = a
    UnionRect(mut all, a, Rect(left: -5, top: 0, right: 10, bottom: 10))
    say all
```
```out
Rect(left: -5, top: 0, right: 30, bottom: 40)
```
In a field a pointer is a `uint`, `BOOL` is an `i32` and `bool` is a `flag`. A struct inside of a struct is written out, field by field. The function must not write more elements than the list has.

## Memory
What the library keeps after the call, or gives you as an address, is memory of its own:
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
