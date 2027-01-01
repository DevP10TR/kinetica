# dll: functions from .dll files, of Windows or written in C, C++, Rust...
keys: dll c library ffi native winapi windows api function call user32 kernel32 handle pointer biblioteka funkcja windows wywołanie export header python ctypes
`from "FILE FUNCTION"` stands in the place of a body; without FUNCTION it has the same name:
```kin
to message(window:uint,words:text,title:text,kind_:int)->int from "user32.dll MessageBoxW"
to GetTickCount64()->uint from "kernel32.dll"
to GetComputerNameW(into:uint,mut size:int)->flag from "kernel32.dll"
thing Point(x:i32,y:i32)
to GetCursorPos(mut p:Point)->flag from "user32.dll"

start
 say GetTickCount64()
 p=Point(x:0,y:0)
 GetCursorPos(mut p)
 name=dll.memory(64)
 size=32
 if GetComputerNameW(name,mut size):say dll.read_text(name,true),size,p.x>=0
 else:say "error {dll.error()}"
 dll.free(name)
```
Types: int = int, DWORD, LONG (32 bits)   uint = handles, pointers, size_t, 64 bits   num = double   f32 = float   byte i16 u16 i32 u32   flag = BOOL, bool   text = `wchar_t*` when the function in the file ends with W, else `char*` in UTF-8; it is only lent for the call   no result: nothing after `)`.
Pointer to a struct = a thing with only numbers and flags, which has the layout of C; an array = a list of those or of numbers (`[f32]`); `mut` when the function writes into it, also `mut n:int` for `int*`. Fields: pointer = uint, BOOL = i32, bool = flag. No structs by value, no text or struct inside one: write its fields out.
dll.entry(f) -> uint: a place where the library can call your function f, which has only int, uint and num; a C int needs `n&0xffffffff`
dll.memory(bytes) -> uint, full of zeros   dll.free(at)   dll.read(at, 1|2|4|8) -> int   dll.write(at, 1|2|4|8, value)   dll.read_text(at, wide) -> text   dll.error() -> int, GetLastError of the last call. The next field: `at + 8`.
Files are looked for in Windows, then next to the program; also `"lib/x.dll f"`. Only 64-bit ones. Types are not checked against the library: a wrong one gives R14 or damages memory.
Your own .dll for C, C++, C#, Python...: `kin build shapes.kin --dll` makes `shapes.dll` and `shapes.h`. All functions of this file go in, but not those with `_` in front; `start` stays out. int = int64_t   uint = uint64_t   others as above   text = `const char*` in UTF-8, a given one lives until the next call in this thread   list = address and length   thing = address   `mut` = the caller's memory changes. A list or thing as result goes to `result`; of a list the length comes back, also when only `result_most` fit. `T?` gives bool, `text?` NULL. Any thread may call. An error (R03...) ends the whole program.
