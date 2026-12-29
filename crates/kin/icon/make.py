"""Draws logo.kin and packs the pictures into kinetica.ico and script.ico. Run it here after changing the logo."""
import os, struct, subprocess, sys, zlib

os.chdir(os.path.dirname(os.path.abspath(__file__)))
for file, more in (("kinetica.ico", []), ("script.ico", ["script"])):
    subprocess.run([sys.argv[1] if len(sys.argv) > 1 else "kin", "run", "logo.kin", *more], check=True)
    pics = []
    for size in (16, 20, 24, 32, 48, 64, 256):
        name = f"logo{size}.png"
        b = open(name, "rb").read()
        os.remove(name)
        # Kinetica stores pictures without compression; compress them here.
        out, at = b[:8], 8
        while at < len(b):
            n = struct.unpack(">I", b[at:at + 4])[0]
            kind, data = b[at + 4:at + 8], b[at + 8:at + 8 + n]
            if kind == b"IDAT":
                data = zlib.compress(zlib.decompress(data), 9)
            out += struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
            at += 12 + n
        pics.append((size, out))
    head, body, at = struct.pack("<HHH", 0, 1, len(pics)), b"", 6 + 16 * len(pics)
    for size, p in pics:
        head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(p), at)
        body += p
        at += len(p)
    open(file, "wb").write(head + body)
