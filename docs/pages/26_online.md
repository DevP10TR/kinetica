# Online games and live connections

## A game for several players
`use rooms` lets players see each other. One program hosts the game, the others join it.
```kin
use rooms

thing Me(x:num,y:num)

start
 r=(args().empty?host(7777):join(args()[0],7777))?
 me=Me(x:num(50+r.me*60),y:200)
 draw.open("Player {r.me}",640,400)
 while draw.show() and r.is_open
  if draw.held("right"):me.x+=4
  if draw.held("left"):me.x-=4
  r.tell(json.write(me))
  draw.clear("black")
  draw.circle(me.x,me.y,15,"yellow")
  each n,t in r.others
   p:Me=json.read(t)??Me(x:0,y:0)
   draw.circle(p.x,p.y,15,"orange")
 r.leave
```
Start it with `kin run game.kin`. For the second player write the address of the first one: `kin run game.kin 192.168.1.5`. To try it alone, use `127.0.0.1` in a second window.

| Write | It does |
|---|---|
| `host(7777)` | opens the game for up to 8 players; `host(7777,4)` for up to 4 |
| `join(address,7777)` | joins; `none` when nobody hosts there or the game is full |
| `r.me` | the number of this player; the host is 0 |
| `r.tell(text)` | tells the others about this player; it never waits |
| `r.others` | what the others told, by their number |
| `r.is_open` | false when the host has left |
| `r.leave` | leaves the game |

- Everything that belongs to nobody, such as the ball or the points, goes into what the host tells.
- Over the internet the router of the host has to let the port through.
- Do not trust what a player tells: the host should check it.

## WebSocket: a line that stays open
A website answers once. A WebSocket stays open, so both sides can speak at any time. Chats and live numbers use it.
```kin
to talk(id:int)
 while let text=net.line(id):net.send(id,"you said {text}")
 net.close(id)

start
 if not web.open(8080):give
 while web.next()
  if web.path()=="/live"
   if let id=web.socket():bg talk(id)
   else:web.send_text(error())
  else:web.send("<script>let s=new WebSocket('ws://'+location.host+'/live');s.onopen=()=>s.send('hi');s.onmessage=e=>document.body.append(e.data)</script>")
```
A program can also be the one who asks: `net.web("wss://example.com/live")` gives a number for `net.send`, `net.line` and `net.close`. A page of another website cannot use your WebSocket; `web.socket()` refuses it.

## UDP: fast and without promises
Messages by UDP are fast, but some get lost. That is fine for a position that changes all the time.
```kin
start
 id=net.udp(7777)?
 net.to(id,"127.0.0.1:7777","hello")
 if let text=net.packet(id,500):say text,net.sender(id)
```
`net.packet(id,500)` waits half a second at most. With `255.255.255.255:7777` as the address everybody in your network gets the message, so programs can find each other.
