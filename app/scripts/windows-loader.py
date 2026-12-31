"""Report unresolved imported system DLL entry points without running the app."""
import ctypes
import struct
from pathlib import Path

kernel = ctypes.WinDLL("kernel32", use_last_error=True)
kernel.GetProcAddress.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
kernel.GetProcAddress.restype = ctypes.c_void_p
for binary in Path("src-tauri/target/debug").rglob("app_lib-*.exe"):
    print("BINARY", binary)
    data = binary.read_bytes()
    u16 = lambda offset: struct.unpack_from("<H", data, offset)[0]
    u32 = lambda offset: struct.unpack_from("<I", data, offset)[0]
    pe = u32(0x3C)
    count = u16(pe + 6)
    optional = pe + 24
    wide = u16(optional) == 0x20B
    sections = optional + u16(pe + 20)
    def offset(rva):
        for index in range(count):
            at = sections + index * 40
            size, start, raw_size, raw = struct.unpack_from("<IIII", data, at + 8)
            if start <= rva < start + max(size, raw_size):
                return raw + rva - start
        raise ValueError("Invalid import RVA")
    def string(at):
        return data[at:data.index(b"\0", at)].decode("ascii")
    imports = u32(optional + (112 if wide else 96) + 8)
    if not imports:
        continue
    descriptor = offset(imports)
    while True:
        thunk, _, _, name, fallback = struct.unpack_from("<IIIII", data, descriptor)
        if not name:
            break
        dll_name = string(offset(name))
        try:
            dll = ctypes.WinDLL(dll_name, use_last_error=True)
        except OSError as error:
            print("LOAD FAILED", dll_name, error)
            descriptor += 20
            continue
        at = offset(thunk or fallback)
        size = 8 if wide else 4
        while True:
            value = struct.unpack_from("<Q" if wide else "<I", data, at)[0]
            if not value:
                break
            ordinal = value & (1 << (size * 8 - 1))
            if ordinal:
                symbol = value & 0xFFFF
                address = ctypes.c_void_p(symbol)
            else:
                symbol = string(offset(value) + 2)
                encoded = ctypes.c_char_p(symbol.encode("ascii"))
                address = ctypes.cast(encoded, ctypes.c_void_p)
            if dll_name.lower() == "comctl32.dll":
                print("COMMON CONTROLS IMPORT", symbol)
            if not kernel.GetProcAddress(dll._handle, address):
                print("MISSING ENTRY POINT", dll_name, symbol)
            at += size
        descriptor += 20
