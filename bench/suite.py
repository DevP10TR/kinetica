"""Real-world benchmark suite: alternating runs, best & median, configurable kin.exe path."""
import argparse, ctypes, json, os, statistics, subprocess, sys

k = ctypes.windll.kernel32
k.GetCurrentProcess.restype = ctypes.c_void_p
k.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
k.SetPriorityClass.argtypes = [ctypes.c_void_p, ctypes.c_uint]

def find_tool(candidates):
    for p in candidates:
        if p and os.path.exists(p):
            return os.path.abspath(p)
    return candidates[0]

def sh(a):
    r = subprocess.run(a, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f'Command failed: {a}\n{r.stdout}{r.stderr}')
    return r.stdout

def main():
    here = os.path.dirname(os.path.abspath(__file__))
    os.chdir(here)

    ap = argparse.ArgumentParser(description='Run Kinetica vs C++ vs Rust benchmarks.')
    ap.add_argument('--kin', default=None, help='Path to kin.exe')
    ap.add_argument('--clang', default=None, help='Path to clang++.exe')
    ap.add_argument('--rustc', default=None, help='Path to rustc.exe')
    ap.add_argument('--runs', type=int, default=15, help='Number of alternating runs (default 15)')
    ap.add_argument('--save', action='store_true', help='Save results to baseline_real.json')
    ap.add_argument('--only', nargs='*', default=None, help='Subset of benchmark names to run')
    args = ap.parse_args()

    kin = find_tool([args.kin, '../kin-0.10.0.exe', '../target/release/kin.exe', '../../Kinetic/target/release/kin.exe'])
    clang = find_tool([args.clang, '../third_party/llvm/bin/clang++.exe', '../../Kinetic/third_party/llvm/bin/clang++.exe'])
    rustc = find_tool([args.rustc, os.path.expanduser('~/.cargo/bin/rustc.exe')])

    out = os.path.abspath('../target_bench')
    os.makedirs(out, exist_ok=True)

    names = args.only if args.only else ['state', 'tree', 'words', 'json', 'grid']

    sh([clang, '-O3', '-march=x86-64-v2', '-std=c++20', 'real.cpp', '-o', f'{out}/real_cpp.exe'])
    sh([clang, '-O3', '-march=native', '-std=c++20', 'real.cpp', '-o', f'{out}/real_cppn.exe'])
    sh([rustc, '-Copt-level=3', '-Ctarget-cpu=x86-64-v2', 'real.rs', '-o', f'{out}/real_rs.exe'])
    for n in names:
        sh([kin, 'build', f'{n}.kin', '-o', f'{out}/{n}.exe'])

    k.SetProcessAffinityMask(k.GetCurrentProcess(), 1 << 4)
    k.SetPriorityClass(k.GetCurrentProcess(), 0x80)

    results = {}
    for n in names:
        cmds = [
            ('C++', [f'{out}/real_cpp.exe', n]),
            ('C++ native', [f'{out}/real_cppn.exe', n]),
            ('Rust', [f'{out}/real_rs.exe', n]),
            ('Kinetica build', [f'{out}/{n}.exe']),
        ]
        samples = {label: [] for label, _ in cmds}
        answers = set()
        for r in range(args.runs):
            order = cmds if (r % 2 == 0) else list(reversed(cmds))
            for label, cmd in order:
                a, ms = sh(cmd).split()
                answers.add(a)
                samples[label].append(int(ms))
        if len(answers) != 1:
            sys.exit(f'{n}: mismatched answers across languages: {answers}')
        results[n] = {
            label: {'best': min(vals), 'median': int(statistics.median(vals))}
            for label, vals in samples.items()
        }

    labels = list(next(iter(results.values())).keys())
    print(f'Alternating runs: {args.runs} (format: best / median in ms)\n')
    print('| program | ' + ' | '.join(labels) + ' |')
    print('|---' * (len(labels) + 1) + '|')
    for n, b in results.items():
        cells = [f"{b[l]['best']} / {b[l]['median']}" for l in labels]
        print(f'| {n} | ' + ' | '.join(cells) + ' |')

    baseline_path = 'baseline_real.json'
    if args.save:
        with open(baseline_path, 'w', encoding='utf-8') as f:
            json.dump(results, f, indent=2)
        print(f'\nSaved {baseline_path}')
    elif os.path.exists(baseline_path):
        with open(baseline_path, 'r', encoding='utf-8') as f:
            old = json.load(f)
        print('\nKinetica build median vs saved baseline:')
        for n, b in results.items():
            if n in old and 'Kinetica build' in old[n]:
                prev = old[n]['Kinetica build']['median']
                curr = b['Kinetica build']['median']
                if prev > 0:
                    diff = (curr - prev) / prev * 100.0
                    sign = '+' if diff > 0 else ''
                    print(f'  {n}: {prev} ms -> {curr} ms ({sign}{diff:.1f}%)')

if __name__ == '__main__':
    main()
