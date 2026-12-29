# process: run other programs, wait for them or talk to them
keys: process processes program programs command shell run execute powershell cmd git terminal uruchom uruchamianie polecenie proces programy output
```kin
start
 text=process.run("git --version") # waits; everything it wrote, errors too
 if process.code()==0 # result of the last `run`
  say text.trim
 id=process.start("cmd /c echo hello",80,25)??-1 # none if it cannot start
 out=""
 while process.running(id)
  out+=process.read(id) # new text or ""; never waits
  sleep(10)
 sleep(50)
 out+=process.read(id) # the last part
 say out.contains("hello")
 process.stop(id)
```
`run` uses the system shell, so `|`, `>` and `&&` work. It gives no input to the program.
`start(command, columns, rows)` gives the program a terminal of its own, so also full-screen programs work. Its text contains terminal codes such as `\e[31m`.
process.write(id, text)   types into the program: "\r" is enter, "\u{3}" is ctrl+c
process.resize(id, columns, rows)
env(name) -> text?   set_env(name, value)   environment variables; programs that start later get them
`stop` also closes a program that still runs. An unknown id does nothing.
