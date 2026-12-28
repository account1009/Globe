#!/usr/bin/env python3
"""Copies the libraries that a staged Globe needs next to it, and has them all run on systems with an older glibc.

usage: bundle-libs.py <staged folder> <folder of the runtime's libraries> <patchelf>

The runtime and the engine are built with a new glibc, but use little of what is new in it:
- Mathematical functions that got another version in 2.43 and 2.44, since they no longer set errno. The oldest version,
  2.2.5 or 2.17 on ARM, is in every glibc, so the libraries are changed to ask for that.
- free_sized and free_aligned_sized. Asked for in the same old version, which glibc does not have them in, they are taken
  from libglobe-compat.so.
Anything else that is newer than OLDEST ends this with an error.
"""
import os, re, shutil, struct, subprocess, sys
from pathlib import Path

OLDEST = (2, 39)
COMPAT = "libglobe-compat.so"
IN_COMPAT = {"free_sized", "free_aligned_sized"}
OLD_MATH = set("acosf acoshf asinf atan2f atanhf cosh coshf log10f remainder sinh sinhf sqrtf".split())
GLIBC = {"libc.so.6", "libm.so.6", "libdl.so.2", "libpthread.so.0", "librt.so.1", "ld-linux-x86-64.so.2", "ld-linux-aarch64.so.1",
         "libresolv.so.2", "libutil.so.1", "libmvec.so.1"}
# These have to fit the graphics drivers, which are the system's.
FROM_SYSTEM = {"libGL.so.1", "libEGL.so.1", "libGLX.so.0", "libGLdispatch.so.0", "libdrm.so.2", "libstdc++.so.6", "libgcc_s.so.1",
               "libX11.so.6", "libX11-xcb.so.1", "libxcb.so.1"}

usr, runtime, patchelf = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
lib = usr / "lib"

def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout

def is_elf(path):
    with open(path, "rb") as file:
        return file.read(4) == b"\x7fELF"

def needed(path):
    return re.findall(r"NEEDED\s+(\S+)", run("objdump", "-p", str(path)))

def version_of(name):
    match = re.fullmatch(r"GLIBC_(\d+)\.(\d+)(?:\.\d+)?", name)
    return (int(match[1]), int(match[2])) if match else (0, 0)

def lower_versions(path):
    """Changes the entries of the version table that are too new."""
    new = {}
    for line in run("objdump", "-T", str(path)).splitlines():
        match = re.search(r"\*UND\*.*\((GLIBC_[\d.]+)\)\s+(\S+)$", line)
        if match and version_of(match[1]) > OLDEST:
            new.setdefault(match[1], set()).add(match[2])
    if not new:
        return
    unknown = set().union(*new.values()) - OLD_MATH - IN_COMPAT
    if unknown:
        sys.exit(f"{path.name} needs a newer glibc for: {', '.join(sorted(unknown))}")

    data = bytearray(path.read_bytes())
    sections_at, = struct.unpack_from("<Q", data, 40)
    size, count = struct.unpack_from("<HH", data, 58)
    sections = [struct.unpack_from("<IIQQQQIIQQ", data, sections_at + i * size) for i in range(count)]
    table = next(s for s in sections if s[1] == 0x6FFFFFFE)  # SHT_GNU_verneed
    strings = sections[table[6]]
    text = lambda at: bytes(data[strings[4] + at:data.index(0, strings[4] + at)]).decode()
    old = b"GLIBC_2.17" if struct.unpack_from("<H", data, 18)[0] == 183 else b"GLIBC_2.2.5"  # EM_AARCH64
    old_at = data.index(b"\0" + old + b"\0", strings[4], strings[4] + strings[5]) + 1 - strings[4]
    old_hash = 0
    for byte in old:
        old_hash = (old_hash << 4) + byte
        old_hash = (old_hash ^ ((old_hash & 0xF0000000) >> 24)) & 0x0FFFFFFF
    at = table[4]
    while True:
        _, entries, _, first, following = struct.unpack_from("<HHIII", data, at)
        entry = at + first
        for _ in range(entries):
            _, _, _, name, step = struct.unpack_from("<IHHII", data, entry)
            if version_of(text(name)) > OLDEST:
                struct.pack_into("<I", data, entry, old_hash)
                struct.pack_into("<I", data, entry + 8, old_at)
            entry += step
        if not following:
            break
        at += following
    path.write_bytes(data)

def programs():
    return [p for folder in ("bin", "libexec", "lib") for p in (usr / folder).iterdir() if p.is_file() and not p.is_symlink() and is_elf(p)]

# libpulse has a part of its own in a folder.
extra = {"libpulsecommon-17.0.so": runtime / "pulseaudio/libpulsecommon-17.0.so"}
todo, copied = programs(), 0
while todo:
    for name in needed(todo.pop()):
        if name in GLIBC | FROM_SYSTEM or (lib / name).exists():
            continue
        source = extra.get(name, runtime / name)
        if not source.exists():
            sys.exit(f"{name} is not in the runtime")
        shutil.copyfile(source, lib / name)
        os.chmod(lib / name, 0o755)
        todo.append(lib / name)
        copied += 1

lowered = 0
for path in programs():
    path.chmod(path.stat().st_mode | 0o200)
    if path.parent == lib:
        run(patchelf, "--set-rpath", "$ORIGIN", str(path))
    if path.name != COMPAT and any(name in IN_COMPAT for name in run("objdump", "-T", str(path)).split()):
        run(patchelf, "--add-needed", COMPAT, str(path))
    before = path.read_bytes()
    lower_versions(path)
    lowered += before != path.read_bytes()
print(f"copied {copied} libraries, changed what {lowered} files need of glibc")
