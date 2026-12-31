# files: files, directories, arguments
keys: file files saved directory directories folder path read write save load args cli tool plik pliki katalog folder zapisz odczyt manager menedżer binary struct layout bytes wav header binarny
```kin
start
 path=join_path(current_dir(),"notes.txt")
 if not write_file(path,"one\ntwo\n")
  say "cannot write"
  exit(1)
 append_file(path,"three\n")
 if let text=read_file(path):say text.lines.len
 if let entries=list_dir(current_dir())
  each e in entries # directories first
   if not e.is_dir:say "{e.name} {e.size}"
 delete_file(path)
 say args(),file_exists(path),parent_dir(path)
```
`DirEntry` has `name: text`, `is_dir: flag`, `size: int`. Also `make_dir(p)`, `rename_file(from, to)`, `copy_file(from, to)` (never overwrite); all give `flag`. `file_size(p)`, `file_time(p) -> int?`. Any file as bytes 0..255: `read_bytes(p) -> [int]?`, `write_bytes(p, bytes) -> flag`; large ones as `data:[byte]=read_bytes(p)?`, eight times smaller. `error()` tells why something failed. `delete_file` also removes an empty directory.
program_path() -> text   the file of this program   delete_folder(path) -> flag   with all in it, into the recycle bin   diff(old, new) -> [text]   lines of two texts with `  `, `- ` or `+ ` in front
Files of numbers: a thing with only numbers and flags lies in memory as a struct in C does, and `[i16]`, `[f32]` as an array. Types: `byte i16 u16 i32 u32 f32`, int and num have 8 bytes.
```kin
thing Header(id:u32,width:u16,height:u16,scale:f32)

start
 data=bytes.of(Header(id:7,width:640,height:480,scale:1.5))+bytes.of([i16(-1),5])
 h:Header=bytes.read(data)??error("too short")
 rest:[i16]=bytes.read(data,12)??[]
 say h,rest,data.len
```
bytes.of(thing or list) -> [byte]   bytes.read([byte], at=0) -> T?: `none` when there are too few bytes; a list takes all that is left
