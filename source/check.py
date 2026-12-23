"""Read-only, offline check of the S2C 29716.1001 SV09 source. python -I -B check.py [--iso file.iso]"""
import argparse, hashlib, json, os, re, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def fail(text):
    sys.exit(f"没有通过 / Failed: {text}")


def digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(4 << 20):
            h.update(block)
    return h.hexdigest()


def main():
    ap = argparse.ArgumentParser(description="核对 SV09 源码，也可以核对 ISO。/ Checks the SV09 source, and the ISO if you name it.")
    ap.add_argument("--iso", type=Path)
    iso = ap.parse_args().iso
    listed = {}
    for line in (ROOT / "SHA256SUMS").read_text("utf-8").splitlines():
        m = re.fullmatch(r"([0-9a-f]{64})  (.+)", line)
        if not m or m[2] in listed or ".." in m[2].split("/") or m[2].startswith("/") or ":" in m[2] or "\\" in m[2]:
            fail(line)
        listed[m[2]] = m[1]
    present = set()
    for folder, dirs, files in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d != "__pycache__" and not (d == ".git" and Path(folder) == ROOT)]
        for name in files:
            present.add((Path(folder) / name).relative_to(ROOT).as_posix())
    present.discard("SHA256SUMS")
    if missing := sorted(set(listed) - present):
        fail(f"缺少 / missing {len(missing)}: {missing[0]}")
    if extra := sorted(present - set(listed)):
        fail(f"多出 / not in the list {len(extra)}: {extra[0]}")
    changed = [n for n, h in listed.items() if digest(ROOT / n) != h]
    if changed:
        fail(f"内容不同 / different {len(changed)}: {changed[0]}\n请用 Release 里的 Sources.zip 核对，git 检出可能改动换行符。"
             "\nUse Sources.zip from the release. A git checkout may change line endings.")
    release = json.loads((ROOT / "Image/Release.json").read_text("utf-8"))
    disc = json.loads((ROOT / "Image/SetupFiles.json").read_text("utf-8"))
    if len(disc) != release["iso"]["files"] or disc["sources/install.esd"] != release["esd"]["sha256"]:
        fail("Image/SetupFiles.json")
    for name, key in (("Image/autounattend.xml", "disc"), ("Image/unattend.xml", "image")):
        if listed[name] != release["answers"][key]:
            fail(name)
    print(f"源码 {len(listed)} 个文件全部一致 / all {len(listed)} source files match")
    if iso:
        if iso.stat().st_size != release["iso"]["bytes"] or digest(iso) != release["iso"]["sha256"]:
            fail(iso)
        print("ISO 一致 / the ISO matches", release["iso"]["sha256"])


if __name__ == "__main__":
    main()
