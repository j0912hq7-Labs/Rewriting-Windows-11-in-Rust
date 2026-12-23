"""symname.py <old folder name> <new folder name> <exe>...

The linker names its import stubs after the folder of the build. This puts another name of the same length in their place, only
in the COFF string table at the end of the file. Those names serve crash logs. No code, data or import reads them."""
import struct, sys


def rename(path, old, new):
    data = bytearray(open(path, "rb").read())
    pe, = struct.unpack_from("<I", data, 60)
    assert data[pe:pe + 4] == b"PE\0\0", "not a program"
    symbols, count = struct.unpack_from("<II", data, pe + 12)
    if not symbols:
        return "no symbols"
    table = symbols + 18 * count
    sections, = struct.unpack_from("<H", data, pe + 6)
    first = pe + 24 + struct.unpack_from("<H", data, pe + 20)[0]
    ends = []
    for i in range(sections):
        size, start = struct.unpack_from("<II", data, first + 40 * i + 16)
        ends.append(size + start)
    assert max(ends) <= symbols, "the symbols lie inside a section"
    found = data.count(old, table)
    assert data.count(old) == found, "the name is also used outside the string table"
    data[table:] = data[table:].replace(old, new)
    open(path, "wb").write(data)
    return f"{found} names changed"


if __name__ == "__main__":
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    before, after = sys.argv[1].encode(), sys.argv[2].encode()
    if len(before) != len(after):
        sys.exit("Both names must have the same length.")
    for exe in sys.argv[3:]:
        print(exe, rename(exe, before, after))
