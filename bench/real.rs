use std::collections::HashMap;
use std::time::Instant;

struct State { step: i64, total: i64, xs: Vec<i64>, ys: Vec<i64> }

fn update_xs(mut xs: Vec<i64>, step: i64) -> Vec<i64> {
    let idx = (step as usize) % xs.len();
    xs[idx] = (xs[idx] * 3 + step) % 10000;
    xs
}

fn next_state(mut s: State) -> State {
    s.step += 1;
    s.xs = update_xs(s.xs, s.step);
    let idx = (s.step as usize) % s.ys.len();
    s.ys[idx] += s.xs[idx];
    s.total += s.ys[idx];
    s
}

struct Node { val: i64, kids: Vec<Node> }

fn build_tree(depth: i32, seed: i64) -> Node {
    if depth == 0 {
        return Node { val: seed % 97, kids: Vec::new() };
    }
    let mut kids = Vec::with_capacity(3);
    for i in 0..3 {
        kids.push(build_tree(depth - 1, seed * 3 + i + 1));
    }
    Node { val: seed % 97, kids }
}

fn walk_tree(n: &Node) -> i64 {
    let mut s = n.val;
    for k in &n.kids {
        s += walk_tree(k);
    }
    s
}

struct Item { id: i64, name: String, vals: Vec<i64> }

fn write_json(items: &[Item]) -> String {
    let mut out = String::with_capacity(items.len() * 64);
    out.push('[');
    for (i, it) in items.iter().enumerate() {
        if i > 0 { out.push(','); }
        out.push_str("{\"id\":");
        out.push_str(&it.id.to_string());
        out.push_str(",\"name\":\"");
        out.push_str(&it.name);
        out.push_str("\",\"vals\":[");
        for (j, v) in it.vals.iter().enumerate() {
            if j > 0 { out.push(','); }
            out.push_str(&v.to_string());
        }
        out.push_str("]}");
    }
    out.push(']');
    out
}

fn read_json(s: &str) -> Vec<Item> {
    let b = s.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    let mut res = Vec::new();
    let skip = |i: &mut usize| {
        while *i < n && matches!(b[*i], b' ' | b'\n' | b'\r' | b'\t') { *i += 1; }
    };
    let parse_int = |i: &mut usize| -> i64 {
        skip(i);
        let mut v = 0i64;
        while *i < n && b[*i].is_ascii_digit() {
            v = v * 10 + (b[*i] - b'0') as i64;
            *i += 1;
        }
        v
    };
    let parse_str = |i: &mut usize| -> String {
        skip(i);
        if *i < n && b[*i] == b'"' { *i += 1; }
        let start = *i;
        while *i < n && b[*i] != b'"' { *i += 1; }
        let r = std::str::from_utf8(&b[start..*i]).unwrap().to_string();
        if *i < n && b[*i] == b'"' { *i += 1; }
        r
    };
    skip(&mut i);
    if i < n && b[i] == b'[' { i += 1; }
    while i < n {
        skip(&mut i);
        if i >= n || b[i] == b']' { break; }
        if b[i] == b',' { i += 1; continue; }
        if b[i] == b'{' { i += 1; }
        let mut it = Item { id: 0, name: String::new(), vals: Vec::new() };
        while i < n {
            skip(&mut i);
            if b[i] == b'}' { i += 1; break; }
            if b[i] == b',' { i += 1; continue; }
            let key = parse_str(&mut i);
            skip(&mut i);
            if i < n && b[i] == b':' { i += 1; }
            match key.as_str() {
                "id" => it.id = parse_int(&mut i),
                "name" => it.name = parse_str(&mut i),
                "vals" => {
                    skip(&mut i);
                    if i < n && b[i] == b'[' { i += 1; }
                    while i < n {
                        skip(&mut i);
                        if b[i] == b']' { i += 1; break; }
                        if b[i] == b',' { i += 1; continue; }
                        it.vals.push(parse_int(&mut i));
                    }
                }
                _ => {}
            }
        }
        res.push(it);
    }
    res
}

fn step_board(b: &[Vec<i64>], n: usize) -> Vec<Vec<i64>> {
    let mut next = vec![vec![0i64; n]; n];
    for r in 0..n {
        for c in 0..n {
            let mut nb = 0i64;
            for dr in -1isize..=1 {
                for dc in -1isize..=1 {
                    if dr != 0 || dc != 0 {
                        let rr = ((r as isize + dr + n as isize) % n as isize) as usize;
                        let cc = ((c as isize + dc + n as isize) % n as isize) as usize;
                        nb += b[rr][cc];
                    }
                }
            }
            let alive = b[r][c];
            if alive == 1 && (nb == 2 || nb == 3) { next[r][c] = 1; }
            else if alive == 0 && nb == 3 { next[r][c] = 1; }
        }
    }
    next
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args[1].as_str() {
        "state" => {
            let xs: Vec<i64> = (0..64).map(|i| i + 1).collect();
            let ys: Vec<i64> = (0..64).map(|i| i * 2).collect();
            let mut s = State { step: 0, total: 0, xs, ys };
            let t = Instant::now();
            for _ in 0..20000 { s = next_state(s); }
            println!("{} {:.0}", s.total, t.elapsed().as_secs_f64() * 1e3);
        }
        "tree" => {
            let t = Instant::now();
            let root = build_tree(10, 1);
            let mut total = 0i64;
            for _ in 0..5 { total += walk_tree(&root); }
            println!("{} {:.0}", total, t.elapsed().as_secs_f64() * 1e3);
        }
        "words" => {
            let vocab = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "sigma", "tau", "upsilon"];
            let mut doc = String::with_capacity(1_600_000);
            for i in 0..200_000 {
                if i > 0 { doc.push(' '); }
                doc.push_str(vocab[(i * 7 + 3) % vocab.len()]);
            }
            let t = Instant::now();
            let mut counts: HashMap<&str, i64> = HashMap::new();
            for w in doc.split(' ') {
                *counts.entry(w).or_insert(0) += 1;
            }
            let total: i64 = counts.iter().map(|(k, v)| k.len() as i64 * v).sum();
            println!("{} {:.0}", total, t.elapsed().as_secs_f64() * 1e3);
        }
        "json" => {
            let items: Vec<Item> = (0..85_000i64)
                .map(|i| Item { id: i, name: format!("item_{i}"), vals: vec![i % 10, (i * 3) % 10, (i * 7) % 10] })
                .collect();
            let raw = write_json(&items);
            let t = Instant::now();
            let ps = read_json(&raw);
            let out = write_json(&ps);
            let mut total: i64 = ps.iter().map(|it| it.id).sum();
            if !out.is_empty() { total += ps.len() as i64; }
            println!("{} {:.0}", total, t.elapsed().as_secs_f64() * 1e3);
        }
        "grid" => {
            let n = 128usize;
            let mut board = vec![vec![0i64; n]; n];
            for r in 0..n {
                for c in 0..n {
                    if (r * 31 + c * 17) % 5 == 0 { board[r][c] = 1; }
                }
            }
            let t = Instant::now();
            for _ in 0..40 { board = step_board(&board, n); }
            let alive: i64 = board.iter().flat_map(|row| row.iter()).sum();
            println!("{} {:.0}", alive, t.elapsed().as_secs_f64() * 1e3);
        }
        _ => {}
    }
}
