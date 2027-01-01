# library: modules inside of kin, `use lists`, and packages of others, `kin add`
keys: library standard module std package packages install add dependency group count combinations permutations heap priority queue shuffle gcd prime statistics median csv spreadsheet ini zip archive matrix bignum biblioteka pakiet pakiety statystyka mediana
```kin
use lists
use stats

start
 words="to be or not to be".split(" ")
 say words.tally(),words.group(to(w) w.len)
 say mean([1.0,2.0,6.0]),[3,1,2].sorted(to(x) x),[1,2,3].reduce(0,to(sum,x) sum+x)
```
Functions of a module are used as `tally(xs)`, `xs.tally()` or `lists.tally(xs)`.
lists: reduce(xs, first, f) group(xs, key) tally pieces(xs, n) neighbors(xs, n) flat take skip sorted(xs, by) reversed common(a, b) union without smallest(xs, by) largest swap shuffled pick -> T? steps(from, to, by) choices(xs, n) orders place_in(sorted, x) -> int?; the smallest first: queue_add(mut q, x, by) queue_next(mut q, by) -> T? with by giving num
maths: PI E gcd lcm factorial ways(n, k) is_prime primes(n) factors wrap(n, size) clamp(x, low, high) between(a, b, part) hypot degrees radians asin acos log2 log10 in_base(n, base) -> text from_base(s, base) -> int?
stats, for [num]: mean median percentile(xs, p) variance deviation most_common correlation(xs, ys) line_through(xs, ys) -> (slope, height)
texts: capital title_case wrapped(s, width) -> [text] centered(s, width) indented(s, n) slug edit_distance(a, b) text_table(rows)
csv: read_csv(text, ",") -> [[text]] write_csv(rows, ",") read_ini(text) -> {text: {text: text}}
folders: all_files(folder) -> [text] files_ending(folder, ".kin") folder_size file_name file_kind zip_folder(folder, zip) unzip(zip, folder)
matrix, for [[num]]: identity(n) transposed multiplied(a, b) solved(a, b) -> [num]?
rooms: players of an online game who know where the others are: `kin learn net`
big, numbers of any size: big("123") plus minus times to_power(n) divided(n) -> (Big, int) less negated shown -> text
Packages: `kin packages [WORD]` shows the catalog, `kin add NAME` takes one of it; `kin add FOLDER`, `kin add NAME/PROJECT` (GitHub), `kin add NAME/PROJECT@1.2.0` or `kin add https://...`, then `use project`. They lie in `packages`; `packages.txt` keeps the exact version and a checksum. `kin add` alone brings back what is missing and tells what was changed, `kin remove NAME`. A package is a folder with NAME.kin. It has only the rights that a person agreed to: `kin learn safety`.
