#!/usr/bin/env python3
"""Makes the font of the screens in letters (spec: docs/specs/usb-install.md, R20b).

The console has 16 colours only with fonts of 256 signs, and the ones Debian brings lack some that Odiseus
draws with. This takes Terminus (SIL Open Font License) and adds them.
Usage: font.py <Uni2-Terminus16.psf.gz> <where to write it>
"""
import gzip
import struct
import sys

data = gzip.open(sys.argv[1]).read()
assert data[:2] == b"\x36\x04", "not a PSF1 font"
count, high = 512 if data[2] & 1 else 256, data[3]
table = data[4 + count * high:]
signs, place, series = {}, 0, False
for code in struct.unpack("<%dH" % (len(table) // 2), table):
    if code == 0xFFFF:
        place, series = place + 1, False
    elif code == 0xFFFE:
        series = True
    elif not series:
        signs[code] = data[4 + place * high:][:high]

half = high // 2
signs[0x2580] = b"\xff" * half + b"\0" * half  # ▀
signs[0x2584] = b"\0" * half + b"\xff" * half  # ▄
signs[0x25AA] = b"\0" * 6 + b"\x3c" * 4 + b"\0" * (high - 10)  # ▪

ours = [0xFFFD, *range(0x20, 0x7F), *range(0xA0, 0x100), 0x2580, 0x2584, 0x2588, 0x25A0, 0x25AA, 0x2026]
missing = [hex(c) for c in ours if c not in signs]
assert not missing and len(ours) <= 256, missing
rest = 256 - len(ours)
with open(sys.argv[2], "wb") as f:
    f.write(b"\x36\x04\x02" + bytes([high]))
    f.write(b"".join(signs[c] for c in ours) + bytes(high * rest))
    f.write(b"".join(struct.pack("<HH", c, 0xFFFF) for c in ours) + b"\xff\xff" * rest)
