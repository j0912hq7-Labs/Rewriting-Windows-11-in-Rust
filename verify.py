"""Verify the S2C 29716.1001 SV08 downloads with Python 3.10 or later."""

import argparse
import hashlib
import os
import tempfile
from pathlib import Path

PARTS = (
    ("S2C-29716.1001-SV08-x64-zh-CN.esd.001", 1_006_632_960, "18e3550c7978255aefa484d6076800ce2fda804aac20d79850b742bcf9b9c5c3"),
    ("S2C-29716.1001-SV08-x64-zh-CN.esd.002", 1_006_632_960, "11e6d395eb67e247e03d6f7e9dfaeab2e3e772fb0445eea6e30ae0bd6098fbc9"),
    ("S2C-29716.1001-SV08-x64-zh-CN.esd.003", 1_006_632_960, "b29f0bc0464fac99c22ac21e9be65c4b6c8266fb2cc9f7b53936a4afe662e355"),
    ("S2C-29716.1001-SV08-x64-zh-CN.esd.004", 980_847_590, "eba84a4d3b8c7daac34fbfc090b5d8b76da224bc27926e957e72fcf4313d51dd"),
)
SOURCE = ("S2C-29716.1001-SV08-Sources.zip", 39_613_638, "97446b76aebfdbb7322b5e6d089cc36ea54d612162e0ce964e8d68a9c0462606")
IMAGE = ("install.esd", 4_000_746_470, "f1077f189825c05ba81eaa6f8f77df5e48b1f9a3ac66ef9e8d30546cd55e6040")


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
        raise ValueError("SHA-256 mismatch for the combined image.")
    print(f"OK  Combined image  {IMAGE[2]}")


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
    parser = argparse.ArgumentParser(description="Check all four SV08 parts and the combined SHA-256 without writing files.")
    parser.add_argument("--dir", type=Path, default=Path(__file__).resolve().parent,
                        help="Download directory (default: folder containing this script)")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--join", action="store_true", help="Verify and create install.esd without overwriting any file")
    mode.add_argument("--source", action="store_true", help="Check only the source ZIP")
    args = parser.parse_args()
    try:
        if args.source:
            check_file(args.dir / SOURCE[0], SOURCE)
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
