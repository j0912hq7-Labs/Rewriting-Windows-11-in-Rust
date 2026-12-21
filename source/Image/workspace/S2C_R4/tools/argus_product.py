"""Resolve one Argus image and authenticate its source, resources and machine types."""
from __future__ import annotations

import hashlib
import json
import re
import struct
import zipfile
from pathlib import Path, PurePosixPath
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
VERSION = "10.0.29716.1001"
WOW_TARGET = "i686-pc-windows-msvc"
WOW_STD = "rust-std-1.100.1-" + WOW_TARGET
WOW_HASH = "b43ddc5c2b65e467f3c57f5c5bacb699581d87f9410105f3ffc6cf6f99b96c8c"
SCHEMA = "argus-29716-in-place-v1"
GUI = "argus"
WOW = "Taskmgr32"
SERVICE = "TaskmgrSvc"
NATIVE_BINS = ["-p", "argus", "-p", "s2c-taskmgr-svc", "--bin", GUI, "--bin", SERVICE]
RELAY_BINS = ["-p", "s2c-taskmgr32", "--bin", WOW, "--target", WOW_TARGET]
SCRIPT_FILES = {"tools/build_argus.py", "tools/argus_product.py"}


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text("utf-8-sig"))


def location(build, variant):
    # Older untagged products are read-only controls, never targets of the new builder.
    check(build in ("26100", "29716"), "unknown Argus target")
    root = ROOT / "dist/argus"
    if variant is not None:
        check(isinstance(variant, str) and re.fullmatch(r"ag[0-9]{2}[a-z][a-z0-9]{0,12}", variant),
              "invalid Argus variant")
        root = root / variant
    result = root / build
    check(result.resolve() == result, "untrusted Argus build path")
    return result


def command(jobs, relay=False):
    check(type(jobs) is int and 1 <= jobs <= 4, "invalid job count")
    packages = RELAY_BINS if relay else NATIVE_BINS
    return ["cargo", "build", "--offline", "--release", "--locked", "-j", str(jobs), *packages]


def read_version(data):
    """Parse exactly one VS_VERSION_INFO, including fixed and translated string values."""
    def node(start, limit):
        check(start + 6 <= limit, "truncated resource node")
        length, n, kind = struct.unpack_from("<HHH", data, start)
        end = start + length
        check(length >= 8 and end <= limit and kind in (0, 1), "invalid resource node")
        k = start + 6
        while k + 2 <= end and data[k:k + 2] != b"\0\0":
            k += 2
        check(k + 2 <= end, "unterminated resource name")
        name = data[start + 6:k].decode("utf-16le")
        at = (k + 5) & ~3
        size = n * (2 if kind == 1 else 1)
        check(at + size <= end, "truncated resource value")
        value = data[at:at + size]
        children = {}
        at = (at + size + 3) & ~3
        while at + 6 <= end:
            key, payload, nodes, child_end = node(at, end)
            check(key not in children, "duplicate resource key")
            children[key] = (payload, nodes)
            at = (child_end + 3) & ~3
        return name, value, children, end

    root, fixed, fields, end = node(0, len(data))
    check(root == "VS_VERSION_INFO" and len(fixed) == 52 and end == len(data), "version resource root")
    signature, _, fms, fls, pms, pls = struct.unpack_from("<6I", fixed)
    check(signature == 0xFEEF04BD and (fms, fls) == (pms, pls) == (10 << 16, (29716 << 16) | 1001),
          "wrong fixed file/product version")
    check(fields["VarFileInfo"][1]["Translation"][0] == bytes.fromhex("0904b004"),
          "wrong version translation")
    strings = fields["StringFileInfo"][1]["040904B0"][1]
    return {key: val.decode("utf-16le").removesuffix("\0") for key, (val, _) in strings.items()}


