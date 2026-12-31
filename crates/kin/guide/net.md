# net: online games, chats, own servers: TCP connections between programs
keys: net network online multiplayer internet tcp socket sockets lan server client host connect connection port players rooms chat remote sync gra sieciowa online wieloosobowa gracze serwer sieć połączenie czat
One program is the host, the others connect. A message is one line. `main.kin host` here, `main.kin 192.168.1.5` for each player:
```kin
const PORT=7777

# One task for every player: keeps where this one is, answers with where all are.
to talk(id:int,n:int)
 while let line=net.line(id)
  shared.set("p{n}",line)
  net.send(id,[0,1,2,3].map(shared.get("p{it}")).join("|")+"\n")
 shared.set("p{n}","") # this one has left
 net.close(id)

to host()
 n=0
 if let door=net.listen_all(PORT):while let id=net.accept(door)
  bg talk(id,n%4)
  n+=1
 else:say error()

to play(address:text)->flag
 id=net.open(address,PORT)?
 x=5
 repeat 3 # in a game: once in every frame of `while draw.show()`
  x+=1
  net.send(id,"{x},7\n")
  each p in (net.line(id)??"").split("|"):if p!="":say p
 net.close(id)
 give true

start
 a=args()
 if a.first=="host":host()
 else if not play(a.first??"127.0.0.1"):say error()
```
net.open(host, port) -> int?   net.listen(port) -> int? only this computer can connect   net.listen_all(port) -> int? others too
net.accept(id) -> int? waits for the next one   net.send(id, text) -> flag; end a message with `\n`   net.line(id) -> text? waits for a line; `none` when the other side is gone   net.close(id)
- Send whole values: `json.write(state)+"\n"`, and `json.read(line)` there. The host decides what is true; never believe a player.
- Waiting in a game: `t=bg net.line(id)`, then `t.done` in every frame.
- Over the internet the router of the host has to pass the port on. Nothing is encrypted.
- Not there yet: UDP, WebSocket. Websites: `kin learn web`; APIs: `kin learn web.server`.
