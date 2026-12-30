"""Kinetica against Blood, in turns: python compare.py FOLDER_OF_KIN_EXES ROUNDS all|'NAMES' BLOOD_EXE..."""
import ctypes, statistics, subprocess, sys
k = ctypes.windll.kernel32
k.GetCurrentProcess.restype = ctypes.c_void_p
k.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
k.SetPriorityClass.argtypes = [ctypes.c_void_p, ctypes.c_uint]
k.SetProcessAffinityMask(k.GetCurrentProcess(), 1 << 4)
k.SetPriorityClass(k.GetCurrentProcess(), 0x80)
folder, rounds, names, blood = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4:]
ALL = 'fib sieve nbody matmul text map words particles nested json sort search'
for n in (ALL if names == 'all' else names).split():
    cmds = [('kin', [f'{folder}/{n}.exe'])] + [(f'blood{i}', [b, n]) for i, b in enumerate(blood)]
    t = {l: [] for l, _ in cmds}
    for r in range(rounds):
        for l, c in (cmds if r % 2 == 0 else cmds[::-1]):
            t[l].append(float(subprocess.run(c, capture_output=True, text=True, check=True).stdout.split()[-1]))
    print(n, *(f'{l} {min(v):.1f}/{statistics.median(v):.1f}' for l, v in t.items()), flush=True)
