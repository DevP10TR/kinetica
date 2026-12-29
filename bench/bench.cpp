// The same programs in C++: std::vector, std::string, no checks.
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>
#include <cstring>
using namespace std; using C=chrono::steady_clock;
static double ms(C::time_point t){return chrono::duration<double,milli>(C::now()-t).count();}
static int64_t count_(int64_t n){vector<uint8_t> c(n+1);int64_t f=0;for(int64_t i=2;i<=n;i++)if(!c[i]){f++;for(int64_t j=i*i;j<=n;j+=i)c[j]=1;}return f;}
struct Body{double x,y,z,vx,vy,vz,m;};
static void step(vector<Body>&b,double dt){for(size_t i=0;i<b.size();i++)for(size_t j=i+1;j<b.size();j++){double dx=b[i].x-b[j].x,dy=b[i].y-b[j].y,dz=b[i].z-b[j].z,d=dx*dx+dy*dy+dz*dz,mag=dt/(d*sqrt(d)),mi=b[i].m*mag,mj=b[j].m*mag;b[i].vx-=dx*mj;b[i].vy-=dy*mj;b[i].vz-=dz*mj;b[j].vx+=dx*mi;b[j].vy+=dy*mi;b[j].vz+=dz*mi;}for(auto&q:b){q.x+=dt*q.vx;q.y+=dt*q.vy;q.z+=dt*q.vz;}}
static int64_t fib(int64_t n){return n<2?n:fib(n-1)+fib(n-2);}
int main(int c,char**v){string w=v[1];int64_t arg=c>2?atoll(v[2]):0;auto t=C::now();
if(w=="sieve"){int64_t s=0;for(int i=0;i<10;i++)s+=count_(5000000+arg);printf("%lld %.0f\n",(long long)s,ms(t));}
if(w=="nbody"){vector<Body>b={{0,0,0,0,0,0,39.47841760435743},{4.84143144246472090,-1.16032004402742839,-0.10362204447112311,0.60632639299583202,2.81198684491626016,-0.02521836165988763,0.03769367487038949},{8.34336671824457987,4.12479856412430479,-0.40352341711432138,-1.01077434617879236,1.82566237123041186,0.00841576137658415,0.01128632613196877},{12.8943695621391310,-15.1111514016986312,-0.22330757889265573,1.08279100644153536,0.86871301816960822,-0.01083263740136364,0.00172372405705971},{15.3796971148509165,-25.9193146099879641,0.17925877295037118,0.97909073224389798,0.59469899864767617,-0.03475595555040781,0.00203368686992463}};t=C::now();for(int i=0;i<5000000;i++)step(b,0.01);double m=ms(t);printf("%.6f %.0f\n",b[0].x,m);}
if(w=="fib"){auto r=fib(42+arg);printf("%lld %.0f\n",(long long)r,ms(t));}
if(w=="matmul"){int64_t n=500+arg;vector<double>a(n*n),b(n*n),d(n*n);for(int64_t i=0;i<n*n;i++){a[i]=i%7;b[i]=i%5;}t=C::now();for(int r=0;r<5;r++)for(int64_t i=0;i<n;i++)for(int64_t k=0;k<n;k++){double x=a[i*n+k];for(int64_t j=0;j<n;j++)d[i*n+j]+=x*b[k*n+j];}double m=ms(t);printf("%.0f %.0f\n",d[12345],m);}
if(w=="text"){int64_t s=0;for(int64_t r=0;r<300000;r++){string l="id "+to_string(r)+" name user"+to_string(r%100)+" value "+to_string(r*7);string_view v=l;size_t a=0,q;for(;;){q=v.find(' ',a);auto x=v.substr(a,q==string_view::npos?q:q-a);if(x.starts_with("user"))s+=x.size();if(q==string_view::npos)break;a=q+1;}}printf("%lld %.0f\n",(long long)s,ms(t));}
if(w=="map"){unordered_map<int64_t,int64_t>m;int64_t x=1;for(int64_t i=0;i<5000000;i++){x=x*48271%2147483647;m[x%200000]+=i;}int64_t s=0;for(auto&[k,v]:m)s=(s+k*(v%1000))%1000000007;printf("%lld %.0f\n",(long long)s,ms(t));}
}
