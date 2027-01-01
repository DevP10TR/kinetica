# Databases
SQLite is built in: a database is one file, and nothing has to be installed.
```kin
thing Person
    id: int
    name: text
    age: int

start
    d = db.open(":memory:") ?? -1
    db.run(d, "create table people (id integer primary key, name text, age integer)", [])
    each name, age in {"Ann": "30", "Bo": "12", "Cy": "41"}
        db.run(d, "insert into people (name, age) values (?, ?)", [name, age])
    found: [Person]? = json.read(db.json(d, "select * from people where age > ? order by name", ["18"]))
    each p in found ?? []
        say p.id, p.name, p.age
    say db.value(d, "select count(*) from people", []) ?? "0"
    db.close(d)
```
```out
1 Ann 30
3 Cy 41
3
```
- `db.open("shop.db")` opens the file or makes it; `":memory:"` is gone at the end.
- Values are texts in a list, one for each `?`. The column makes numbers of them. Never put them into the command itself: then a name like `O'Neill` breaks it, and a visitor could write commands of their own.

## The functions
| Function | Gives |
|---|---|
| `db.open(path) -> int?` | a number for the other functions |
| `db.run(d, sql, values) -> flag` | false when it failed; `error()` tells why. Without values several commands with `;` may stand together |
| `db.rows(d, sql, values) -> [[text]]?` | every row as texts |
| `db.value(d, sql, values) -> text?` | the first value of the first row |
| `db.json(d, sql, values) -> text` | for `json.read` into things whose fields are called like the columns |
| `db.columns(d, sql) -> [text]` | the names of the columns |
| `db.last_id(d)`, `db.changes(d)` | the number of the new row, how many rows were changed since the database was opened |
| `db.close(d)` | |

## PostgreSQL
A database on a server is opened with `db.connect`; everything else stays the same:
```kin
start
    d = db.connect(env("DATABASE_URL") ?? "") ?? -1
    if d < 0
        say error()
        exit(1)
    id = db.value(d, "insert into people (name) values (?) returning id", ["Ann"]) ?? ""
    say id, db.rows(d, "select name from people where id = ?::int", [id]) ?? []
```
The address is `postgres://user:password@host:5432/name`. Keep it in a variable of the system, never in the program. To another computer the connection is always encrypted and the name of the server is checked; `?sslmode=disable` at the end turns that off, for a network of your own. When the server ends the connection, the next command makes a new one. Inside of a transaction it gives an error instead.

## Many changes
Between `begin` and `commit` they are about 100 times faster, and all of them happen or none:
```kin
start
    d = db.open(":memory:") ?? -1
    db.run(d, "create table numbers (n integer)", [])
    db.run(d, "begin", [])
    ok = true
    each i in 0..1000
        ok = ok and db.run(d, "insert into numbers values (?)", [text(i)])
    db.run(d, ok ? "commit" : "rollback", [])
    say db.value(d, "select sum(n) from numbers", []) ?? "nothing"
```
```out
499500
```

## Often wrong
- A result that is not there: `db.value` gives `none` for an empty table, so say what to use then.
- A column that may be empty (NULL) needs a field like `note: text?`.
- A search that is slow needs an index: `create index by_name on people (name)`.
