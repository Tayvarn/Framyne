#!/usr/bin/env python3
"""Writes a macOS .icns container from the PNG icons produced by build_icons.sh."""
import struct
import sys
from pathlib import Path

CHUNKS = [
    (b"icp4", 16), (b"icp5", 32), (b"icp6", 64),
    (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024),
    (b"ic11", 32), (b"ic12", 64), (b"ic13", 256), (b"ic14", 512),
]

def main(icon_dir: str, out_path: str) -> None:
    icon_dir = Path(icon_dir)
    entries = bytearray()
    for kind, size in CHUNKS:
        png = (icon_dir / f"framyne-{size}.png").read_bytes()
        entries += kind + struct.pack(">I", len(png) + 8) + png
    data = b"icns" + struct.pack(">I", len(entries) + 8) + bytes(entries)
    Path(out_path).write_bytes(data)

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
