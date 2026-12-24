"""Finishes the app that xtool made: records the real SDK version in its binaries, gives it the version of core/Cargo.toml,
and adds what iOS says for it in each language (ios/Languages) and the icons to choose from (ios/Icons).

xtool writes the deployment target where the SDK version belongs, and iOS then runs the app in compatibility mode, without
the current system design. Usage: stamp-sdk.py APP.ipa SDK [FILE_FOR_THE_APP ...]
"""
import json
import plistlib
import re
import shutil
import struct
import sys
import zipfile
from pathlib import Path

ipa, sdk, extra = Path(sys.argv[1]), Path(sys.argv[2]), [Path(file) for file in sys.argv[3:]]
root = Path(__file__).parent.parent
major, minor, patch = ([int(x) for x in json.loads((sdk / "SDKSettings.json").read_text())["Version"].split(".")] + [0, 0])[:3]
# iOS only takes numbers, so what comes after a dash stays out.
version = re.search(r'(?m)^version = "([\d.]+)', (root / "core/Cargo.toml").read_text())[1]


def stamp(binary: bytes) -> tuple[bytes, bool]:
    data = bytearray(binary)
    offset, found = 32, False
    for _ in range(struct.unpack_from("<I", data, 16)[0]):
        command, size = struct.unpack_from("<II", data, offset)
        if size < 8 or offset + size > len(data):
            raise SystemExit("A binary in the app is damaged.")
        if command == 0x32:  # LC_BUILD_VERSION
            struct.pack_into("<I", data, offset + 16, major << 16 | minor << 8 | patch)
            found = True
        offset += size
    return bytes(data), found


stamped = ipa.with_suffix(".stamped")
with zipfile.ZipFile(ipa) as old:
    names = old.namelist()
    app = next(name for name in names if name.endswith(".app/Info.plist") and name.count("/") == 2).removesuffix("Info.plist")
    info = plistlib.loads(old.read(app + "Info.plist"))
    main = app + info["CFBundleExecutable"]
    languages = root / "ios/Languages"
    added = {app + str(file.relative_to(languages)): file for file in sorted(languages.glob("*.lproj/*"))}
    added |= {app + file.name: file for file in [*sorted((root / "ios/Icons").glob("*.png")), *extra]}
    with zipfile.ZipFile(stamped, "w", zipfile.ZIP_DEFLATED) as new:
        for entry in old.infolist():
            # There already when this runs twice.
            if entry.filename in added:
                continue
            data = old.read(entry)
            if data[:4] == struct.pack("<I", 0xFEEDFACF):
                data, found = stamp(data)
                if entry.filename == main and not found:
                    raise SystemExit("The app's binary doesn't say which SDK it was made with.")
            if entry.filename == app + "Info.plist":
                data = plistlib.dumps(info | {"CFBundleShortVersionString": version, "CFBundleVersion": version})
            new.writestr(entry, data)
        for name, file in added.items():
            new.write(file, name)
shutil.move(stamped, ipa)
print(f"Vendetta {version}, stamped with the iOS {major}.{minor} SDK")
