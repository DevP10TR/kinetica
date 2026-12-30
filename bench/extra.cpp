#include <atomic>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <string>
#include <thread>
#include <vector>
using namespace std;
using C = chrono::steady_clock;
static double ms(C::time_point t) { return chrono::duration<double, milli>(C::now() - t).count(); }

struct Particle { double x, y, z, vx, vy, vz, mass, life; };

static int64_t work_alloc(int64_t seed) {
    vector<int64_t> xs;
    for (int64_t i = 0; i < 16; i++) xs.push_back((seed + i * 13) % 97);
    for (int64_t i = 1; i < 16; i++) xs[i] = xs[i] + xs[i - 1];
    return xs[15];
}

static int64_t escape_row(int64_t y, int64_t size) {
    int64_t sum = 0;
    for (int64_t x = 0; x < size; x++) {
        double cr = (double)x / (double)size * 3.0 - 2.0;
        double ci = (double)y / (double)size * 2.0 - 1.0;
        double a = 0.0, b = 0.0;
        int64_t n = 0;
        while (n < 200 && a * a + b * b < 4.0) {
            double t = a * a - b * b + cr;
            b = 2.0 * a * b + ci;
            a = t;
            n += 1;
        }
        sum += n;
    }
    return sum;
}

int main(int c, char** v) {
    string w = v[1];
    if (w == "particles") {
        const int64_t n = 200000;
        vector<Particle> ps;
        ps.reserve(n);
        for (int64_t i = 0; i < n; i++) {
            double f = i * 0.001;
            ps.push_back({f, f * 2.0, f * 3.0, 0.1, -0.2, 0.05, 1.5, 100.0});
        }
        auto t = C::now();
        for (int step = 0; step < 100; step++) {
            for (int64_t i = 0; i < n; i++) {
                ps[i].x += ps[i].vx * 0.016;
                ps[i].y += ps[i].vy * 0.016;
                ps[i].z += ps[i].vz * 0.016;
                ps[i].life -= 0.016;
            }
        }
        double total = 0.0;
        for (int64_t i = 0; i < n; i++) total += ps[i].x + ps[i].life;
        double m = ms(t);
        printf("%.2f %.0f\n", total, m);
    } else if (w == "nested") {
        const int64_t n = 256;
        vector<vector<int64_t>> grid(n, vector<int64_t>(n));
        for (int64_t r = 0; r < n; r++)
            for (int64_t c = 0; c < n; c++)
                grid[r][c] = (r * 31 + c * 17) % 1000;
        auto t = C::now();
        for (int step = 0; step < 100; step++) {
            for (int64_t r = 1; r < n - 1; r++) {
                for (int64_t c = 1; c < n - 1; c++) {
                    grid[r][c] = (grid[r - 1][c] + grid[r + 1][c] + grid[r][c - 1] + grid[r][c + 1]) / 4;
                }
            }
        }
        int64_t total = 0;
        for (int64_t r = 0; r < n; r++)
            for (int64_t c = 0; c < n; c++)
                total += grid[r][c];
        double m = ms(t);
        printf("%lld %.0f\n", (long long)total, m);
    } else if (w == "alloc") {
        auto t = C::now();
        int64_t total = 0;
        for (int64_t i = 0; i < 400000; i++) total += work_alloc(i);
        double m = ms(t);
        printf("%lld %.0f\n", (long long)total, m);
    } else if (w == "par") {
        const int64_t size = 1600;
        unsigned nt = thread::hardware_concurrency();
        if (nt == 0) nt = 4;
        auto t = C::now();
        atomic<int64_t> next_row{0};
        vector<int64_t> partial(nt, 0);
        vector<thread> threads;
        for (unsigned tid = 0; tid < nt; tid++) {
            threads.emplace_back([&, tid]() {
                int64_t local = 0;
                for (;;) {
                    int64_t y = next_row.fetch_add(1, memory_order_relaxed);
                    if (y >= size) break;
                    local += escape_row(y, size);
                }
                partial[tid] = local;
            });
        }
        for (auto& th : threads) th.join();
        int64_t total = 0;
        for (auto v : partial) total += v;
        double m = ms(t);
        printf("%lld %.0f\n", (long long)total, m);
    }
}
