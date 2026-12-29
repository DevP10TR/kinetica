# chat: a talk with an AI model in kui: messages, steps, a prompt, status
keys: chat talk conversation message messages bubble ai assistant agent model prompt markdown status steps claude code editor cli tui czat rozmowa wiadomości
```kin
start
 talk=["Hello! Ask **anything**."]
 typed=""
 kui.terminal("Chat")
 while kui.show()
  each i in 0..talk.len:kui.bubble(["Kinetica","You"][i%2],talk[i])
  kui.steps("edit","Changed main.kin +2 -1",["- old","+ new"],false)
  typed=kui.prompt("Ask anything",typed) # always at the bottom, grows with its text
  kui.status("**model** one","ctrl+q close")
  if kui.sent() # enter; shift+enter is a new line
   talk.push(typed)
   talk.push("You wrote `{typed}`")
   typed=""
```
kui.bubble(who, text)   kui.markdown(text): both know **bold**, `code`, # titles, - lists, 1. lists, ``` blocks and ```diff
kui.steps(name, title, lines, running) -> flag: one line that opens with a click; true when open
kui.prompt(hint, text) -> text   kui.sent() -> flag   kui.status(left, right)   kui.picture(file, wide) -> flag: 0 is its own width
Longer than the screen it stays at the end; the wheel goes up. Let the model write while it draws: `kin learn bg`. Looks: `kin learn style`.
