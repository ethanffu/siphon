"""Collect license texts from the locked, local Rust dependency sources."""
import json
from pathlib import Path
import subprocess

metadata = subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version=1",
    "--filter-platform", "x86_64-unknown-linux-gnu",
])
for package in json.loads(metadata)["packages"]:
    if package["source"] is None:
        continue
    root = Path(package["manifest_path"]).parent
    files = [p for p in sorted(root.iterdir()) if p.is_file()
             and p.name.startswith(("LICEN", "COPYING", "NOTICE"))]
    if not files:
        raise SystemExit(f"No license found for {root.name}")
    print(root.name, package["license"])
    for path in files:
        print(path.name, path.read_text(), sep="\n")
