"""Give native tests the Common Controls activation context used by the Tauri app."""
from pathlib import Path
import subprocess

tools = sorted(Path("C:/Program Files (x86)/Windows Kits/10/bin").glob("*/x64/mt.exe"))
if not tools:
    raise RuntimeError("Windows SDK manifest tool is unavailable")
binaries = list(Path("target/debug").rglob("app_lib-*.exe"))
if not binaries:
    raise RuntimeError("Native test executable is missing")
for binary in binaries:
    subprocess.run([str(tools[-1]), "-nologo", "-manifest", "windows-test.manifest", "-outputresource:" + str(binary) + ";#1"], check=True)
    print("Embedded Common Controls v6 test manifest:", binary)
