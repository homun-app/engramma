#!/usr/bin/env python3
"""Open the Windows archive of cargo-dist for signing, then close it again.

  windows.py unpack <folder> <programs>   check the archive, extract its programs
  windows.py repack <folder> <programs>   put the signed programs back

The folder holds the archive, its checksum file and the dist manifest. Only
the two programs may change, and each must come back with a signature.
"""
import json
import struct
import sys
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True
from mac import digest, require

ARCHIVE = "engramma-cli-x86_64-pc-windows-msvc.zip"
CHECKSUM = ARCHIVE + ".sha256"
MANIFEST = "x86_64-pc-windows-msvc-dist-manifest.json"
PROGRAMS = ("engramma.exe", "engramma-background.exe")


def signed(program):
    """Whether a PE file carries an Authenticode signature (its certificate table)."""
    pe, = struct.unpack_from("<I", program, 0x3C)
    require(program[:2] == b"MZ" and program[pe:pe + 4] == b"PE\0\0", "Not a Windows program")
    optional = pe + 24
    require(struct.unpack_from("<H", program, optional)[0] == 0x20B, "Not a 64-bit program")
    at, size = struct.unpack_from("<II", program, optional + 112 + 4 * 8)
    return size > 0 and at + size <= len(program)


def check(folder):
    data = json.loads((folder / MANIFEST).read_text())
    found = digest(folder / ARCHIVE)
    require(data["artifacts"][ARCHIVE]["checksums"] == {"sha256": found}, "The manifest speaks of another archive")
    require((folder / CHECKSUM).read_text().split() == [found, "*" + ARCHIVE], "The checksum is of another archive")
    with zipfile.ZipFile(folder / ARCHIVE) as z:
        require(z.testzip() is None, "Broken archive")
        names = z.namelist()
        require(len(names) == len(set(names)) and set(PROGRAMS) <= set(names), "Unexpected files in the archive")
    return data


def require_signed(archive):
    """The last look before publishing: no unsigned program leaves."""
    with zipfile.ZipFile(archive) as z:
        for name in PROGRAMS:
            require(signed(z.read(name)), f"{name} is not signed")


def unpack(folder, programs):
    check(folder)
    programs.mkdir()
    with zipfile.ZipFile(folder / ARCHIVE) as z:
        for name in PROGRAMS:
            content = z.read(name)
            (programs / name).write_bytes(content)


def repack(folder, programs):
    data = check(folder)
    new = folder / (ARCHIVE + ".new")
    with zipfile.ZipFile(folder / ARCHIVE) as old, zipfile.ZipFile(new, "x", zipfile.ZIP_DEFLATED) as z:
        for entry in old.infolist():
            content = old.read(entry)
            if entry.filename in PROGRAMS:
                before, content = content, (programs / entry.filename).read_bytes()
                require(signed(content), f"{entry.filename} is not signed")
                same_program(before, content, entry.filename)
            z.writestr(entry, content)
    new.replace(folder / ARCHIVE)
    found = digest(folder / ARCHIVE)
    (folder / CHECKSUM).write_text(f"{found} *{ARCHIVE}\n", newline="\n")
    data["artifacts"][ARCHIVE]["checksums"]["sha256"] = found
    (folder / MANIFEST).write_text(json.dumps(data, indent=2) + "\n", newline="\n")
    check(folder)


def same_program(before, after, name):
    """A signature fills the checksum and the certificate table, and is added at the end."""
    pe, = struct.unpack_from("<I", before, 0x3C)
    def plain(program):
        program = bytearray(program[:len(before)])
        program[pe + 24 + 64:pe + 24 + 68] = bytes(4)
        program[pe + 24 + 112 + 32:pe + 24 + 112 + 40] = bytes(8)
        return program
    require(plain(before) == plain(after), f"{name} is not the program that was built")


if __name__ == "__main__":
    require(len(sys.argv) == 4 and sys.argv[1] in ("unpack", "repack"), __doc__)
    {"unpack": unpack, "repack": repack}[sys.argv[1]](Path(sys.argv[2]), Path(sys.argv[3]))
