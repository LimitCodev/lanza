#!/usr/bin/env python3
"""A small X client for the tests, on the server of DISPLAY:

press.py 24 37+25        presses keys by their code: q, then Ctrl+W. xdotool cannot be used where a layout matters: before each
                         key it goes back to the first one.
press.py window TITLE    is a window with no title but WM_NAME, and the only one that the root tells of. Until killed.
press.py own TEXT TEXT   has the primary selection and the clipboard, and gives those texts to whoever asks. Until killed.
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


def pad(b):
    return b + bytes(-len(b) % 4)


def atom(name):
    s.sendall(struct.pack("=BxHHxx", 16, 2 + len(pad(name)) // 4, len(name)) + pad(name))
    return struct.unpack("=I", read(32)[8:12])[0]


def prop(window, name, kind, size, value):
    """ChangeProperty, with `value` in units of `size` bits."""
    head = struct.pack("=BBHIIIB3xI", 18, 0, 6 + len(pad(value)) // 4, window, name, kind, size, len(value) * 8 // size)
    s.sendall(head + pad(value))


s.sendall(struct.pack("=BxHHHHxx", ord("l" if sys.byteorder == "little" else "B"), 11, 0, 0, 0))
ok, length = struct.unpack("=B5xH", read(8))
setup = read(length * 4)
if ok != 1:
    sys.exit("press.py: refused by the server")
# The first id that is this client's, and the root of the first screen, which comes after the vendor's name and the formats.
mine, vendor, formats = struct.unpack("=4xI8xH3xB", setup[:22])
root = struct.unpack("=I", setup[32 + len(pad(bytes(vendor))) + 8 * formats:][:4])[0]
STRING, WINDOW, WM_CLASS, WM_NAME = 31, 33, 67, 39

if sys.argv[1] == "window":
    s.sendall(struct.pack("=BBHIIhhHHHHII", 1, 0, 8, mine, root, 0, 0, 9, 9, 0, 0, 0, 0))
    prop(mine, WM_NAME, STRING, 8, os.fsencode(sys.argv[2]))
    prop(mine, WM_CLASS, STRING, 8, b"old\0Oldclass\0")
    prop(root, atom(b"_NET_CLIENT_LIST"), WINDOW, 32, struct.pack("=I", mine))
    # An answer: the server has seen it all.
    atom(b"STRING")
    print("ready", flush=True)
    time.sleep(60)
    sys.exit()

if sys.argv[1] == "own":
    s.sendall(struct.pack("=BBHIIhhHHHHII", 1, 0, 8, mine, root, 0, 0, 9, 9, 0, 0, 0, 0))
    has = dict(zip((1, atom(b"CLIPBOARD")), map(os.fsencode, sys.argv[2:])))
    for selection in has:
        s.sendall(struct.pack("=BxHIII", 22, 4, mine, selection, 0))
    utf8 = atom(b"UTF8_STRING")
    print("ready", flush=True)
    while True:
        event = read(32)
        if event[0] == 30:
            when, _, to, selection, target, name = struct.unpack("=6I", event[4:28])
            prop(to, name, utf8, 8, has[selection])
            answer = struct.pack("=BxH5I8x", 31, 0, when, to, selection, target, name)
            s.sendall(struct.pack("=BBHII", 25, 0, 11, to, 0) + answer)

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
