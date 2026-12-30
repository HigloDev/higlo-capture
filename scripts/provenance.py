"""Prevent accidental reintroduction of code from the early screenshot prototype."""
import hashlib
import os
from pathlib import Path
import tomllib

# RustPin 87633b3183a6102e377c9082117f16768b0fcac8. See docs/来源与许可.md.
# The keys describe the upstream files. No original source is needed at build time.
PROTOTYPE = {
    "ocr/qr.rs": "8249b2a043e5dc160322a247ae8ac45d9d04daa8eebc25467aa25faa5120b42f",
    "core/color.rs": "2908d003e25f1f376270ba5fe461ea2dbb6809f7ef82684e66e12865f674b8a0",
    "core/error.rs": "847ec173ed8f9b929880eec16a4aba4d92540d72e3ae1d6412665cabe60bff1e",
    "core/frame.rs": "4cb5e680b6bc5494a757bde25ebfe02e59fdc575e30be68111fe01869f77da63",
    "core/geometry.rs": "5175d3f5189c526a876e95fd8cc3e58df01a96c81fdf4a61a95c96c2639fc93c",
    "core/lib.rs": "b82d1476375f9e809da5075a6c184f78cf0254569b1ab087f1ddc74d1acd1baf",
    "stitch/lib.rs": "4e95b6711accc93808d80927053fd6e20a6f2f880b539ccbd2b719603dc908ce",
}


def check(root: Path) -> None:
    blocked = []
    packages = tomllib.loads((root / "Cargo.lock").read_text("utf8"))["package"]
    for entry in packages:
        name = entry["name"].lower().replace("_", "-")
        if name == "rustpin" or name.startswith("rustpin-"):
            blocked.append(f"Cargo.lock ({name})")

    # A match is a reason for review, not a determination of authorship.
    for base, folders, files in os.walk(root):
        if Path(base) == root:
            folders[:] = [d for d in folders if d not in {".git", "target", "dist", ".research"}]
        for name in files:
            if not name.lower().endswith(".rs"):
                continue
            path = Path(base, name)
            source = path.read_bytes().removeprefix(b"\xef\xbb\xbf")
            normalized = b"".join(source.split())
            value = hashlib.sha256(normalized).hexdigest()
            for origin, fingerprint in PROTOTYPE.items():
                if value == fingerprint:
                    blocked.append(f"{path.relative_to(root)} ({origin})")
    if blocked:
        raise RuntimeError("Review prototype sources before packaging:\n" + "\n".join(blocked))


if __name__ == "__main__":
    check(Path(__file__).resolve().parents[1])
    print("No known prototype files or packages found.")
