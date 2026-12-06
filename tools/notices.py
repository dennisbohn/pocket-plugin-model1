#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Write dist/THIRD_PARTY_NOTICES.txt: the licences of the Rust crates that are compiled into plugin.wasm.

    python tools/notices.py

Follows the normal dependencies of the wasm32-wasip1 build from this crate (cargo metadata). Procedural macros and
what only they use run at compile time and are not part of the binary, so they are left out. For every crate the
licence expression from its Cargo.toml and the text of its licence files (LICENSE*, COPYING*, NOTICE*) are written.
"""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = "wasm32-wasip1"


def main():
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET],
                                     cwd=ROOT, capture_output=True, text=True, check=True).stdout)
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]

    def is_macro(pid):
        return any("proc-macro" in t["kind"] for t in pkgs[pid]["targets"])

    seen, todo = set(), [root]
    while todo:
        pid = todo.pop()
        if pid in seen:
            continue
        seen.add(pid)
        for d in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]) and not is_macro(d["pkg"]):
                todo.append(d["pkg"])
    seen.discard(root)

    out = ["Third-party software in plugin.wasm",
           "",
           "plugin.wasm (Sega Model 1 ROMs) is licensed under the GNU General Public License, version 3 or later.",
           "It contains the following Rust crates, each under its own licence, reproduced below.",
           ""]
    for pid in sorted(seen, key=lambda i: (pkgs[i]["name"], pkgs[i]["version"])):
        p = pkgs[pid]
        out.append(f"  {p['name']} {p['version']}  ({p.get('license') or 'see licence file'})")
    for pid in sorted(seen, key=lambda i: (pkgs[i]["name"], pkgs[i]["version"])):
        p = pkgs[pid]
        folder = os.path.dirname(p["manifest_path"])
        files = sorted(f for f in os.listdir(folder)
                       if f.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE"))
                       and os.path.isfile(os.path.join(folder, f)))
        if p.get("license_file"):
            lf = os.path.normpath(os.path.join(folder, p["license_file"]))
            if os.path.isfile(lf) and os.path.basename(lf) not in files:
                files.append(os.path.relpath(lf, folder))
        out += ["", "=" * 100, f"{p['name']} {p['version']}", f"Licence: {p.get('license') or '(see below)'}",
                f"Source: {p.get('repository') or 'https://crates.io/crates/' + p['name']}", "=" * 100]
        if not files:
            print(f"warning: {p['name']} {p['version']} has no licence file", file=sys.stderr)
            out.append("(no licence file in the crate; licence as stated above)")
        for f in files:
            out += ["", f"--- {f} ---", "",
                    open(os.path.join(folder, f), encoding="utf-8", errors="replace").read().rstrip()]
    os.makedirs(os.path.join(ROOT, "dist"), exist_ok=True)
    path = os.path.join(ROOT, "dist", "THIRD_PARTY_NOTICES.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as o:
        o.write("\n".join(out) + "\n")
    print(f"{len(seen)} crates, {path}")


if __name__ == "__main__":
    main()
