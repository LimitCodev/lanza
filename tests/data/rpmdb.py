#!/usr/bin/env python3
"""Writes rpmdb.sqlite and its log, the rpm database src/pkg/tests/rpm.rs reads: SQLite's own writing, so the reader is not
tested against itself. Small pages make a few packages fill what thousands do in a real one: inner pages, and headers that
go on in other pages. The log holds one committed change, and one that is not. And rpmaudit.sqlite, for
src/audit/tests/rpm.rs: packages with all that rpm records of a file.
Usage: tests/data/rpmdb.py [directory]"""
import hashlib, os, shutil, sqlite3, struct, sys, tempfile

out = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.abspath(__file__))


def header(name, version, release, files, epoch=None, whole=False):
    """An rpm header: counts, entries of (tag, type, offset, count), data."""
    dirs = sorted({f.rpartition("/")[0] + "/" for f in files})
    text = lambda v: b"".join(s.encode() + b"\0" for s in v)
    numbers = lambda v: b"".join(struct.pack(">I", n) for n in v)
    tags = [(1000, 6, 1, text([name])), (1001, 6, 1, text([version])), (1002, 6, 1, text([release]))]
    if epoch is not None:
        tags.append((1003, 4, 1, numbers([epoch])))
    if files:
        tags.append((1116, 4, len(files), numbers(dirs.index(f.rpartition("/")[0] + "/") for f in files)))
        tags.append((1117, 8, len(files), text(f.rpartition("/")[2] for f in files)))
        tags.append((1118, 8, len(dirs), text(dirs)))
    if whole:
        n = len(files)
        one = lambda tag, v: tags.append((tag, 4, n, numbers([v] * n)))
        one(1028, 4)
        tags.append((1029, 1, n, b"\0" * n))
        tags.append((1030, 3, n, struct.pack(">H", 0o100644) * n))
        tags.append((1035, 8, n, text([hashlib.sha256(b"text").hexdigest()] * n)))
        tags.append((1036, 8, n, text([""] * n)))
        one(1037, 0)
        one(1045, 0xffffffff)
        tags.append((5011, 4, 1, numbers([8])))
    index = data = b""
    for tag, kind, count, value in tags:
        data += b"\0" * (-len(data) % 4 if kind == 4 else 0)
        index += struct.pack(">IIII", tag, kind, len(data), count)
        data += value
    return struct.pack(">II", len(tags), len(data)) + index + data


with tempfile.TemporaryDirectory() as tmp:
    path = os.path.join(tmp, "rpmdb.sqlite")
    db = sqlite3.connect(path, isolation_level=None)
    db.execute("PRAGMA page_size=512")
    db.execute("PRAGMA journal_mode=WAL")
    db.execute("PRAGMA wal_autocheckpoint=0")
    db.execute("CREATE TABLE 'Packages' (hnum INTEGER PRIMARY KEY AUTOINCREMENT, blob BLOB NOT NULL)")
    add = lambda *a, **k: db.execute("INSERT INTO Packages (blob) VALUES (?)", (header(*a, **k),))
    add("bash", "5.3", "2.fc45", ["/usr/bin/bash", "/usr/bin/sh", "/usr/share/doc/bash/README"])
    add("vim", "9.2", "1.fc45", ["/usr/bin/vim"], epoch=2)
    add("tzdata", "2026e", "1.fc45", [])
    add("big", "1", "1", [f"/usr/share/big/{i:04}" for i in range(400)] + ["/usr/bin/big"])
    for i in range(60):
        add(f"p{i}", "1", str(i), [f"/usr/bin/p{i}"])
    db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    shutil.copy(path, os.path.join(out, "rpmdb.sqlite"))
    db.execute("UPDATE Packages SET blob=? WHERE hnum=2", (header("vim", "9.3", "1.fc45", ["/usr/bin/vim"], epoch=2),))
    # Not committed, and pushed out to the log by a cache of one page.
    db.execute("PRAGMA cache_size=1")
    db.execute("BEGIN")
    db.execute("DELETE FROM Packages WHERE hnum > 1")
    add("half", "1", "1", [f"/usr/bin/half{i}" for i in range(300)])
    shutil.copy(path + "-wal", os.path.join(out, "rpmdb.sqlite-wal"))
    db.execute("ROLLBACK")
    db.close()
    db = sqlite3.connect(os.path.join(out, "rpmaudit.sqlite"), isolation_level=None)
    db.execute("PRAGMA page_size=512")
    db.execute("CREATE TABLE 'Packages' (hnum INTEGER PRIMARY KEY AUTOINCREMENT, blob BLOB NOT NULL)")
    for i in range(12):
        # Of 1 to 12 files: the last is the heaviest.
        add(f"p{i:02}", "1", str(i), [f"/usr/bin/p{i:02}.{n}" for n in range(i + 1)], whole=True)
    db.close()
