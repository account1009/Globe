#!/usr/bin/env python3
"""Generate the IPC headers the bridge needs, using Ladybird's own generator.

usage: gen-ipc.py <ladybird source dir> <output dir>
"""
import re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

src, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
gen = src / "Meta/Generators/generate_ipc_definitions.py"
jobs = {}
for cml in [*src.glob("Libraries/*/CMakeLists.txt"), *src.glob("Services/*/CMakeLists.txt")]:
    rel = cml.parent.relative_to(src)
    for m in re.finditer(r"^\s*compile_ipc\((\S+)\s+([^\s)]+)", cml.read_text(), re.M):
        s = m[1].replace("${LADYBIRD_SOURCE_DIR}", str(src))
        o = m[2].replace("${CMAKE_BINARY_DIR}", str(out))
        s = (cml.parent / s).resolve()
        o = Path(o) if o.startswith("/") else (out / rel / o)
        jobs[Path(str(o.resolve()))] = (s, rel)

def run(item):
    o, (s, rel) = item
    o.parent.mkdir(parents=True, exist_ok=True)
    cmd = [sys.executable, str(gen), "--input", str(s), "--output", str(o),
           "--implementation", str(o.with_suffix(".cpp")), "--header-name", o.name]
    if rel.parts[0] == "Libraries":
        cmd += ["--library", rel.parts[1], "--export-macro="]
    r = subprocess.run(cmd, capture_output=True, text=True, cwd=out)
    return o, r

bad = 0
with ThreadPoolExecutor(6) as ex:
    for o, r in ex.map(run, jobs.items()):
        if r.returncode:
            bad += 1
            print("FAILED", o, r.stderr[-600:], file=sys.stderr)
print(f"{len(jobs)} IPC files, {bad} failed")
sys.exit(bool(bad))
