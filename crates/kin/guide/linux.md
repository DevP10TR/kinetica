# linux: programs for Linux, built on Windows: `kin build --linux`
keys: linux ubuntu debian server vps docker raspberry cloud deploy hosting elf port cross compile serwer wdrożenie chmura
`kin build main.kin --linux` makes `main`, one file for every Linux on x86-64 that needs nothing else, not even libc. Copy it there, `chmod +x main`, `./main`.
```kin
to visit()
 while web.show()
  web.title("Hello from Linux")

start
 port=parse_int(env("PORT")??"")??8080
 if not web.run(port,visit):say error()
```
The same program works on both: text, lists, `json`, files and folders, `bg`, `parallel`, `sleep`, time, `hash`, `net`, `web.run` and `web.next`, `env`, `process.run`, `$`, which use `/bin/sh` there.
Apps with `kui` and `shell.grid` work in the terminal; `kui.open` and `kui.window` open there too. `delete_folder` puts into the bin of the desktop, `~/.local/share/Trash`.
`db` works too: the file then has SQLite in it, 1.5 MB more.
Write paths with `/` or `join_path`; big and small letters differ in names of files. `zip_folder` needs the programs `zip` and `unzip`.
Not there yet, and the program says so when it comes to it: windows and drawing (`draw.window`), pictures, sound, `web.get` and https, functions from `.dll`.
For https put a server like caddy or nginx in front of `web.run`.
