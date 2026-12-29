# shell.grid.more: progress, text input, colors, animation details, testing
keys: grid progress spinner input form edit test testing
shell.fill(x, y, w, h, style)          a colored area
shell.bar(x, y, w, part)          part is 0.0 to 1.0
shell.spinner() -> text                 a turning symbol, while something loads
text = shell.edit(text, key)           applies a key press to typed text
animate x to target over ms             x is an num variable, field or element; write it inside the frame loop
shell.ease(name, target, ms) -> num    glides to target; starts at 0; a new target starts a new move
shell.cells(name, x, y, w, h, headers, rows, selected)   scrolls by itself; rows is [[text]]; -1 selects nothing
shell.paint(x, y, w, h)              shows what you drew with `draw` (`kin learn draw`), also a file with `draw.picture`; in full quality while it does not move. Not for icons: `shell.icon`
Test without a terminal: set KIN_SCREEN to a size and keys, one per frame:
KIN_SCREEN="80x24 down down wait20 print q" kin run main.kin
`save:a.png` makes a picture of the screen, `print` writes the frame as text, `colors` also shows colored empty cells as letters, `waitN` lets N frames pass, `space` is the space key, `@10,5` clicks.
