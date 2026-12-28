#!/usr/bin/env python3
"""Write the licence notices of a .NET application that ships its dependencies.

The command line tool contains the NuGet packages it was built on and, in the
self-contained bundles, the .NET runtime. Both are named in its `.deps.json`.
This script lists them with their licence texts, after the notices of the native
engine (written by third_party_notices.py).

Usage:
  dotnet_notices.py --deps APP.deps.json --native THIRD-PARTY-NOTICES --output FILE

Read from the restored packages: their licence expression, their own licence and
notice files, their copyright. A package that brings no licence text gets the
standard one, from the Rust toolchain. The run fails, and nothing is written, when
a package's licence is not one of ACCEPTED or is not given as an expression.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ACCEPTED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "0BSD", "ISC"}
OWN_TEXT = re.compile(r"^(licen[sc]e|third-?party|notice|copying)", re.I)
RULE = "-" * 72


def package_folder(library: str) -> Path:
    name, version = library.split("/")
    root = Path(os.environ.get("NUGET_PACKAGES") or Path.home() / ".nuget" / "packages")
    return root / name.lower().removeprefix("runtimepack.") / version.lower()


def spec(folder: Path) -> dict:
    """The nuspec's metadata by element name, whatever its namespace."""
    files = list(folder.glob("*.nuspec"))
    if not files:
        sys.exit(f"{folder} holds no restored package")
    root = ET.parse(files[0]).getroot()
    metadata = next(e for e in root if e.tag.endswith("metadata"))
    return {e.tag.rpartition("}")[2]: e for e in metadata}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--deps", type=Path, required=True)
    ap.add_argument("--native", type=Path, required=True)
    ap.add_argument("--output", type=Path, required=True)
    args = ap.parse_args()

    sysroot = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True, check=True)
    standard = Path(sysroot.stdout.strip()) / "share" / "doc" / "rust" / "licenses"
    libraries = json.loads(args.deps.read_text(encoding="utf-8"))["libraries"]
    listed, texts, problems = [], {}, []
    for library, about in sorted(libraries.items()):
        if about["type"] == "project":
            continue
        folder = package_folder(library)
        meta = spec(folder)
        name = library.removeprefix("runtimepack.").replace("/", " ")
        given = meta.get("license")
        licence = given.text.strip() if given is not None and given.get("type") == "expression" else ""
        if licence not in ACCEPTED:
            problems.append(f"{name}: licence `{licence or 'not given as an expression'}` is not among the accepted ones")
            continue
        holder = next(meta[k].text.strip() for k in ("copyright", "authors") if k in meta and meta[k].text)
        listed.append(f"  {name} ({licence})\n    {holder}")
        if "repository" in meta and meta["repository"].get("url"):
            listed.append(f"    {meta['repository'].get('url')}")
        own = sorted(f for f in folder.iterdir() if f.is_file() and OWN_TEXT.match(f.name))
        for f in own:
            texts.setdefault(f.read_text(encoding="utf-8-sig").strip(), []).append(f"{name} ({f.name})")
        if not any(f.name.lower().startswith("licen") for f in own):
            text = (standard / f"{licence}.txt").read_text(encoding="utf-8").strip()
            texts.setdefault(text, []).append(f"{name} (standard text of {licence})")
    if not listed:
        problems.append(f"{args.deps} names no package")
    if problems:
        sys.exit("notices not written:\n  " + "\n  ".join(problems))

    out = [args.native.read_text(encoding="utf-8").rstrip(), "", RULE,
           ".NET COMPONENTS", "",
           "The application also contains the packages below; their licence texts follow.", "", *listed]
    for text, users in sorted(texts.items(), key=lambda t: t[1]):
        out += ["", RULE, "Applies to:", *(f"  {u}" for u in users), "", text]
    args.output.write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(f"{args.output}: {sum(not l.startswith('    http') for l in listed)} .NET packages, {len(texts)} texts")
    return 0


if __name__ == "__main__":
    sys.exit(main())
