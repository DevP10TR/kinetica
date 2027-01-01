# The library, written in Kinetica

What a program needs while it runs, from its start to its end.

| File | What is in it |
|---|---|
| `kinds.kin`, `objects.kin` | what is known about types while a program runs; memory, counting, copies, equality |
| `rows.kin`, `sorting.kin`, `maps.kin` | lists, their order, maps |
| `texts.kin`, `digits.kin` | texts; fractions as text and back, exactly |
| `output.kin` | saying and reading, errors, the end, time, chance |
| `crew.kin` | `parallel`, `bg`, constants, ctrl+c |
| `outside.kin`, `watch.kin`, `times.kin` | functions of `.dll` files; `kin debug`; `kin time` |
| `areas.kin` | filling shapes and lines with smooth edges |
| `sound.kin`, `pads.kin` | sound: files, recipes, mixing; game pads |
| `start.kin` | the start and the end of programs, functions of Windows, threads, what `kin.exe` asks the code generators for |
| `ground.kin` | what takes the place of Windows in programs of `kin build --os`, and `os.` |
| `linux.kin`, `keys.kin`, `runs.kin`, `plugs.kin`, `zones.kin`, `sums.kin` | what takes the place of Windows in programs of `kin build --linux`: memory, files, threads; keys and the mouse; other programs; the network; time zones; checksums |
| `base.kin` | memory, texts from bytes, locks, why something did not work |
| `unicode.kin`, `letters.kin` | letters of all languages: big and small, widths |
| `more.kin` | base64, checksums, more for texts |
| `pattern.kin` | patterns |
| `json.kin` | JSON |
| `dates.kin` | dates and time zones |
| `files.kin` | files, folders, paths, differences |
| `db.kin` | databases, with the SQLite of Windows; on Linux with the one in `sqlite/`, which `bases.kin` begins |
| `net.kin`, `http.kin` | connections and requests |
| `process.kin`, `bg.kin` | other programs, and work next to the program |
| `cli.kin` | options of a program |
| `web.kin`, `boxes.kin` | a server for HTTP, and letters between threads |
| `page.kin`, `browser.kin`, `common.kin` | websites from ready parts, what a browser gets, what visitors share |
| `look.kin`, `motion.kin` | words for looks and movement, and their CSS |
| `console.kin`, `icons.kin`, `grid.kin` | the terminal: keys, pictures and icons, cells and frames |
| `lines.kin` | colors, tables and questions of `shell` |
| `screens.kin`, `panels.kin` | `kui` made of cells: its parts, then panels, menus, code and terminals |
| `code.kin`, `colors.kin`, `marks.kin`, `vt.kin` | the text in a field for code, colors of languages, texts with marks, the page of a terminal |
| `canvas.kin`, `paths.kin`, `fonts.kin`, `pictures.kin` | drawing with smooth edges: shapes, letters, images, saving as PNG and SVG |
| `windows.kin` | windows, keys, mouse, the clipboard |
| `desk.kin` | the parts of `kui` in a window of its own |
| `space.kin`, `sight.kin`, `shades.kin`, `solids.kin` | the 3D world: bodies and meshes, what of them can be seen, light and shadows, things that move and hit each other |
| `card.kin` | the 3D world on the graphics card, with Direct3D 11; `KIN_CARD=off` leaves it to the processor |
| `skins.kin` | pictures on the bodies of the 3D world: which one, and the place of every corner in it |
| `helpers.kin` | threads that wait to share a piece of work |
| `tables.kin`, `work.kin` | what the parts of the terminal share: numbered things and threads |

`kin parts library library/all.kin library/kin.library` compiles it once, for old and new processors. The file is a part of `kin.exe` and of every program that `kin build` makes. A function `rt_NAME` is what compiled programs call `NAME`. Small ones are also in `kin.library.hot`, as code before LLVM: `kin build` puts them right into the program.

The library works with addresses, through `mem.`. Nothing there is checked, and whole numbers go around at their ends instead of stopping the program: a wrong address breaks the program without a message. That is why only the library uses it.

After a change:

```
kin parts library library/all.kin library/kin.library
kin parts texts compiler/kin.texts
cargo build --release
kin test library/tests.kin
```
