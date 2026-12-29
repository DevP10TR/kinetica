# dll: functions from .dll files, of Windows or written in C, C++, Rust...
keys: dll c library ffi native winapi windows api function call user32 kernel32 handle pointer biblioteka funkcja windows wywołanie
`from "FILE FUNCTION"` stands in the place of a body; without FUNCTION it has the same name:
```kin
to message(window:uint,words:text,title:text,kind_:int)->int from "user32.dll MessageBoxW"
to GetTickCount64()->uint from "kernel32.dll"
to GetComputerNameW(into:uint,size:uint)->flag from "kernel32.dll"

start
 say GetTickCount64()
 name=dll.memory(64)
 size=dll.memory(4)
 dll.write(size,4,32)
 if GetComputerNameW(name,size):say dll.read_text(name,true)
 else:say "error {dll.error()}"
 dll.free(name)
 dll.free(size)
```
Types: int = int, DWORD, LONG (32 bits)   uint = handles, pointers, size_t, 64 bits   num = double   flag = BOOL, bool   text = `wchar_t*` when the function in the file ends with W, else `char*` in UTF-8; it is only lent for the call   no result: nothing after `)`.
Not possible: float, structs by value. A struct or an array is memory: write its numbers at the right places.
dll.entry(f) -> uint: a place where the library can call your function f, which has only int, uint and num; a C int needs `n&0xffffffff`
dll.memory(bytes) -> uint, full of zeros   dll.free(at)   dll.read(at, 1|2|4|8) -> int   dll.write(at, 1|2|4|8, value)   dll.read_text(at, wide) -> text   dll.error() -> int, GetLastError of the last call. The next field: `at + 8`.
Files are looked for in Windows, then next to the program; also `"lib/x.dll f"`. Only 64-bit ones. Types are not checked against the library: a wrong one gives R14 or damages memory.
