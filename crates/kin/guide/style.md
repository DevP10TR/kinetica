# style: colors, round corners, borders and sizes of the parts of kui
keys: style styles look theme design color colour colors gradient round rounded corner corners border padding shadow css textual pretty wygląd styl kolor zaokrąglenie ramka ładny
The parts look good without any style. The same words work in the terminal and in a window.
```kin
start
 kui.style("page","#e6edf3 on #0d1117 accent #58a6ff") # letters on background
 kui.style("button","bold white on #21262d round 20") # all buttons
 kui.style("button Send","white on #1f6feb to #8957e5") # only this one: a color that changes
 kui.style("button over","on #30363d") # under the mouse
 kui.style("bubble You","on #1f3a5f wide 400 right")
 kui.terminal("Styles")
 while kui.show()
  kui.box("on #161b22 border #30363d round 20 pad 20") # a box with its own style
  kui.title("Hello")
  kui.end()
  if kui.button("Send"):kui.message("Sent")
```
Words: COLOR   on COLOR   to COLOR   border COLOR   flat (no border)   hidden   shown   floating   accent COLOR   bold   plain   left   center   right   round N   pad N   gap N (empty around a box)   wide N   high N
A terminal app has no line at the top; `kui.style("bar", "shown")` adds one with the title. ctrl+q closes.
A color can be two, for the light and the dark theme: `"#1c1d22|#e6edf3 on #ffffff|#0d1117"`; call `kui.theme` before.
For apps with panels: `kui.style("split", "hidden")` leaves an empty gap in place of the line, `pane "on #131822 round 14 pad 10"` round panels with room inside, `tab "round 12"` round file tabs, `page "pad 10"` room around all panels. Flat ones: `split "#2b2b2b on #181818"` a fine line, `tab "high 40"`, `button X "left border blue"` a line on the left.
Sizes are points: in a terminal a letter is 10 wide and 20 high.
`kui.box("floating wide 400 on #222222 round 20 pad 20")` lies in the middle above everything; only its round shape covers. Draw it last, while it is open.
Parts: page bar title text weak link button input list head (of a table) card tabs check slider progress chart scroll line bubble name steps prompt status code plus minus menu message
In check, slider and progress the color is the part that is on, `on COLOR` the rest: `kui.style("slider", "orange on #333333")`.
States after the name: over (mouse), focus (keys), chosen: `button over`, `input focus`, `list chosen`, `tabs over`, `menu chosen`, `link over`, `check over`, `steps over`.
