#!/usr/bin/env python3
"""Generate the non-IPC headers that Ladybird's build would normally produce.

usage: gen-headers.py <ladybird source dir> <output dir> <version>
"""
import re, subprocess, sys
from pathlib import Path

src, out, version = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), sys.argv[3]
libs = out / "Libraries"

def put(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists() or path.read_text() != text:
        path.write_text(text)

# Export macros: consumers of the shared libraries need nothing but default visibility.
names = {}
for cml in src.glob("Libraries/*/CMakeLists.txt"):
    t = cml.read_text()
    for m in re.finditer(r"ladybird_(?:generate_export_header|lib)\((\w+)\s+(\w+)", t):
        names.setdefault(cml.parent.name, m[2].upper() + "_API")
names["LibGC"], names["LibJS"] = "GC_API", "JS_API"
for lib, macro in names.items():
    base = macro[:-4]
    put(libs / lib / "Export.h", f"#pragma once\n#define {macro} __attribute__((visibility(\"default\")))\n"
        f"#define {base}_NO_EXPORT __attribute__((visibility(\"hidden\")))\n")

def configure(template, dest, values):
    t = template.read_text()
    t = re.sub(r"#(\s*)cmakedefine01 (\w+)", r"#\1define \2 0", t)
    t = re.sub(r"#(\s*)cmakedefine (\w+).*", r"/* #undef \2 */", t)
    t = re.sub(r"@(\w+)@", lambda m: values.get(m[1], ""), t)
    put(dest, t)

configure(src / "AK/Debug.h.in", out / "AK/Debug.h", {})
configure(src / "AK/Backtrace.h.in", out / "AK/Backtrace.h", {})
configure(src / "Libraries/LibCore/BrowserVersion.h.in", libs / "LibCore/BrowserVersion.h", {
    "LADYBIRD_BROWSER_NAME": "Ladybird", "LADYBIRD_BROWSER_VERSION": version, "CMAKE_BUILD_TYPE": "Release",
    "browser_product_name": "Ladybird", "browser_release_stage": "",
    "browser_is_release_build": "1", "browser_is_final_release": "1"})

gen, web = src / "Meta/Generators", src / "Libraries/LibWeb"
def run(script, *args):
    subprocess.run([sys.executable, str(gen / script), *map(str, args)], check=True, cwd=out)

css = libs / "LibWebCommon/CSS"
css.mkdir(parents=True, exist_ok=True)
(libs / "LibWeb/CSS").mkdir(parents=True, exist_ok=True)
run("generate_libweb_css_pseudo_element.py", "--enum-only", "-h", css / "PseudoElement.h", "-j", web / "CSS/PseudoElements.json")
idl = libs / "LibWeb/CSS/GeneratedCSSNumericFactoryMethods.idl"
run("generate_libweb_css_numeric_factory_methods.py", "-i", idl, "-j", web / "CSS/Units.json")

files = []
for m in re.finditer(r"^\s*libweb_js_bindings\((\S+?)\)", (web / "idl_files.cmake").read_text(), re.M):
    p = web / (m[1] + ".idl")
    files.append(p if p.exists() else libs / "LibWeb" / (m[1] + ".idl"))
(libs / "LibWeb/Bindings").mkdir(parents=True, exist_ok=True)
(libs / "LibWebCommon/Bindings").mkdir(parents=True, exist_ok=True)
run("generate_libweb_bindings.py", "-o", libs / "LibWeb/Bindings", "--common-output-path", libs / "LibWebCommon/Bindings", *dict.fromkeys(files))
print(f"{len(names)} export headers, {len(files)} IDL files")