def inspect_pe(data, role):
    """Inspect PE bytes without loading target executables or following external MUI files."""
    check(role in (GUI, WOW, SERVICE) and data[:2] == b"MZ", "wrong Argus PE")
    wow = role == WOW
    off = struct.unpack_from("<I", data, 60)[0]
    check(data[off:off + 4] == b"PE\0\0", "missing PE signature")
    machine, count = struct.unpack_from("<HH", data, off + 4)
    sz, attrs = struct.unpack_from("<HH", data, off + 20)
    opt = off + 24
    magic = struct.unpack_from("<H", data, opt)[0]
    check((machine, magic) == ((0x14C, 0x10B) if wow else (0x8664, 0x20B)), "wrong Argus architecture")
    check(0 < count <= 96 and attrs & 0x2002 == 2, "not a regular PE executable")
    table = opt + (96 if wow else 112)
    check(table + 16 * 8 <= opt + sz and opt + sz + 40 * count <= len(data), "PE section bounds")
    subsystem, dll = struct.unpack_from("<HH", data, opt + 68)
    check(role == SERVICE or subsystem == 2, "a GUI subsystem is required")
    check(dll & 0x140 == 0x140, "missing ASLR or NX")
    segments = {}
    for i in range(count):
        header = opt + sz + 40 * i
        name = data[header:header + 8].split(b"\0", 1)[0]
        virtual, rva, raw, pos = struct.unpack_from("<IIII", data, header + 8)
        check(pos + raw <= len(data) and name not in segments, "invalid PE section")
        segments[name] = (rva, pos, raw, virtual)

    def directory(index):
        return struct.unpack_from("<II", data, table + 8 * index)

    def at(rva, size):
        for addr, pos, length, virtual in segments.values():
            if addr <= rva and rva + size <= addr + min(length, virtual):
                offset = pos + rva - addr
                return data[offset:offset + size]
        raise RuntimeError("unmapped PE data")

    _, pos, size, _ = segments[b".text"]
    text_sha = checksum(data[pos:pos + size])
    check(directory(13) == (0, 0), "unexpected delay imports")
    load_rva, load_size = directory(10)
    dep = 54 if wow else 78
    check(load_rva and load_size >= dep + 2, "missing load configuration")
    config = at(load_rva, dep + 2)
    check(struct.unpack_from("<I", config)[0] >= dep + 2 and struct.unpack_from("<H", config, dep)[0] == 0x800,
          "wrong dependent load flags")
    res_rva, res_size = directory(2)
    check(segments[b".rsrc"][0] == res_rva, "invalid resource RVA")
    res = at(res_rva, res_size)

    def entries(offset):
        named, ids = struct.unpack_from("<HH", res, offset + 12)
        check(not named and 0 < ids <= 1024, "invalid resource directory")
        result = dict(struct.iter_unpack("<II", res[offset + 16:offset + 16 + ids * 8]))
        check(len(result) == ids, "duplicate resource id")
        return result

    types = entries(0)

    def resource(key):
        node = types[key]
        for part in (1, 0x409):
            check(node & 0x80000000, "missing resource subtree")
            node = entries(node & 0x7fffffff)[part]
        check(node < 0x80000000, "missing resource data")
        rva, n = struct.unpack_from("<II", res, node)
        check(res_rva <= rva and rva + n <= res_rva + res_size and n, "resource outside section")
        return at(rva, n)

    if role != SERVICE:
        check(3 in types and resource(14)[:4] == b"\0\0\1\0", "missing task manager icon")
    xml = ElementTree.fromstring(resource(24))
    identity = xml.find("{*}assemblyIdentity")
    execution = xml.findall(".//{*}requestedExecutionLevel")
    check(identity is not None and identity.get("processorArchitecture") == ("x86" if wow else "amd64")
          and identity.get("name") == "S2C." + role, "wrong manifest identity")
    check(len(execution) == 1 and execution[0].attrib == {"level": "asInvoker", "uiAccess": "false"}
          and not xml.findall(".//{*}autoElevate"), "unexpected launch policy")
    values = read_version(resource(16))
    product, desc, company = {
        GUI: ("Argus", "任务管理器 (Argus)", "Argus contributors"),
        WOW: ("Argus", "Task Manager Forwarder", "S2C"),
        SERVICE: ("S2C TaskmgrSvc", "Windows 任务管理器特权辅助服务", "S2C"),
    }[role]
    original = "TaskmgrSvc.exe" if role == SERVICE else "Taskmgr.exe"
    expected = dict(ProductName=product, FileDescription=desc, CompanyName=company,
                    OriginalFilename=original, InternalName=original, FileVersion=VERSION, ProductVersion=VERSION)
    check(values == expected, "wrong resource identity " + repr(values))
    for marker in ("TaskmgrBootstrap", "--s2c-elevated --", "pipe-bootstrap"):
        check(marker.encode() not in data and marker.encode("utf-16le") not in data,
              "legacy bootstrap reference in " + role)
    return dict(build="29716", pe_version=VERSION, bytes=len(data), sha256=checksum(data), text_sha256=text_sha,
                dll_characteristics=hex(dll), delay_import_rva=0, dependent_load_flags="0x800",
                machine=hex(machine), manifest=execution[0].attrib, resource=values, role=role)


