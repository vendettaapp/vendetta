"""Makes a copy of the app for x86sim that knows the version of iOS it runs on. Usage: ios-version.py APP.ipa COPY.ipa VERSION

`#available` asks a function that Rust's standard library brings along. It asks the kernel, and that of x86sim answers with a version of
macOS. Everything for a newer iOS would then stay off. On a real device the answer is right, so the app itself stays as it is.
"""
import copy
import struct
import sys
import zipfile

NAME = b"___isPlatformVersionAtLeast\0"


def answering(binary: bytes, version: list[int]) -> bytes:
    """The Mach-O binary, with a function that compares with this version. Its arguments are the platform and three numbers."""
    major, minor = (version + [0])[:2]
    code = struct.pack(
        "<8I",
        0x52A00008 | major << 5,  # movz w8, #major, lsl #16
        0x72800008 | minor << 8 << 5,  # movk w8, #minor << 8
        0x53103C29,  # lsl w9, w1, #16
        0x0B022129,  # add w9, w9, w2, lsl #8
        0x0B030129,  # add w9, w9, w3
        0x6B09011F,  # cmp w8, w9
        0x1A9F37E0,  # cset w0, hs
        0xD65F03C0,  # ret
    )
    data, segments, symbols = bytearray(binary), [], None
    offset = 32  # The load commands start after the header of 32 bytes.
    for _ in range(struct.unpack_from("<I", data, 16)[0]):
        command, size = struct.unpack_from("<II", data, offset)
        if command == 0x19:  # LC_SEGMENT_64
            segments.append(struct.unpack_from("<QQQQ", data, offset + 24))
        elif command == 0x2:  # LC_SYMTAB
            symbols = struct.unpack_from("<IIII", data, offset + 8)
        offset += size
    if not symbols:
        return binary
    first, count, names, names_size = symbols
    name = binary.find(b"\0" + NAME, names, names + names_size) + 1 - names
    for index in range(count if name > 0 else 0):
        text, kind, section, _, address = struct.unpack_from("<IBBHQ", data, first + 16 * index)
        if text == name and section:
            start, _, file_offset, _ = next(segment for segment in segments if segment[0] <= address < segment[0] + segment[1])
            place = address - start + file_offset
            data[place:place + len(code)] = code
            return bytes(data)
    return binary


source, target, version = sys.argv[1], sys.argv[2], [int(part) for part in sys.argv[3].split(".")]
with zipfile.ZipFile(source) as old, zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as new:
    for entry in old.infolist():
        data = old.read(entry)
        if data[:4] == struct.pack("<I", 0xFEEDFACF):
            data = answering(data, version)
        new.writestr(copy.copy(entry), data)
