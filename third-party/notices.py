"""Generate offline license notices from packages used by Cargo.lock."""
from pathlib import Path
import json
import subprocess

root = Path(__file__).resolve().parents[1]
dependencies = {}
for target in ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnu"]:
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1",
         "--filter-platform", target], cwd=root
    )
    for crate in json.loads(metadata)["packages"]:
        if crate["source"]:
            dependencies[(crate["name"], crate["version"])] = crate
texts = {}
with (root / "third-party" / "Rust-notices.txt").open("w", encoding="utf-8") as out:
    for (name, version), crate in sorted(dependencies.items()):
        title = f"{name} {version}"
        location = Path(crate["manifest_path"]).parent
        print(title, crate["license"] or "", file=out)
        print(crate.get("repository") or f"https://crates.io/crates/{name}/{version}",file=out)
        print(", ".join(crate["authors"]), file=out)
        found = []
        for f in sorted(location.iterdir()):
            if (f.is_file() and f.name.lower().startswith(("license", "licence", "copyright", "notice", "copying"))
                    and f.stat().st_size < 500000):
                data = f.read_text(encoding="utf-8", errors="replace").strip()
                if not data:
                    continue
                section = texts.setdefault(data,len(texts)+1)
                found.append(f"{f.name} [{section}]")
        print(", ".join(found) + "\n", file=out)
    for data, number in texts.items():
        print(f"\n[{number}]\n{data}\n",file=out)
