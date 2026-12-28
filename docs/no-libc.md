# Without std or a C library

On `x86_64` and `aarch64` the command `lsinstalled` is Rust and the kernel, with nothing in between: no std, no libc, no loader. Starting
those was the largest part of a query, and none of it was the answer. The file for `aarch64` of version 0.1.0
still has both. This page says how that is built and what keeps it honest;
the numbers are in [measurements.md](measurements.md).

## One source, built twice

Every module says `use crate::sys::...` where it would say `use std::...`. What `sys` is depends on who builds it:

| | `sys` is | for |
|---|---|---|
| the library | std, plus a few questions to the kernel through rustix (`src/sys/hosted.rs`) | `lanza`, and every unit test |
| the command on `x86_64` and `aarch64` | `src/sys/mod.rs`, with std's names and std's answers | agents and scripts |
| the command elsewhere, or with `LSINSTALLED_STD=1` | std again, on the C library | other machines, and the comparison below |

`build.rs` decides. There is one set of modules: nothing about packages, apps or `PATH` is written twice. For rustup's `musl` targets the
command is on std too: they bring start code of their own, which a package cannot leave out. Alpine's own Rust does not.

## The parts

| File | In place of |
|---|---|
| `sys/start.rs` | the C start code: puts the addresses of the binary right, as it is loaded at a random place, makes them read-only, and calls `main` |
| `sys/x86_64.rs`, `sys/aarch64.rs` | what each processor has of its own: how the kernel is called and by what numbers, flags and places in `struct stat` that differ, and the loops over long memory |
| `sys/call.rs` | the C functions around system calls, one safe function for each of the 24 that any mode uses |
| `sys/split.rs` | `std::thread::scope`: the work of `--audit` shared by the processors, and the seven calls that only this takes |
| `sys/heap.rs` | `malloc` |
| `sys/bytes.rs` | `memcpy`, `memmove`, `memset`, `memcmp` |
| `sys/{fs,meta,stat,dir,resolve,path,ffi,io,env,time,sync}.rs` | the module of std with that name, as far as it is used |

`HashMap` is a `BTreeMap` here. Making the package cache, the only place with thousands of keys, is no slower for it on a
desktop with 1300 packages. With 5000 packages and file lists of over a megabyte it takes 7 to 10 % longer than on std, once
after each upgrade.

## Many processors, one thread

`--audit` shares its work among up to eight processors, and the heap, the statics and all else here are written for one thread.
So the others are not threads but processes: `fork`, and a pipe for each to send back what it found. Each has a copy of
all there was until then, which costs nothing until it is written to, and needs no lock, no stack and no storage of its own.

- The parent works too. Whoever is free takes the next package, from a counter in memory that all of them see.
- What did not come back whole is done again by the parent: that no process or pipe can be made, or that one of them is killed, costs
  time and never a line of the answer.
- They end with the parent, however that ends: the kernel is told to kill them then (`PR_SET_PDEATHSIG`), and one that
  cannot have that does nothing.
- There are as many as the affinity mask and the control group allow: its time (`docker run --cpus`), and 32 MB of its memory
  (`--memory`) for each. With one, none is made.
- On std it is threads. `tests/audit.sh` holds both to the answer that one processor gives.

## What is kept from before

- The binary is still position independent, loaded at a random address, its relocated data read-only and its stack not
  executable: `tests/contract.sh` looks at the file and at the running process.
- File descriptors 0 to 2 are opened when closed, a broken pipe ends with 141, a bug ends with a message and 134.
- A call that a signal cuts short is made again; a directory that cannot be read ends its list, as in std.
- Files are asked about with `statx`, as std does: the older call tells of the empty place under a directory that is mounted
  only when used, and a cache stamped with that would stay when what is mounted changes.

## `unsafe`

Rust cannot check a system call, a start address or an allocator, so this layer has the `unsafe` that std and glibc had for
us: in fourteen files of `src/sys/`, each block with its `SAFETY` comment. The rest of the program, which reads what others
wrote (databases, `.desktop` files, scripts, ELF headers), has none but the call of the processor's own SHA-256
(`src/audit/digest/sha256.rs`).

## What keeps it right

- `src/sys/tests*` ask std and this layer the same: 4000 random paths, copies that overlap, every kind of link, file, error and
  path length, directories that go away, an allocator put through 60 000 random steps.
- `tests/twins.sh` builds the command both ways and compares every answer, error, exit code and cache, byte by byte: this machine's
  programs, and directories made to be awkward.
- `tests/contract.sh` cuts system calls short on purpose, makes every directory unreadable, takes the memory away and `statx` too,
  and looks for libraries and writable code.
- `tests/audit.sh` refuses the processes of an audit, kills them and kills who made them.
- All of these run on both processors, and `tests/arches.sh` asks the two builds about the same six images: what they say must be the same,
  byte by byte.

## What it costs

- A new system call, or a part of std not used so far, has to be written in `src/sys/` before a module can use it. The library and
  its tests build without it; the command does not, so it cannot be forgotten.
- Another architecture needs a file beside `sys/aarch64.rs` and its start code. Until then it gets the build on std.
- Memory freed is used again, not given back: making the package cache peaks at 10 MB instead of 7.
