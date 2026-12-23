#!/usr/bin/env python3
"""Writes target/THIRD-PARTY-NOTICES.txt: every crate linked into the plugin, with its licence texts.

The installers ship it, because those licences ask for their text to travel with the binary.
"""
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-gnu")
LICENCE_FILES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE")


def run(*command):
    return subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, encoding="utf-8", check=True).stdout


metadata = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked"))
linked = set()
for target in TARGETS:
    tree = run("cargo", "tree", "-e", "normal", "--prefix", "none", "--no-dedupe", "-f", "{p}", "--locked", "--target", target)
    linked |= {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}

crates, texts, bare = [], {}, []  # texts: each distinct licence text once, with the crates that ship it
for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
    if package["id"] in metadata["workspace_members"] or (package["name"], "v" + package["version"]) not in linked:
        continue
    label = f"{package['name']} {package['version']}"
    crates.append(f"{label} | {package['license'] or 'see its licence file'} | {package['repository'] or 'crates.io'}")
    folder = Path(package["manifest_path"]).parent
    files = [p for p in sorted(folder.iterdir()) if p.is_file() and p.name.upper().startswith(LICENCE_FILES)]
    for file in files:
        texts.setdefault(file.read_text(encoding="utf-8", errors="replace").strip(), []).append(label)
    if not files:
        bare.append(label)
assert len(crates) > 20, f"only {len(crates)} crates found; the cargo output must have changed"

lines = ["TipGG for OBS Studio includes the following open-source software.", "", *crates, ""]
for text, users in texts.items():
    lines += ["-" * 78, "Used by: " + ", ".join(users), "", text, ""]
if bare:
    lines += ["-" * 78, "These ship no licence file; the standard text of the licence named above applies:", ", ".join(bare), ""]
out = ROOT / "target" / "THIRD-PARTY-NOTICES.txt"
out.parent.mkdir(exist_ok=True)
out.write_text("\n".join(lines), encoding="utf-8")
print(f"{len(crates)} crates, {len(texts)} licence texts, {len(bare)} without a file -> {out.relative_to(ROOT)}")
