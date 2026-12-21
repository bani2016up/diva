"""Collect dependency notices using the lockfile-resolved Cargo package locations."""
import json
from pathlib import Path
import sys


def text(path):
    return path.read_text(encoding="utf-8", errors="replace").strip()


def license_files(directory):
    for path in sorted(directory.iterdir()):
        if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING", "NOTICE", "THIRD_PARTY_NOTICES")):
            yield path


def rust_notices(packages):
    sections = []
    included = set()
    for package in sorted(packages, key=lambda p: p["name"]):
        if not package["source"]:
            continue
        root = Path(package["manifest_path"]).parent
        title = f'{package["name"]} {package["version"]} · {package["license"] or "See package notice"}'
        sections.append(title)
        if package["repository"]:
            sections.append(package["repository"])
        if package["source"].startswith("git+"):
            root = next(p for p in root.parents if (p / "THIRD_PARTY_NOTICES.md").is_file())
        if root in included:
            continue
        included.add(root)
        sections.extend(text(path) for path in license_files(root))

    # These pinned archives omit the upstream repository license files.
    supplemental = Path(__file__).with_name("licenses")
    for source, file in [
        ("github.com/madsmtm/objc2 at d7d2fa23ceaa5e6096c923b081040e5d81b3b9df", "objc2.md"),
        ("github.com/RustAudio/dasp at 97c3bb9b2363c0b46ac1633858bf1054fd02a980", "dasp_sample.txt"),
    ]:
        sections.extend([source, text(supplemental / file)])
    return "\n\n".join(sections) + "\n"


def sfizz_notices(source):
    sections = ["sfizz 1.2.3", text(source / "LICENSE"), text(source / "AUTHORS.md")]
    for path in sorted((source / "external").rglob("*")):
        if path.is_file() and path.stem.upper() in {"LICENSE", "COPYING", "NOTICE"}:
            sections.extend([str(path.relative_to(source)), text(path)])
    return "\n\n".join(sections) + "\n"


if __name__ == "__main__":
    packages = json.load(sys.stdin)["packages"]
    output = Path(sys.argv[1])
    output.joinpath("Rust.txt").write_text(rust_notices(packages), encoding="utf-8")
    output.joinpath("sfizz.txt").write_text(sfizz_notices(Path(sys.argv[2])), encoding="utf-8")
    print(next(p["version"] for p in packages if p["name"] == "diva-desktop"))
