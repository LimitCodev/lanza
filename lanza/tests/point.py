#!/usr/bin/env python3
"""A pointer for the Wayland tests, by zwlr_virtual_pointer_v1: wlrctl unplugs its own after each move, and the click is lost.
Usage: point.py X Y WIDTH HEIGHT click|wheel   X,Y in a screen of WIDTH x HEIGHT."""
import os, socket, struct, sys, time

s = socket.socket(socket.AF_UNIX)
s.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ["WAYLAND_DISPLAY"]))


def send(obj, op, *args):
    body = b""
    for a in args:
        if isinstance(a, str):
            b = a.encode() + b"\0"
            body += struct.pack("=I", len(b)) + b + b"\0" * (-len(b) % 4)
        else:
            body += struct.pack("=i" if a < 0 else "=I", a)
    s.sendall(struct.pack("=IHH", obj, op, 8 + len(body)) + body)


def now():
    return int(time.monotonic() * 1000) & 0xFFFFFFFF


x, y, w, h = map(int, sys.argv[1:5])
send(1, 1, 2)  # The registry, 2, and a sync, 3.
send(1, 0, 3)
name, data = None, b""
while name is None or len(data) >= 8:
    if len(data) < 8:
        data += s.recv(65536)
    obj, op, size = struct.unpack_from("=IHH", data)
    while len(data) < size:
        data += s.recv(65536)
    if obj == 3:
        break
    if obj == 2 and data[16:].startswith(b"zwlr_virtual_pointer_manager_v1\0"):
        name = struct.unpack_from("=I", data, 8)[0]
    data = data[size:]
send(2, 0, name, "zwlr_virtual_pointer_manager_v1", 1, 4)
send(4, 0, 0, 5)
for _ in range(2):
    # Once to be there, and once more when lanza has asked for the pointer that it then learned of.
    send(5, 1, now(), x, y, w, h)
    send(5, 4)
    time.sleep(0.15)
if sys.argv[5] == "click":
    for state in (1, 0):
        send(5, 2, now(), 0x110, state)
        send(5, 4)
else:
    send(5, 3, now(), 0, 15 * 256)
    send(5, 4)
time.sleep(0.15)
