# modules: a program in several files
keys: module modules import imports file package project split moduł moduły importuj
`use shapes` at the top of a file reads `shapes.kin` from the same directory. Its functions, things and constants can then be used as `area(s)` or `shapes.area(s)`, `shapes.Shape`.
`use lib/shapes` reads it from a folder, `use ../shapes` from the one above; the name is `shapes` in both.
Two files may have the same names. In its own file a name means that file's own; elsewhere say which one: `shapes.area(s)`, `rooms.area(r)`. `x.area()` finds the right one by the type of x.
A name that begins with `_` is private to its file: `to _step(n:int)->int`, `const _MAX=9`.
`start` of an imported file is ignored, so a module can have one for trying it out. Files may import each other.
Ready modules and packages: `kin learn library`.
`kin check main.kin` checks every imported file too.
