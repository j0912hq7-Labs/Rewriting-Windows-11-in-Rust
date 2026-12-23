"""Verify the S2C 29716.1001 SV09 downloads with Python 3.10 or later. Reads only, unless --join is given."""

import argparse
import hashlib
import os
import tempfile
from pathlib import Path

PARTS = (
    ("S2C-29716.1001-SV09-x64-zh-CN.iso.001", 1_677_721_600, "d55de3c2a32c554cafa399d32c6cabd97738264cf496299fbc5b9a5608dc40f8"),
    ("S2C-29716.1001-SV09-x64-zh-CN.iso.002", 1_677_721_600, "81558bd0837d57d5cc96bc570aaf799577a55dc58d4f927407bb95c0a209cef1"),
    ("S2C-29716.1001-SV09-x64-zh-CN.iso.003", 1_583_679_488, "b25bc00ef47df170f55b8bb333baebed4f15a710cf71608e1a8d191697e9e859"),
)
SOURCE = ("S2C-29716.1001-SV09-Sources.zip", 39_301_976, "82560d2fabc7deac88a00e4526cb0638ad08702714e05cd8a31759625df277d2")
IMAGE = ("S2C_29716.1001_x64_zh-CN_SV09.iso", 4_939_122_688, "05a42d59ff67f789d8deb937c1260c5625d4cae80969e6d5eb64a5f5ab7437e3")


def check_file(path, spec, combined=None, output=None):
    name, size, expected = spec
    if not path.is_file() or path.is_symlink():
        raise ValueError(f"Missing file or unsupported link: {path}")
    if path.stat().st_size != size:
        raise ValueError(f"Wrong size for {name}. Expected {size:,} bytes.")
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        while block := stream.read(4 * 1024 * 1024):
            digest.update(block)
            if combined is not None:
                combined.update(block)
            if output is not None:
                output.write(block)
    if digest.hexdigest() != expected:
        raise ValueError(f"SHA-256 mismatch for {name}. Download it again.")
    print(f"OK  {name}  {expected}")


def check_parts(folder, output=None):
    combined = hashlib.sha256()
    for part in PARTS:
        check_file(folder / part[0], part, combined, output)
    if combined.hexdigest() != IMAGE[2]:
        raise ValueError("SHA-256 mismatch for the joined ISO.")
    print(f"OK  Joined ISO  {IMAGE[2]}")


def join(folder):
    target = folder / IMAGE[0]
    if os.path.lexists(target):
        raise FileExistsError(target)
    output = tempfile.NamedTemporaryFile(dir=folder, suffix=".part", delete=False)
    temp = Path(output.name)
    try:
        with output:
            check_parts(folder, output)
        check_file(temp, IMAGE)
        # These operations also refuse to overwrite files created during verification.
        if os.name == "nt":
            temp.rename(target)
            temp = None
        else:
            os.link(temp, target)
    finally:
        if temp is not None:
            temp.unlink(missing_ok=True)
    print(f"Created {target}")


def main():
    parser = argparse.ArgumentParser(description="Check the three SV09 parts and the SHA-256 of the joined ISO without writing files.")
    parser.add_argument("--dir", type=Path, default=Path(__file__).resolve().parent,
                        help="Download directory (default: folder containing this script)")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--join", action="store_true", help="Verify and create the ISO without overwriting any file")
    mode.add_argument("--iso", action="store_true", help="Check only the joined ISO")
    mode.add_argument("--source", action="store_true", help="Check only the source ZIP")
    args = parser.parse_args()
    try:
        if args.source:
            check_file(args.dir / SOURCE[0], SOURCE)
        elif args.iso:
            check_file(args.dir / IMAGE[0], IMAGE)
        elif args.join:
            join(args.dir)
        else:
            check_parts(args.dir)
    except FileExistsError:
        parser.exit(1, f"Error: {args.dir / IMAGE[0]} already exists. No file was replaced.\n")
    except (OSError, ValueError) as error:
        parser.exit(1, f"Error: {error}\n")
    except KeyboardInterrupt:
        parser.exit(130, "Interrupted.\n")


if __name__ == "__main__":
    main()
