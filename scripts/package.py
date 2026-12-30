"""Create a Windows x64 ZIP from the release build using an explicit file list."""
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
import tomllib
import zipfile
from notices import ROOT, collect
from provenance import check


def main():
    check(ROOT)
    manifest = tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))
    version = manifest["package"]["version"]
    dest = ROOT / "dist"
    dest.mkdir(exist_ok=True)
    profile = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    exe = ROOT / "target/release/HigloCapture.exe"
    if sys.platform != "win32" or not exe.is_file():
        raise SystemExit("Build on Windows first with cargo build --release --locked")
    if (ROOT / "THIRD_PARTY_NOTICES.txt").read_text("utf8") != collect():
        raise SystemExit("Regenerate third-party notices and review the changes.")
    files = {
        "HigloCapture.exe": exe,
        "使用说明.txt": ROOT / "docs/使用说明.txt",
        "LICENSE.txt": ROOT / "LICENSE",
        "THIRD_PARTY_NOTICES.txt": ROOT / "THIRD_PARTY_NOTICES.txt",
        "COPYRIGHT-library.html": profile / "share/doc/rust/COPYRIGHT-library.html",
    }
    body = {name: path.read_bytes() for name, path in files.items()}
    if not all(body.values()):
        raise SystemExit("Empty release file")
    for path in (ROOT, Path.home()):
        for enc in ("utf8", "utf-16le"):
            if str(path).lower().encode(enc) in body["HigloCapture.exe"].lower():
                raise SystemExit("Local build paths detected. Rebuild with --remap-path-prefix.")
    out = dest / f"HigloCapture-v{version}-windows-x64.zip"
    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for name, data in body.items():
            z.writestr(name, data)
    with zipfile.ZipFile(out) as z:
        if z.testzip() is not None or z.namelist() != list(files):
            raise SystemExit("Unexpected ZIP contents")
        for name in files:
            if z.read(name) != body[name]:
                raise SystemExit(f"Changed archive entry: {name}")
    checks = (f"{sha256(out.read_bytes()).hexdigest()}  {out.name}\n"
              f"{sha256(body['HigloCapture.exe']).hexdigest()}  HigloCapture.exe\n")
    (dest / "SHA256SUMS.txt").write_text(checks, "ascii", newline="\n")
    print(checks, end="")


if __name__ == "__main__":
    main()
