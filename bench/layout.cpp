// Memory layout experiment: A (list of pointers), B (contiguous AoS), C (SoA).
// Compares 2/8 fields, 7/8 fields (N=1000 and N=1000000), sort, random read, and struct copy.
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <numeric>
#include <vector>
using namespace std;
using Clock = chrono::steady_clock;
static double ms(Clock::time_point t) { return chrono::duration<double, milli>(Clock::now() - t).count(); }

struct Particle {
    double x, y, z, vx, vy, vz, mass, life;
};

struct SoA {
    vector<double> x, y, z, vx, vy, vz, mass, life;
    SoA(size_t n) : x(n), y(n), z(n), vx(n), vy(n), vz(n), mass(n), life(n) {}
};

struct Stats { double best, median; };

template <typename FA, typename FB, typename FC>
static void measure3(const char* name, int runs, FA&& fa, FB&& fb, FC&& fc) {
    vector<double> ta, tb, tc;
    double ra = 0, rb = 0, rc = 0;
    for (int r = 0; r < runs; r++) {
        if (r % 2 == 0) {
            auto t0 = Clock::now(); ra = fa(); ta.push_back(ms(t0));
            auto t1 = Clock::now(); rb = fb(); tb.push_back(ms(t1));
            auto t2 = Clock::now(); rc = fc(); tc.push_back(ms(t2));
        } else {
            auto t2 = Clock::now(); rc = fc(); tc.push_back(ms(t2));
            auto t1 = Clock::now(); rb = fb(); tb.push_back(ms(t1));
            auto t0 = Clock::now(); ra = fa(); ta.push_back(ms(t0));
        }
    }
    auto stat = [](vector<double> v) -> Stats {
        sort(v.begin(), v.end());
        return {v.front(), v[v.size() / 2]};
    };
    auto sa = stat(ta), sb = stat(tb), sc = stat(tc);
    printf("| %-28s | %6.2f / %6.2f | %6.2f / %6.2f | %6.2f / %6.2f | (chk %.1f %.1f %.1f)\n",
           name, sa.best, sa.median, sb.best, sb.median, sc.best, sc.median, ra, rb, rc);
}

static void init_all(size_t n, vector<Particle*>& a, vector<Particle>& b, SoA& c) {
    a.resize(n);
    b.resize(n);
    uint64_t rng = 123456789ULL;
    for (size_t i = 0; i < n; i++) {
        rng = rng * 6364136223846793005ULL + 1442695040888963407ULL;
        double x = (double)(rng % 100000) * 0.01;
        Particle p{x, x * 2.0, x * 3.0, 0.1, -0.2, 0.05, 1.5, 100.0};
        a[i] = new Particle(p);
        b[i] = p;
        c.x[i] = p.x; c.y[i] = p.y; c.z[i] = p.z;
        c.vx[i] = p.vx; c.vy[i] = p.vy; c.vz[i] = p.vz;
        c.mass[i] = p.mass; c.life[i] = p.life;
    }
}

static void free_a(vector<Particle*>& a) {
    for (auto* p : a) delete p;
    a.clear();
}

