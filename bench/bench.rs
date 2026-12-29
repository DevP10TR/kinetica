// The same programs in ordinary safe Rust. Overflow checks are off, as is usual for release builds.
use std::time::Instant;
fn count(n:usize)->i64{let mut c=vec![false;n+1];let mut f=0;for i in 2..=n{if !c[i]{f+=1;let mut j=i*i;while j<=n{c[j]=true;j+=i}}}f}
struct Body{x:f64,y:f64,z:f64,vx:f64,vy:f64,vz:f64,m:f64}
fn step(b:&mut Vec<Body>,dt:f64){for i in 0..b.len(){for j in i+1..b.len(){let(dx,dy,dz)=(b[i].x-b[j].x,b[i].y-b[j].y,b[i].z-b[j].z);let d=dx*dx+dy*dy+dz*dz;let mag=dt/(d*d.sqrt());let(mi,mj)=(b[i].m*mag,b[j].m*mag);b[i].vx-=dx*mj;b[i].vy-=dy*mj;b[i].vz-=dz*mj;b[j].vx+=dx*mi;b[j].vy+=dy*mi;b[j].vz+=dz*mi;}}for q in b.iter_mut(){q.x+=dt*q.vx;q.y+=dt*q.vy;q.z+=dt*q.vz;}}
fn fib(n:i64)->i64{if n<2{n}else{fib(n-1)+fib(n-2)}}
fn main(){let a:Vec<String>=std::env::args().collect();let k:i64=a.get(2).map_or(0,|x|x.parse().unwrap());let mut t=Instant::now();
match a[1].as_str(){
"sieve"=>{let s:i64=(0..10).map(|_|count((5000000+k) as usize)).sum();println!("{s} {:.0}",t.elapsed().as_secs_f64()*1e3)}
"nbody"=>{let v=|x,y,z,vx,vy,vz,m|Body{x,y,z,vx,vy,vz,m};let mut b=vec![v(0.,0.,0.,0.,0.,0.,39.47841760435743),v(4.84143144246472090,-1.16032004402742839,-0.10362204447112311,0.60632639299583202,2.81198684491626016,-0.02521836165988763,0.03769367487038949),v(8.34336671824457987,4.12479856412430479,-0.40352341711432138,-1.01077434617879236,1.82566237123041186,0.00841576137658415,0.01128632613196877),v(12.8943695621391310,-15.1111514016986312,-0.22330757889265573,1.08279100644153536,0.86871301816960822,-0.01083263740136364,0.00172372405705971),v(15.3796971148509165,-25.9193146099879641,0.17925877295037118,0.97909073224389798,0.59469899864767617,-0.03475595555040781,0.00203368686992463)];t=Instant::now();for _ in 0..5000000{step(&mut b,0.01)}println!("{:.6} {:.0}",b[0].x,t.elapsed().as_secs_f64()*1e3)}
"fib"=>{let r=fib(42+k);println!("{r} {:.0}",t.elapsed().as_secs_f64()*1e3)}
"matmul"=>{let n=(500+k) as usize;let a:Vec<f64>=(0..n*n).map(|i|(i%7) as f64).collect();let b:Vec<f64>=(0..n*n).map(|i|(i%5) as f64).collect();let mut c=vec![0.0;n*n];t=Instant::now();for _ in 0..5{for i in 0..n{for k in 0..n{let x=a[i*n+k];for j in 0..n{c[i*n+j]+=x*b[k*n+j]}}}}println!("{:.0} {:.0}",c[12345],t.elapsed().as_secs_f64()*1e3)}
"map"=>{let mut m:std::collections::HashMap<i64,i64>=Default::default();let mut x=1i64;for i in 0..5000000{x=(x*48271)%2147483647;*m.entry(x%200000).or_insert(0)+=i;}let s=m.iter().fold(0i64,|a,(k,v)|(a+k*(v%1000))%1000000007);println!("{s} {:.0}",t.elapsed().as_secs_f64()*1e3)}
_=>{let mut s=0;for r in 0..300000i64{let l=format!("id {r} name user{} value {}",r%100,r*7);for w in l.split(' '){if w.starts_with("user"){s+=w.len()}}}println!("{s} {:.0}",t.elapsed().as_secs_f64()*1e3)}
}}
