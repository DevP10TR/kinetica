# net: online games, chats, own servers: rooms, TCP, UDP, WebSocket
keys: net network online multiplayer internet tcp udp websocket socket sockets ws wss lan server client host connect connection port players rooms lobby chat remote sync realtime gra sieciowa online wieloosobowa gracze serwer sieć połączenie czat
A game for several players: everybody tells their own state and has those of the others. `main.kin` hosts, `main.kin 192.168.1.5` joins:
```kin
use rooms

thing Me(x:num,y:num)

start
 r=(args().empty?host(7777):join(args()[0],7777))? # host(port, 4): at most 4 players
 me=Me(x:num(50+r.me*60),y:200)
 draw.open("Player {r.me}",640,400)
 while draw.show() and r.is_open
  if draw.held("right"):me.x+=4
  if draw.held("left"):me.x-=4
  r.tell(json.write(me)) # never waits; only changes travel
  draw.clear("black")
  draw.circle(me.x,me.y,15,"yellow")
  each n,t in r.others # {int: text}, who left is not in it
   p:Me=json.read(t)??Me(x:0,y:0)
   draw.circle(p.x,p.y,15,"orange")
 r.leave
```
r.me: 0 is the host. The host decides what is true: put the ball and the points into its state; never believe a player.

Connections of your own, a message is one line:
net.open(host, port) -> int?   net.listen(port) -> int? only this computer can connect   net.listen_all(port) -> int? others too
net.accept(id) -> int? waits for the next one   net.send(id, text) -> flag; end a line with `\n`   net.line(id) -> text? waits for a line; `none` when the other side is gone   net.close(id)
One task for everyone: `while let id=net.accept(door):bg talk(id)`. In a game: `t=bg net.line(id)`, then `t.done` in every frame.

WebSocket: also net.send, net.line, net.close, but a message is the whole text, without `\n`:
net.web("wss://a.com/live") -> int?   connects; `ws://` is not encrypted   web.socket() -> int?   for the request of `web.next`: `if web.path()=="/live":if let id=web.socket():bg talk(id)`

UDP, fast, but messages may get lost or overtake others; up to about 1200 bytes:
net.udp(port) -> int?   0: any port   net.to(id, "192.168.1.5:7777", text) -> flag   "255.255.255.255:7777": all in this network
net.packet(id, ms) -> text?   waits at most so long; 0 in a game   net.sender(id) -> text   who sent the last one
Over the internet the router of the host has to pass the port on. Only `wss` is encrypted.