int main() {
    printf("Alternating runs: 15 (format: best / median in ms)\n\n");
    printf("| Benchmark                    | A: ptrs (now)   | B: AoS (flat)   | C: SoA (cols)   |\n");
    printf("|------------------------------|-----------------|-----------------|-----------------|\n");

    const double dt = 0.016;
    for (size_t n : {(size_t)1000, (size_t)1000000}) {
        int iters = (n == 1000) ? 20000 : 20;
        vector<Particle*> a;
        vector<Particle> b;
        SoA c(n);
        init_all(n, a, b, c);

        char label2[64], label7[64];
        snprintf(label2, sizeof(label2), "2/8 fields (N=%zu)", n);
        snprintf(label7, sizeof(label7), "7/8 fields (N=%zu)", n);

        measure3(label2, 15,
            [&]() {
                for (int it = 0; it < iters; it++)
                    for (size_t i = 0; i < n; i++) a[i]->x += a[i]->vx * dt;
                return a[0]->x;
            },
            [&]() {
                for (int it = 0; it < iters; it++)
                    for (size_t i = 0; i < n; i++) b[i].x += b[i].vx * dt;
                return b[0].x;
            },
            [&]() {
                for (int it = 0; it < iters; it++)
                    for (size_t i = 0; i < n; i++) c.x[i] += c.vx[i] * dt;
                return c.x[0];
            });

        measure3(label7, 15,
            [&]() {
                for (int it = 0; it < iters; it++)
                    for (size_t i = 0; i < n; i++) {
                        a[i]->x += a[i]->vx * dt;
                        a[i]->y += a[i]->vy * dt;
                        a[i]->z += a[i]->vz * dt;
                        a[i]->life -= dt;
                    }
                return a[0]->x + a[0]->life;
            },
            [&]() {
                for (int it = 0; it < iters; it++)
                    for (size_t i = 0; i < n; i++) {
                        b[i].x += b[i].vx * dt;
                        b[i].y += b[i].vy * dt;
                        b[i].z += b[i].vz * dt;
                        b[i].life -= dt;
                    }
                return b[0].x + b[0].life;
            },
            [&]() {
                for (int it = 0; it < iters; it++)
                    for (size_t i = 0; i < n; i++) {
                        c.x[i] += c.vx[i] * dt;
                        c.y[i] += c.vy[i] * dt;
                        c.z[i] += c.vz[i] * dt;
                        c.life[i] -= dt;
                    }
                return c.x[0] + c.life[0];
            });

        free_a(a);
    }

    // Sort (N=100,000), random read (1,000,000), single-struct copy (1,000,000)
    const size_t ns = 100000;
    vector<Particle*> sa;
    vector<Particle> sb;
    SoA sc(ns);
    init_all(ns, sa, sb, sc);

    vector<size_t> idx(1000000);
    uint64_t rng = 987654321ULL;
    for (size_t i = 0; i < idx.size(); i++) {
        rng = rng * 6364136223846793005ULL + 1442695040888963407ULL;
        idx[i] = (size_t)(rng % ns);
    }

    measure3("sort by x (N=100000)", 15,
        [&]() {
            auto tmp = sa;
            sort(tmp.begin(), tmp.end(), [](const Particle* p, const Particle* q) { return p->x < q->x; });
            return tmp[0]->x;
        },
        [&]() {
            auto tmp = sb;
            sort(tmp.begin(), tmp.end(), [](const Particle& p, const Particle& q) { return p.x < q.x; });
            return tmp[0].x;
        },
        [&]() {
            vector<size_t> perm(ns);
            iota(perm.begin(), perm.end(), 0);
            sort(perm.begin(), perm.end(), [&](size_t i, size_t j) { return sc.x[i] < sc.x[j]; });
            SoA out(ns);
            for (size_t i = 0; i < ns; i++) {
                size_t k = perm[i];
                out.x[i] = sc.x[k]; out.y[i] = sc.y[k]; out.z[i] = sc.z[k];
                out.vx[i] = sc.vx[k]; out.vy[i] = sc.vy[k]; out.vz[i] = sc.vz[k];
                out.mass[i] = sc.mass[k]; out.life[i] = sc.life[k];
            }
            return out.x[0];
        });

    measure3("random read 8 fields (1M)", 15,
        [&]() {
            double s = 0;
            for (size_t k : idx) {
                Particle* p = sa[k];
                s += p->x + p->y + p->z + p->vx + p->vy + p->vz + p->mass + p->life;
            }
            return s;
        },
        [&]() {
            double s = 0;
            for (size_t k : idx) {
                const Particle& p = sb[k];
                s += p.x + p.y + p.z + p.vx + p.vy + p.vz + p.mass + p.life;
            }
            return s;
        },
        [&]() {
            double s = 0;
            for (size_t k : idx) {
                s += sc.x[k] + sc.y[k] + sc.z[k] + sc.vx[k] + sc.vy[k] + sc.vz[k] + sc.mass[k] + sc.life[k];
            }
            return s;
        });

    measure3("copy 1 struct to var (1M)", 15,
        [&]() {
            double s = 0;
            for (size_t k : idx) {
                Particle p = *sa[k];
                s += p.x + p.life;
            }
            return s;
        },
        [&]() {
            double s = 0;
            for (size_t k : idx) {
                Particle p = sb[k];
                s += p.x + p.life;
            }
            return s;
        },
        [&]() {
            double s = 0;
            for (size_t k : idx) {
                Particle p{sc.x[k], sc.y[k], sc.z[k], sc.vx[k], sc.vy[k], sc.vz[k], sc.mass[k], sc.life[k]};
                s += p.x + p.life;
            }
            return s;
        });

    free_a(sa);
    return 0;
}
