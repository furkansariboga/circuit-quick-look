#!/usr/bin/env python3
"""Writes third_party/NOTICES.md from the license files of what is linked in:
the Rust standard library with its parts.

Needs Rust with its documentation (component rust-docs) and, for the parts, downloaded crates.
"""
import html
import json
import re
import subprocess
import tarfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
# What the standard library uses on macOS, mostly to describe a panic. Its own
# list of notices leaves some out; their crates are read from cargo's cache.
# To find the versions: strings on the libraries in the Rust toolchain.
STANDARD_PARTS = {"addr2line": "0.27.1", "adler2": "2.0.1", "cfg-if": "1.0.4", "gimli": "0.34.0", "hashbrown": "0.17.1", "libc": "0.2.189",
                  "memchr": "2.8.3", "miniz_oxide": "0.9.1", "object": "0.39.1", "rustc-demangle": "0.1.28"}


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True, cwd=root / "core").stdout


def block(text):
    return "```text\n" + "\n".join(line.rstrip() for line in text.strip().splitlines()) + "\n```\n"


out = ["# Third-party software\n",
       "Circuit Quick Look itself is under the MIT License; see `LICENSE`. The app also",
       "contains the software below. `scripts/make-notices.py` writes this file.\n",
       "The names of other programs are only used to say which files the app can read. They",
       "belong to their owners, who have no part in this project.\n"]
packages = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked"))["packages"]
assert len(packages) == 1, "this script does not know the licenses of crates"
out.append("No Rust crates are used, only the standard library.\n")

documents = Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust"
version = run("rustc", "--version").split()[1]
page = (documents / "COPYRIGHT-library.html").read_text()
page = html.unescape(re.sub(r"<[^>]+>", "", re.sub(r"<(h\d|p|li|br|pre)[^>]*>", "\n", page)))
out += [f"## The Rust standard library {version}\n",
        "Copyright: The Rust Project Developers (see <https://thanks.rust-lang.org>). License:",
        "Apache-2.0 OR MIT. The Unicode tables in it are Copyright 1991-2024 Unicode, Inc., under",
        "the license Unicode-3.0. `compiler_builtins` in it has parts of LLVM, Copyright 2003-2019",
        "University of Illinois at Urbana-Champaign, under Apache-2.0 WITH LLVM-exception.",
        "Source: <https://github.com/rust-lang/rust>\n"]
for name in ("MIT", "Unicode-3.0", "Apache-2.0", "LLVM-exception"):
    out += [f"`{name}`:\n", block((documents / f"licenses/{name}.txt").read_text())]
parts = re.split(r"📦\s*", page)[1:]
for name, number in STANDARD_PARTS.items():
    found = [p for p in parts if p.startswith(f"{name}-{number}\n")]
    texts = []
    if found:
        license_line = re.search(r"License:\s*(.+)", found[0])[1].strip()
        notices = "\n" + found[0].split("Notices:", 1)[1]
        pieces = re.split(r"\n\s*((?:LICENSE|COPYING|COPYRIGHT|NOTICE|UNLICENSE)[\w.\-/]*)\s*\n", notices, flags=re.I)
        texts = list(zip(pieces[1::2], pieces[2::2]))
    else:
        crate = next((Path.home() / ".cargo/registry/cache").glob(f"*/{name}-{number}.crate"))
        with tarfile.open(crate) as archive:
            def read(member):
                return archive.extractfile(member).read().decode()
            license_line = re.search(r'^license = "(.+)"', read(f"{name}-{number}/Cargo.toml"), re.M)[1]
            texts = [(m.name.split("/")[1], read(m)) for m in archive.getmembers()
                     if m.name.count("/") == 1 and m.name.split("/")[1].upper().startswith(("LICENSE", "COPYING", "NOTICE"))]
    out += [f"### {name} {number}, a part of the standard library\n", f"License: {license_line}\n"]
    # The Apache license is above, so its copies are left out.
    chosen = [(file, text) for file, text in texts if "APACHE" not in file.upper() and text.strip()]
    assert chosen, name
    for file, text in chosen:
        out += [f"`{file}`:\n", block(text)]
(root / "third_party/NOTICES.md").write_text("\n".join(out))
