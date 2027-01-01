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

## Your own .dll
Other languages can call functions that you wrote. Take a file with functions:
```kin
# shapes.kin
thing Point(x: num, y: num)

to area(w: num, h: num) -> num: give w * h

to hello(name: text) -> text: give "Hello {name}"

to middle(points: [Point]) -> Point
    give Point(x: points.map(it.x).sum / num(points.len), y: points.map(it.y).sum / num(points.len))
```
`kin build shapes.kin --dll` makes `shapes.dll` and `shapes.h`, which says how C sees them:
```text
double area(double w, double h);
const char* hello(const char* name);
void middle(const Point* points, int64_t points_len, Point* result);
```
In Python the first two are called like this:
```text
import ctypes
d = ctypes.CDLL("./shapes.dll")
d.area.argtypes = [ctypes.c_double, ctypes.c_double]
d.area.restype = ctypes.c_double
d.hello.restype = ctypes.c_char_p
print(d.area(2, 3), d.hello("Anna".encode()).decode())
```
| In Kinetica | In C |
|---|---|
| `int`, `uint`, `num`, `flag` | `int64_t`, `uint64_t`, `double`, `bool` |
| `i16`, `u32`, `byte`, `f32` and so on | `int16_t`, `uint32_t`, `uint8_t`, `float` |
| `text` | `const char*` in UTF-8 |
| a thing with only numbers and flags | the address of a struct |
| a list of numbers or of such things | its address and its length |
| `mut` | the function writes into the memory of the caller |
| a thing as the result | the address `result`, where it is written |
| a list as the result | `result` and `result_most`, the room there; the real length comes back |
| `T?` as the result | `bool`, and the value at `result`; for `text?` an address or `NULL` |

- All functions of this file go in, except those whose name begins with `_`. What C cannot have, such as a map, is left out, and the command says so. `start` is left out too.
- A text that a function gives lives until the same thread calls the next function that gives a text. Copy it if you need it longer.
- Every thread may call, also several at once.
- An error such as `R03` is written to the errors of the program and ends it, as in an ordinary program. Give `T?` where something can go wrong.

## This part is not safe
Here the rules of Kinetica end. Nobody compares your types with those of the library. A wrong size, or memory that is used after `dll.free`, can damage the program without an error. Keep these calls in one small file, and free what you took.
