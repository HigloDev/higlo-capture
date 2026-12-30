
"""Collect the actual locked packages' copyright and licensing notices."""
from collections import defaultdict
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def collect():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=ROOT
    ))
    packages = sorted((p for p in metadata["packages"] if p["source"]),
                      key=lambda p: (p["name"], p["version"]))
    groups = defaultdict(list)
    for p in packages:
        base = Path(p["manifest_path"]).parent
        files = sorted(path for path in base.iterdir() if path.is_file()
                       and path.name.lower().startswith(("license", "copying", "notice")))
        if not files or not p["license"]:
            raise RuntimeError(f"Review missing notices for {p['name']}")
        label = f"{p['name']} {p['version']} | {p['license']}"
        for path in files:
            groups[path.read_text("utf-8-sig").strip()].append(f"{label} | {path.name}")
        if p["name"] == "jpeg-encoder":
            # The IJG terms live in the source header, not a top-level LICENSE file.
            header = (base / "src/fdct.rs").read_text("utf8")
            end = header.index(" * This file contains a slower")
            if "Independent JPEG Group" not in header[:end]:
                raise RuntimeError("Review jpeg-encoder IJG attribution")
            groups[header[:end].rstrip() + "\n */"].append(label + " | IJG")
            avx = (base / "src/avx2/fdct.rs").read_text("utf8")
            groups[avx[:avx.index("*/")+2]].append(label + " | AVX2 credits")
    for label, file in [
        ("Lucide 0.577.0 & Feather | ISC + MIT | toolbar icons", "LUCIDE-LICENSE.txt"),
        ("python-qrcode 8.2 | generated test matrix only", "QR-LICENSE.txt"),
    ]:
        groups[(ROOT / "design/assets" / file).read_text("utf8").strip()].append(label)

    sections = [
        "Higlo Capture | Third-party notices\n"
        "This software is based in part on the work of the Independent JPEG Group.\n"
        f"{len(packages)} locked Cargo packages, including build dependencies.\n"
        "Identical license texts are grouped. Third-party terms apply to the "
        "respective components, not to the project as a whole."
    ]
    for body, covered in groups.items():
        sections.append("="*72 + "\n" + "\n".join(covered) + "\n\n" + body)
    return "\n".join(line.rstrip() for line in "\n\n".join(sections).splitlines()) + "\n"


if __name__ == "__main__":
    path = ROOT / "THIRD_PARTY_NOTICES.txt"
    path.write_text(collect(), encoding="utf8", newline="\n")
    print(path.name, path.stat().st_size, "bytes")
