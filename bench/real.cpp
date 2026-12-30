#include <chrono>
#include <cstdint>
#include <cstdio>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>
using namespace std;
using C = chrono::steady_clock;
static double ms(C::time_point t) { return chrono::duration<double, milli>(C::now() - t).count(); }

// 1. state
struct State {
    int64_t step;
    int64_t total;
    vector<int64_t> xs;
    vector<int64_t> ys;
};
static vector<int64_t> update_xs(vector<int64_t> xs, int64_t step) {
    size_t idx = (size_t)(step % (int64_t)xs.size());
    xs[idx] = (xs[idx] * 3 + step) % 10000;
    return xs;
}
static State next_state(State s) {
    s.step += 1;
    s.xs = update_xs(std::move(s.xs), s.step);
    size_t idx = (size_t)(s.step % (int64_t)s.ys.size());
    s.ys[idx] += s.xs[idx];
    s.total += s.ys[idx];
    return s;
}

// 2. tree
struct Node {
    int64_t val;
    vector<Node> kids;
};
static Node build_tree(int depth, int64_t seed) {
    if (depth == 0) return Node{seed % 97, {}};
    vector<Node> kids;
    kids.reserve(3);
    for (int i = 0; i < 3; i++) kids.push_back(build_tree(depth - 1, seed * 3 + i + 1));
    return Node{seed % 97, std::move(kids)};
}
static int64_t walk_tree(const Node& n) {
    int64_t s = n.val;
    for (const auto& k : n.kids) s += walk_tree(k);
    return s;
}

// 4. json
struct Item {
    int64_t id;
    string name;
    vector<int64_t> vals;
};
static string write_json(const vector<Item>& items) {
    string out;
    out.reserve(items.size() * 64);
    out.push_back('[');
    for (size_t i = 0; i < items.size(); i++) {
        if (i) out.push_back(',');
        out += "{\"id\":";
        out += to_string(items[i].id);
        out += ",\"name\":\"";
        out += items[i].name;
        out += "\",\"vals\":[";
        for (size_t j = 0; j < items[i].vals.size(); j++) {
            if (j) out.push_back(',');
            out += to_string(items[i].vals[j]);
        }
        out += "]}";
    }
    out.push_back(']');
    return out;
}
static vector<Item> read_json(const string& s) {
    vector<Item> res;
    size_t i = 0, n = s.size();
    auto skip = [&]() { while (i < n && (s[i] == ' ' || s[i] == '\n' || s[i] == '\r' || s[i] == '\t')) i++; };
    auto parse_int = [&]() -> int64_t {
        skip();
        int64_t v = 0;
        while (i < n && s[i] >= '0' && s[i] <= '9') { v = v * 10 + (s[i] - '0'); i++; }
        return v;
    };
    auto parse_str = [&]() -> string {
        skip();
        if (i < n && s[i] == '"') i++;
        size_t start = i;
        while (i < n && s[i] != '"') i++;
        string r = s.substr(start, i - start);
        if (i < n && s[i] == '"') i++;
        return r;
    };
    skip();
    if (i < n && s[i] == '[') i++;
    while (i < n) {
        skip();
        if (i >= n || s[i] == ']') break;
        if (s[i] == ',') { i++; continue; }
        if (s[i] == '{') i++;
        Item it{0, "", {}};
        while (i < n) {
            skip();
            if (s[i] == '}') { i++; break; }
            if (s[i] == ',') { i++; continue; }
            string key = parse_str();
            skip(); if (i < n && s[i] == ':') i++;
            if (key == "id") it.id = parse_int();
            else if (key == "name") it.name = parse_str();
            else if (key == "vals") {
                skip(); if (i < n && s[i] == '[') i++;
                while (i < n) {
                    skip();
                    if (s[i] == ']') { i++; break; }
                    if (s[i] == ',') { i++; continue; }
                    it.vals.push_back(parse_int());
                }
            }
        }
        res.push_back(std::move(it));
    }
    return res;
}

// 5. grid
static vector<vector<int64_t>> step_board(const vector<vector<int64_t>>& b, int n) {
    vector<vector<int64_t>> next(n, vector<int64_t>(n, 0));
    for (int r = 0; r < n; r++) {
        for (int c = 0; c < n; c++) {
            int64_t nb = 0;
            for (int dr = -1; dr <= 1; dr++) {
                for (int dc = -1; dc <= 1; dc++) {
                    if (dr != 0 || dc != 0) {
                        int rr = (r + dr + n) % n;
                        int cc = (c + dc + n) % n;
                        nb += b[rr][cc];
                    }
                }
            }
            int64_t alive = b[r][c];
            if (alive == 1 && (nb == 2 || nb == 3)) next[r][c] = 1;
            else if (alive == 0 && nb == 3) next[r][c] = 1;
            else next[r][c] = 0;
        }
    }
    return next;
}

int main(int c, char** v) {
    string w = v[1];
    if (w == "state") {
        vector<int64_t> xs(64), ys(64);
        for (int i = 0; i < 64; i++) { xs[i] = i + 1; ys[i] = i * 2; }
        State s{0, 0, std::move(xs), std::move(ys)};
        auto t = C::now();
        for (int i = 0; i < 20000; i++) s = next_state(std::move(s));
        printf("%lld %.0f\n", (long long)s.total, ms(t));
    } else if (w == "tree") {
        auto t = C::now();
        Node root = build_tree(10, 1);
        int64_t total = 0;
        for (int r = 0; r < 5; r++) total += walk_tree(root);
        printf("%lld %.0f\n", (long long)total, ms(t));
    } else if (w == "words") {
        vector<string> vocab = {"alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "sigma", "tau", "upsilon"};
        string doc;
        doc.reserve(1600000);
        for (int i = 0; i < 200000; i++) {
            if (i) doc.push_back(' ');
            doc += vocab[(i * 7 + 3) % vocab.size()];
        }
        auto t = C::now();
        unordered_map<string_view, int64_t> counts;
        string_view dv = doc;
        size_t pos = 0;
        while (pos <= dv.size()) {
            size_t sp = dv.find(' ', pos);
            string_view word = (sp == string_view::npos) ? dv.substr(pos) : dv.substr(pos, sp - pos);
            counts[word] += 1;
            if (sp == string_view::npos) break;
            pos = sp + 1;
        }
        int64_t total = 0;
        for (auto& [k, val] : counts) total += (int64_t)k.size() * val;
        printf("%lld %.0f\n", (long long)total, ms(t));
    } else if (w == "json") {
        vector<Item> items;
        items.reserve(85000);
        for (int64_t i = 0; i < 85000; i++) {
            items.push_back({i, "item_" + to_string(i), {i % 10, (i * 3) % 10, (i * 7) % 10}});
        }
        string raw = write_json(items);
        auto t = C::now();
        auto ps = read_json(raw);
        string out = write_json(ps);
        int64_t total = 0;
        for (const auto& it : ps) total += it.id;
        if (!out.empty()) total += (int64_t)ps.size();
        printf("%lld %.0f\n", (long long)total, ms(t));
    } else if (w == "grid") {
        const int n = 128;
        vector<vector<int64_t>> board(n, vector<int64_t>(n, 0));
        for (int r = 0; r < n; r++)
            for (int c = 0; c < n; c++)
                if ((r * 31 + c * 17) % 5 == 0) board[r][c] = 1;
        auto t = C::now();
        for (int step = 0; step < 40; step++) board = step_board(board, n);
        int64_t alive = 0;
        for (int r = 0; r < n; r++)
            for (int c = 0; c < n; c++)
                alive += board[r][c];
        printf("%lld %.0f\n", (long long)alive, ms(t));
    }
}
