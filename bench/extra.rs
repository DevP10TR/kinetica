use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Instant;

struct Particle { x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64, mass: f64, life: f64 }

fn work_alloc(seed: i64) -> i64 {
    let mut xs = Vec::new();
    for i in 0..16 {
        xs.push((seed + i * 13) % 97);
    }
    for i in 1..16 {
        xs[i] = xs[i] + xs[i - 1];
    }
    xs[15]
}

fn escape_row(y: i64, size: i64) -> i64 {
    let mut sum = 0i64;
    for x in 0..size {
        let cr = (x as f64) / (size as f64) * 3.0 - 2.0;
        let ci = (y as f64) / (size as f64) * 2.0 - 1.0;
        let (mut a, mut b) = (0.0f64, 0.0f64);
        let mut n = 0i64;
        while n < 200 && a * a + b * b < 4.0 {
            let t = a * a - b * b + cr;
            b = 2.0 * a * b + ci;
            a = t;
            n += 1;
        }
        sum += n;
    }
    sum
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args[1].as_str() {
        "particles" => {
            let n = 200_000usize;
            let mut ps = Vec::with_capacity(n);
            for i in 0..n {
                let f = (i as f64) * 0.001;
                ps.push(Particle { x: f, y: f * 2.0, z: f * 3.0, vx: 0.1, vy: -0.2, vz: 0.05, mass: 1.5, life: 100.0 });
            }
            let t = Instant::now();
            for _ in 0..100 {
                for p in ps.iter_mut() {
                    p.x += p.vx * 0.016;
                    p.y += p.vy * 0.016;
                    p.z += p.vz * 0.016;
                    p.life -= 0.016;
                }
            }
            let mut total = 0.0;
            for p in &ps { total += p.x + p.life; }
            println!("{total:.2} {:.0}", t.elapsed().as_secs_f64() * 1e3);
        }
        "nested" => {
            let n = 256usize;
            let mut grid: Vec<Vec<i64>> = (0..n)
                .map(|r| (0..n).map(|c| ((r * 31 + c * 17) % 1000) as i64).collect())
                .collect();
            let t = Instant::now();
            for _ in 0..100 {
                for r in 1..n - 1 {
                    for c in 1..n - 1 {
                        grid[r][c] = (grid[r - 1][c] + grid[r + 1][c] + grid[r][c - 1] + grid[r][c + 1]) / 4;
                    }
                }
            }
            let mut total = 0i64;
            for r in 0..n {
                for c in 0..n {
                    total += grid[r][c];
                }
            }
            println!("{total} {:.0}", t.elapsed().as_secs_f64() * 1e3);
        }
        "alloc" => {
            let t = Instant::now();
            let mut total = 0i64;
            for i in 0..400_000 {
                total += work_alloc(i);
            }
            println!("{total} {:.0}", t.elapsed().as_secs_f64() * 1e3);
        }
        "par" => {
            let size = 1600i64;
            let nt = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
            let t = Instant::now();
            let next_row = AtomicI64::new(0);
            let total: i64 = std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(nt);
                for _ in 0..nt {
                    handles.push(s.spawn(|| {
                        let mut local = 0i64;
                        loop {
                            let y = next_row.fetch_add(1, Ordering::Relaxed);
                            if y >= size { break; }
                            local += escape_row(y, size);
                        }
                        local
                    }));
                }
                handles.into_iter().map(|h| h.join().unwrap()).sum()
            });
            println!("{total} {:.0}", t.elapsed().as_secs_f64() * 1e3);
        }
        _ => {}
    }
}
