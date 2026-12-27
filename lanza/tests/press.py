#!/usr/bin/env python3
"""Presses keys on the X server of DISPLAY by their code: `press.py 24 37+25` is q, then Ctrl+W.

xdotool cannot be used where a layout matters: before each key it goes back to the first one.
"""
import os
import socket
import struct
import sys
import time

s = socket.socket(socket.AF_UNIX)
s.connect("/tmp/.X11-unix/X" + os.environ["DISPLAY"].lstrip(":").split(".")[0])


def read(n):
    b = b""
    while len(b) < n:
        d = s.recv(n - len(b))
        if not d:
            sys.exit("press.py: the server hung up")
        b += d
    return b


s.sendall(struct.pack("=BxHHHHxx", ord("l" if sys.byteorder == "little" else "B"), 11, 0, 0, 0))
ok, length = struct.unpack("=B5xH", read(8))
read(length * 4)
if ok != 1:
    sys.exit("press.py: refused by the server")
s.sendall(struct.pack("=BxHHxx5s3x", 98, 4, 5, b"XTEST"))
xtest = read(32)[9]
for keys in sys.argv[1:]:
    codes = [int(k) for k in keys.split("+")]
    for kind, code in [(2, c) for c in codes] + [(3, c) for c in reversed(codes)]:
        s.sendall(struct.pack("=BBHBB30x", xtest, 2, 9, kind, code))
    time.sleep(0.02)
# An answer to anything: by then the server has seen all that went before.
s.sendall(struct.pack("=BxH", 43, 1))
read(32)
