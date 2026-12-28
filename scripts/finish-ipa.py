"""Completes the IPA that xtool built. Usage: finish-ipa.py APP.ipa SDK [EXTRA_FILE ...]

- Writes the SDK version into the binaries. xtool writes the deployment target instead, which makes iOS run the app in compatibility
  mode, without the current system design.
- Compresses the files.
- Sets the version of the app and its extensions to the one in core/Cargo.toml.
- Adds the localized strings (ios/Languages, ios/WidgetLanguages, ios/ShareLanguages), the alternate icons (ios/Icons) and the extra files.
"""
import copy
import hashlib
import json
import plistlib
import re
import shutil
import struct
import sys
import zipfile
from pathlib import Path

ipa, sdk, extra_files = Path(sys.argv[1]), Path(sys.argv[2]), [Path(file) for file in sys.argv[3:]]
root = Path(__file__).parent.parent
major, minor, patch = ([int(x) for x in json.loads((sdk / "SDKSettings.json").read_text())["Version"].split(".")] + [0, 0])[:3]
# iOS only accepts numbers, so a suffix such as "-beta.1" is left out.
version = re.search(r'(?m)^version = "([\d.]+)', (root / "core/Cargo.toml").read_text())[1]


def set_sdk_version(binary: bytes) -> tuple[bytes, bool]:
    """Returns the Mach-O binary with the SDK version, and whether it has a load command for it."""
    data = bytearray(binary)
    offset, has_build_version = 32, False  # The load commands start after the header of 32 bytes.
    for _ in range(struct.unpack_from("<I", data, 16)[0]):
        command, size = struct.unpack_from("<II", data, offset)
        if size < 8 or offset + size > len(data):
            raise SystemExit("A binary in the app is damaged.")
        if command == 0x32:  # LC_BUILD_VERSION
            struct.pack_into("<I", data, offset + 16, major << 16 | minor << 8 | patch)
            has_build_version = True
        offset += size
    return bytes(data), has_build_version


def update_code_directory(binary: bytes, info: bytes) -> bytes:
    """Updates the hashes in the ad-hoc signature after a change to the binary or its Info.plist.

    The signature must stay valid, because signing tools read the app's entitlements from it.
    """
    data = bytearray(binary)
    offset = 32
    for _ in range(struct.unpack_from("<I", data, 16)[0]):
        command, size = struct.unpack_from("<II", data, offset)
        if command == 0x1D:  # LC_CODE_SIGNATURE
            start = struct.unpack_from("<I", data, offset + 8)[0]
            break
        offset += size
    else:
        return binary
    for index in range(struct.unpack_from(">I", data, start + 8)[0]):
        directory = start + struct.unpack_from(">I", data, start + 16 + 8 * index)[0]
        if struct.unpack_from(">I", data, directory)[0] != 0xFADE0C02:  # CSMAGIC_CODEDIRECTORY
            continue
        hashes, _, special_slots, page_count, code_end, hash_size, hash_type, _, page_shift = struct.unpack_from(">IIIIIBBBB", data, directory + 16)
        new_hash = {1: hashlib.sha1, 2: hashlib.sha256}[hash_type]
        first_hash = directory + hashes
        for page in range(page_count):
            page_data = data[page << page_shift:min((page + 1) << page_shift, code_end)]
            data[first_hash + page * hash_size:first_hash + (page + 1) * hash_size] = new_hash(page_data).digest()[:hash_size]
        # Special slots are stored backwards before the first hash. Slot 1 is the Info.plist. Slot 3 is CodeResources, which signing tools create.
        for slot, value in ((1, new_hash(info).digest()[:hash_size]), (3, bytes(hash_size))):
            if slot <= special_slots:
                data[first_hash - slot * hash_size:first_hash - (slot - 1) * hash_size] = value
    return bytes(data)


output = ipa.with_suffix(".stamped")
with zipfile.ZipFile(ipa) as source:
    names = source.namelist()
    app = next(name for name in names if name.endswith(".app/Info.plist") and name.count("/") == 2).removesuffix("Info.plist")
    widgets, share = app + "PlugIns/VendettaWidgets.appex/", app + "PlugIns/VendettaShare.appex/"
    if not {widgets + "Info.plist", share + "Info.plist"} <= set(names):
        raise SystemExit("The app has no extensions. Building them requires xtool 1.26 or newer.")
    info_plists, executables = {}, set()
    for folder in (app, widgets, share):
        info = plistlib.loads(source.read(folder + "Info.plist")) | {"CFBundleShortVersionString": version, "CFBundleVersion": version}
        info_plists[folder + "Info.plist"] = plistlib.dumps(info)
        executables.add(folder + info["CFBundleExecutable"])
    added_files = {}
    for folder, localizations in ((app, "ios/Languages"), (widgets, "ios/WidgetLanguages"), (share, "ios/ShareLanguages")):
        for file in sorted((root / localizations).glob("*.lproj/*")):
            added_files[folder + str(file.relative_to(root / localizations))] = file
    added_files |= {app + file.name: file for file in [*sorted((root / "ios/Icons").glob("*.png")), *extra_files]}
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as target:
        for entry in source.infolist():
            # Files from an earlier run are replaced. xtool's CodeResources is outdated after these changes, and signing tools create a new one.
            if entry.filename in added_files or "/_CodeSignature/" in entry.filename:
                continue
            data = info_plists.get(entry.filename) or source.read(entry)
            if data[:4] == struct.pack("<I", 0xFEEDFACF):
                data, has_build_version = set_sdk_version(data)
                if entry.filename in executables and not has_build_version:
                    raise SystemExit(f"{entry.filename} has no load command for the SDK version.")
                if entry.filename.startswith(widgets) and b"/WidgetKit.framework/" not in data:
                    raise SystemExit("The widgets are empty: the linker removed their code.")
                if entry.filename.startswith(share) and b"ShareController" not in data:
                    raise SystemExit("The share extension is empty: the linker removed its code.")
                # The share extension needs no app group, because it passes everything on in a link.
                if entry.filename in executables and not entry.filename.startswith(share) and b"<key>com.apple.security.application-groups</key>" not in data:
                    raise SystemExit(f"{entry.filename} has no entitlement for the app group. See entitlementsPath in ios/xtool.yml.")
                info_path = str(Path(entry.filename).with_name("Info.plist"))
                data = update_code_directory(data, info_plists.get(info_path) or source.read(info_path))
            # A copy, because writestr changes the offset in the entry, which is still needed to read the source.
            # xtool compresses nothing, which makes the download twice as large.
            packed = copy.copy(entry)
            packed.compress_type = zipfile.ZIP_DEFLATED
            target.writestr(packed, data)
        for name, file in added_files.items():
            target.write(file, name)
shutil.move(output, ipa)
print(f"Vendetta {version}, built with the iOS {major}.{minor} SDK")