def collect(build, variant):
    """Validate both in-place entries before callers receive paths. Never stage the helper service."""
    target = location(build, variant)
    verified = {}

    def pin(file):
        check(file.resolve() == file and file.is_file(), "non-regular product input " + str(file))
        h = digest(file)
        verified[file.relative_to(ROOT).as_posix()] = h
        return h

    exe, info = target / "argus.exe", target / "argus.json"
    meta_sha = pin(info)
    meta = read(info)
    expected = {"26100": "10.0.26100.1", "29716": VERSION}[build]
    check(meta["build"] == build and meta["pe_version"] == expected and meta["sha256"] == pin(exe)
          and meta["bytes"] == exe.stat().st_size and meta["dependent_load_flags"] == "0x800"
          and meta["delay_import_rva"] == 0, "wrong Argus binary")
    log = Path(meta["build_log"])
    check(log.parent == ROOT / "evidence/argus" and re.fullmatch("[0-9]{8}T[0-9]{6}Z", log.name)
          and log.resolve() == log, "invalid Argus build directory")
    check(pin(log / (build + "-argus.json")) == meta_sha
          and pin(log / (build + "-argus.exe")) == meta["sha256"], "Argus copy drift")
    record = log / (build + "-command.json")
    source, files = log / "source.zip", log / "sources.sha256"
    for resource in (record, log / (build + ".log"), files, source):
        pin(resource)
    cmd = read(record)
    env = cmd["environment"]
    check(cmd.get("variant") == variant and cmd["build"] == env["S2C_WINDOWS_BUILD"] == build
          and cmd["source_file"] == str(source) and cmd["source_digest"] == meta["source_digest"]
          and env["ARGUS_BUILD_METADATA"] == "r4." + meta["source_digest"][:12]
          and cmd["command"][:5] == ["cargo", "build", "--offline", "--release", "--locked"]
          and cmd["command"][-4:] == ["--bin", GUI, "--bin", SERVICE], "build origin")
    fresh = variant is not None and build == "29716"
    wow_sha = None
    if fresh:
        check(cmd.get("schema") == SCHEMA and cmd["command"] == command(cmd["jobs"])
              and cmd["wow64_command"] == command(cmd["jobs"], True)
              and cmd["wow64_std"]["sha256"] == WOW_HASH
              and cmd["wow64_std"]["name"] == WOW_STD and env["ARGUS_LOCALE"] == "en-US",
              "wrong 29716 build commands")
        check(set(p.name for p in target.iterdir()) ==
              {role + ext for role in (GUI, WOW) for ext in (".exe", ".json")}, "unexpected product files")
        receipts = log / (build + "-success.json")
        pin(receipts)
        success = read(receipts)
        check(success["command"] == digest(record) and success["source"] == digest(source)
              and success["sources"] == digest(files) and success["exit"] == [0, 0], "incomplete build")
        for name in ("29716.log", "29716-wow64.log"):
            run_log = log / name
            check(pin(run_log) == success["logs"][name] and b"Finished " in run_log.read_bytes(),
                  "wrong Argus log " + name)
        for role in (GUI, WOW, SERVICE):
            frozen_exe = log / (build + "-" + role + ".exe")
            frozen_meta = log / (build + "-" + role + ".json")
            file_hash, record_hash = pin(frozen_exe), pin(frozen_meta)
            check(success["products"][role] == {"exe": file_hash, "json": record_hash},
                  "wrong binary receipt " + role)
            if role != SERVICE:
                check(pin(target / (role + ".exe")) == file_hash
                      and pin(target / (role + ".json")) == record_hash, "Argus copy drift " + role)
            body = frozen_exe.read_bytes()
            actual = inspect_pe(body, role)
            check(read(frozen_meta) == dict(**actual, source_digest=meta["source_digest"], build_log=str(log)),
                  "incorrect PE metadata " + role)
            if role == GUI:
                check(env["ARGUS_BUILD_METADATA"].encode() in body, "wrong embedded source identity")
            if role == WOW:
                wow_sha = actual["sha256"]
    rows = {}
    for line in files.read_text("utf8").splitlines():
        h, name = line.split("  ", 1)
        key = PurePosixPath(name)
        check(re.fullmatch("[0-9a-f]{64}", h) and key.parts and key.parts[0] in ("argus-26100", "shared")
              and key.as_posix() == name and ".." not in key.parts and "\\" not in name and name not in rows,
              "Argus source names")
        rows[name] = h
    check(rows and checksum(json.dumps(rows, sort_keys=True).encode()) == cmd["source_digest"],
          "Argus source list")
    with zipfile.ZipFile(source) as archive:
        code = {"src/rust/" + name: h for name, h in rows.items()}
        helpers = SCRIPT_FILES if fresh else {"tools/build_argus.py", "src/rust/arke-26100/build_arke.py"}
        if "scripts" in cmd:
            helpers = helpers | {"tools/argus_product.py"}
        check(set(archive.namelist()) == set(code) | helpers
              and len(archive.namelist()) == len(code) + len(helpers), "Argus source files")
        for name, h in code.items():
            check(checksum(archive.read(name)) == h, "Argus source checksum " + name)
        scripts = {key: checksum(archive.read(key)) for key in sorted(helpers)}
    if variant is not None or "scripts" in cmd:
        check(cmd["scripts"] == scripts, "build script mismatch")
    result = dict(build=build, variant=variant, log=log.name, executable=meta["sha256"],
                  source=meta["source_digest"], files=len(rows),
                  archive=verified[source.relative_to(ROOT).as_posix()], scripts=scripts, inputs=verified)
    if fresh:
        result["wow64_executable"] = wow_sha
    return target, result
