"""Run the native test artifact with the activation context of the packaged app."""
from pathlib import Path
import json
import subprocess
import sys

tools = sorted(Path("C:/Program Files (x86)/Windows Kits/10/bin").glob("*/x64/mt.exe"))
if not tools:
    raise RuntimeError("Windows SDK manifest tool is unavailable")
build = subprocess.run(["cargo", "test", "--locked", "--lib", "--no-run", "--message-format=json"], stdout=subprocess.PIPE, text=True)
if build.returncode:
    sys.exit(build.returncode)
binaries = []
for line in build.stdout.splitlines():
    try:
        record = json.loads(line)
    except json.JSONDecodeError:
        continue
    if record.get("reason") == "compiler-artifact" and record.get("profile", {}).get("test") and record.get("executable"):
        binaries.append(Path(record["executable"]))
if len(binaries) != 1:
    raise RuntimeError("Expected exactly one native library test artifact: " + str(binaries))
binary = binaries[0]
subprocess.run([str(tools[-1]), "-nologo", "-manifest", "windows-test.manifest", "-outputresource:" + str(binary) + ";#1"], check=True)
print("Embedded Common Controls v6 test manifest:", binary, flush=True)
# Cargo can rebuild the artifact and discard a manifest embedded after compilation.
# Run this exact artifact with the standard Rust test-harness arguments instead.
sys.exit(subprocess.run([str(binary)] + sys.argv[1:]).returncode)
