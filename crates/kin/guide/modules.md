# modules: a program in several files
keys: module modules import imports file package project split moduł moduły importuj
`use shapes` at the top of a file reads `shapes.kin` from the same directory. Its functions, things and constants can then be used as `area(s)` or `shapes.area(s)`, `shapes.Shape`.
`use lib/shapes` reads it from a folder, `use ../shapes` from the one above; the name is `shapes` in both.
Names must be unique in the whole program. `main` of an imported file is ignored, so a module can have one for trying it out. Files may import each other.
Ready modules and packages: `kin learn library`.
`kin check main.kin` checks every imported file too.
