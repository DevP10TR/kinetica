# db: databases (SQLite, PostgreSQL), checksums, codes
keys: database databases sql sqlite postgres postgresql pg server table query select insert db store records baza danych bazy zapytanie hash sha256 md5 checksum base64 encode decode secret token password uuid skrót hasło
```kin
thing Person(id:int,name:text,age:int,member:flag)

start
 db_id=db.open("people.db")??-1 # a file; ":memory:" is gone at the end
 if db_id<0
  say error()
  exit(1)
 db.run(db_id,"create table if not exists people (id integer primary key, name text, age integer, member flag)",[])
 if not db.run(db_id,"insert into people (name, age, member) values (?, ?, ?)",["Ann","30","1"])
  say error()
 people:[Person]?=json.read(db.json(db_id,"select * from people where age > ? order by name",["20"]))
 each p in people??[]:say p.id,p.name,p.member
 say db.value(db_id,"select count(*) from people",[])??"0"
 db.close(db_id)
```
Values always go in through `?`, never into the text of the command: so nobody can break it. They are given as text; the column makes numbers of them.
db.open(path) -> int?   db.run(id, sql, values) -> flag; several commands with `;` are fine   db.rows(id, sql, values) -> [[text]]?   db.value(...) -> text?: the first one
db.json(id, sql, values) -> text for json.read into things; `flag` columns give true and false   db.columns(id, sql) -> [text]   db.last_id(id)   db.changes(id): all since it was opened   db.close(id)
PostgreSQL: `db.connect(env("DATABASE_URL")??"")` -> int? instead of `db.open`, with `postgres://user:password@host:5432/name`; all other functions are the same. The id of a new row: `db.value(d,"insert into t (name) values (?) returning id",["Ann"])`. A `?` whose type is not clear: `?::int`. Several threads may use one connection; they take turns.
Many changes are 100 times faster between `begin` and `commit`.
hash.text(s, "sha256") -> text, also sha512 sha1 md5 crc32   hash.file(path, kind) -> text?   hash.sign(s, key): HMAC   hash.secret(16) -> text: safe random letters for tokens (never `random`)
Passwords: keep `hash.password(word) -> text`, never the password; at sign in `hash.check(word, kept) -> flag`
base64(bytes) -> text   from_base64(s) -> [int]?   `base64(s.bytes())`, `bytes_text(b)`   from_url(s) undoes web.url
Connections between programs: `kin learn net`.
