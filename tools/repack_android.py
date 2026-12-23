"""Strip debug symbols from libnoty_lib.so inside an APK, re-align and re-sign it with the debug keystore.

Usage: python tools/repack_android.py <input.apk> <output.apk>
Requires ANDROID_HOME (or NOTY_ANDROID_HOME) with NDK 27.1.12297006 and build-tools 35.0.0; ~/.android/debug.keystore.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

SDK = Path(os.environ.get("NOTY_ANDROID_HOME") or os.environ.get("ANDROID_HOME") or r"C:\noty-env\sdk")
NDK = SDK / "ndk" / "27.1.12297006"
STRIP = NDK / "toolchains" / "llvm" / "prebuilt" / "windows-x86_64" / "bin" / "llvm-strip.exe"
BUILD_TOOLS = SDK / "build-tools" / "35.0.0"
ZIPALIGN = BUILD_TOOLS / "zipalign.exe"
APKSIGNER = BUILD_TOOLS / "apksigner.bat"
KEYSTORE = Path.home() / ".android" / "debug.keystore"


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    src, dst = Path(sys.argv[1]), Path(sys.argv[2])
    with tempfile.TemporaryDirectory() as td:
        work = Path(td)
        so = work / "libnoty_lib.so"
        with zipfile.ZipFile(src) as zin:
            entries = zin.infolist()
            so.write_bytes(zin.read("lib/arm64-v8a/libnoty_lib.so"))
            subprocess.check_call([str(STRIP), "--strip-unneeded", str(so)])
            unsigned = work / "unsigned.apk"
            with zipfile.ZipFile(unsigned, "w") as zout:
                for zi in entries:
                    data = so.read_bytes() if zi.filename == "lib/arm64-v8a/libnoty_lib.so" else zin.read(zi.filename)
                    zout.writestr(zi, data, compress_type=zi.compress_type)
        aligned = work / "aligned.apk"
        subprocess.check_call([str(ZIPALIGN), "-f", "4", str(unsigned), str(aligned)])
        subprocess.check_call(
            [
                str(APKSIGNER), "sign",
                "--ks", str(KEYSTORE),
                "--ks-pass", "pass:android",
                "--key-pass", "pass:android",
                "--ks-key-alias", "androiddebugkey",
                "--out", str(dst),
                str(aligned),
            ]
        )
        subprocess.check_call([str(APKSIGNER), "verify", str(dst)])
        print(f"repacked & signed: {dst} ({dst.stat().st_size / 1024 / 1024:.1f} MB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
