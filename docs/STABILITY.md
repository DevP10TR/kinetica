# What stays the same
A program that one version of Kinetica takes must work the same in the next one. This is checked: the tests of every version try all programs and examples of every release since 0.9 (`tests/old.kin`), and what those printed must still be printed.

From 1.0 on this is a promise for all 1.x versions:

- A program that the checker takes without an error keeps working, and prints the same.
- New words never break a program: a function or variable of your own goes before a word of the language with the same name.
- The codes of errors (`E204`) keep their meaning. Their words may become better.
- `packages.txt`, and the command lines in `kin help`, stay readable for newer versions.

Not promised: the text of hints, the exact dots of pictures and the 3D view, how fast something is, and everything in `mem.`, `kin.` and `os.`, which belongs to the inside of the language. An error of the language that a program relied on may be repaired; the notes of the release then say so.

If a rule ever has to change, `kin convert` rewrites old programs, as it did before 0.9.

## Before 1.0
- a review of the security of `web`, `net`, `db` and the packages by somebody from outside. It has **not** happened yet.
- programs that run for weeks under load
- PostgreSQL against servers of many versions; so far it was tried against a real 18.7 on the same computer, and not against one on another computer
