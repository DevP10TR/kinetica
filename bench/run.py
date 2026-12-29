"""Builds and times every program; each number is the best of 5 runs, in ms."""
import ctypes, os, subprocess, sys
# One fast core for everything (children inherit it), or the numbers jump with the scheduler.
k = ctypes.windll.kernel32; k.GetCurrentProcess.restype = ctypes.c_void_p
k.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]; k.SetPriorityClass.argtypes = [ctypes.c_void_p, ctypes.c_uint]
here = os.path.dirname(os.path.abspath(__file__)); os.chdir(here)
kin = '../target/release/kin.exe'; out = '../target/bench'; os.makedirs(out, exist_ok=True)
names = ['sieve', 'nbody', 'fib', 'matmul', 'text', 'map']
def sh(a): 
    r = subprocess.run(a, capture_output=True, text=True)
    if r.returncode: sys.exit(f'{a}\n{r.stdout}{r.stderr}')
    return r.stdout
sh(['../third_party/llvm/bin/clang++.exe', '-O3', '-march=x86-64-v2', '-std=c++20', 'bench.cpp', '-o', f'{out}/cpp.exe'])
sh(['../third_party/llvm/bin/clang++.exe', '-O3', '-march=native', '-std=c++20', 'bench.cpp', '-o', f'{out}/cppn.exe'])
sh([os.path.expanduser('~/.cargo/bin/rustc.exe'), '-Copt-level=3', '-Ctarget-cpu=x86-64-v2', 'bench.rs', '-o', f'{out}/rs.exe'])
for n in names: sh([kin, 'build', f'{n}.kin', '-o', f'{out}/{n}.exe'])
k.SetProcessAffinityMask(k.GetCurrentProcess(), 1 << 4); k.SetPriorityClass(k.GetCurrentProcess(), 0x80)
rows = []
for n in names:
    cmds = {'C++': [f'{out}/cpp.exe', n], 'C++ native': [f'{out}/cppn.exe', n], 'Rust': [f'{out}/rs.exe', n], 'Kinetica build': [f'{out}/{n}.exe'], 'Kinetica run': [kin, 'run', f'{n}.kin']}
    best, answers = {}, set()
    for _ in range(5):
        for k, c in cmds.items():
            a, ms = sh(c).split(); answers.add(a); best[k] = min(best.get(k, 1e9), int(ms))
    if len(answers) != 1: sys.exit(f'{n}: different answers {answers}')
    rows.append((n, best))
print('| program | ' + ' | '.join(rows[0][1]) + ' |'); print('|---' * 6 + '|')
for n, b in rows: print(f'| {n} | ' + ' | '.join(str(v) for v in b.values()) + ' |')
