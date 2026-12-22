#!/usr/bin/env python3
"""Generate PNG, ICNS, and ICO app icons using Python standard library only."""

import math
import struct
import zlib
from pathlib import Path


def encode_png(width: int, height: int, rgba: bytes) -> bytes:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        start = y * stride
        raw.extend(rgba[start : start + stride])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    compressed = zlib.compress(bytes(raw), level=9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", compressed)
        + chunk(b"IEND", b"")
    )


def write_icns(path: Path, entries: list[tuple[bytes, bytes]]) -> None:
    body = bytearray()
    for tag, png_bytes in entries:
        body.extend(tag)
        body.extend(struct.pack(">I", len(png_bytes) + 8))
        body.extend(png_bytes)
    path.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + bytes(body))


def write_ico(path: Path, entries: list[tuple[int, bytes]]) -> None:
    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    directory = bytearray()
    payload = bytearray()
    for size, png_bytes in entries:
        w_byte = 0 if size >= 256 else size
        directory.extend(
            struct.pack("<BBBBHHII", w_byte, w_byte, 0, 0, 1, 32, len(png_bytes), offset)
        )
        payload.extend(png_bytes)
        offset += len(png_bytes)
    path.write_bytes(header + bytes(directory) + bytes(payload))


def in_rounded_rect(x: float, y: float, x0: float, y0: float, x1: float, y1: float, r: float) -> bool:
    if x < x0 or x > x1 or y < y0 or y > y1:
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def render_icon(size: int) -> bytes:
    """Render a crisp document + text-lines + magnifying-lens icon at `size`x`size`."""
    buf = bytearray(size * size * 4)
    for py in range(size):
        y = (py + 0.5) / size
        for px in range(size):
            x = (px + 0.5) / size
            # Rounded square slate-blue background.
            if not in_rounded_rect(x, y, 0.04, 0.04, 0.96, 0.96, 0.20):
                continue
            # Subtle vertical tonal shift on the icon tile.
            r = int(28 + 14 * (1.0 - y))
            g = int(52 + 24 * (1.0 - y))
            b = int(84 + 34 * (1.0 - y))
            a = 255

            # White paper sheet centered slightly left-up.
            if in_rounded_rect(x, y, 0.20, 0.14, 0.72, 0.84, 0.04):
                r, g, b = 247, 244, 236
                # Crisp dark text lines on the sheet (right half slightly sharper/darker).
                for idx, ly in enumerate((0.27, 0.37, 0.47, 0.57, 0.67)):
                    line_end = 0.64 if idx % 2 == 0 else 0.57
                    if 0.28 <= x <= line_end and ly <= y <= ly + 0.042:
                        if x < 0.44:
                            r, g, b = 152, 160, 170  # soft blurred side
                        else:
                            r, g, b = 24, 34, 48  # crisp printed side

            # Accent split line highlighting before/after restoration.
            if 0.435 <= x <= 0.448 and 0.18 <= y <= 0.80:
                r, g, b = 34, 150, 148

            # Magnifying glass handle.
            dx_h = x - 0.67
            dy_h = y - 0.69
            dist_seg = abs(dx_h - dy_h) / math.sqrt(2.0)
            proj = (dx_h + dy_h) / math.sqrt(2.0)
            if 0.04 <= proj <= 0.24 and dist_seg <= 0.040:
                r, g, b = 236, 172, 62

            # Magnifying glass lens ring & glass tint.
            ld = math.hypot(x - 0.62, y - 0.62)
            if 0.145 <= ld <= 0.195:
                r, g, b = 236, 172, 62
            elif ld < 0.145:
                r = int(r * 0.72 + 235 * 0.28)
                g = int(g * 0.80 + 250 * 0.20)
                b = int(b * 0.82 + 252 * 0.18)

            off = (py * size + px) * 4
            buf[off] = r
            buf[off + 1] = g
            buf[off + 2] = b
            buf[off + 3] = a
    return encode_png(size, size, bytes(buf))


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    out_dir = root / "gui" / "src-tauri" / "icons"
    out_dir.mkdir(parents=True, exist_ok=True)

    rendered = {s: render_icon(s) for s in (16, 32, 64, 128, 256, 512, 1024)}
    (out_dir / "icon.png").write_bytes(rendered[1024])
    write_icns(
        out_dir / "icon.icns",
        [
            (b"ic07", rendered[128]),
            (b"ic08", rendered[256]),
            (b"ic09", rendered[512]),
            (b"ic10", rendered[1024]),
        ],
    )
    write_ico(
        out_dir / "icon.ico",
        [(s, rendered[s]) for s in (16, 32, 64, 128, 256)],
    )
    print(f"generated icons in {out_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
