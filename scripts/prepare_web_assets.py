#!/usr/bin/env python3
"""Prepare a compact assets/ directory for the GitHub Pages WASM build.

Copies runtime-needed fonts, models, shaders and foliage cards, and resizes
the 27 runtime-used Poly Haven JPEG textures to match the web resolution budget
(reducing total download from ~102 MB to ~10 MB).
"""

import io
import json
from pathlib import Path
import shutil
import struct
import sys
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC_ASSETS = ROOT / "assets"
DST_ASSETS = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist" / "assets"

COPY_DIRS = [
    "audio",
    "fonts",
    "models",
    "shaders",
    "textures/trees/cards",
]

# Heavy GLB models whose embedded textures should be downscaled/recompressed for web.
# (relative path under assets/, max texture dimension, jpeg quality for opaque textures)
OPTIMIZE_GLBS = [
    ("models/lamps/park_lantern.glb", 512, 82),
    ("models/lamps/city_street_lamp.glb", 512, 82),
    ("models/cat.glb", 512, 82),
]

# (relative path under assets/, target square resolution, jpeg quality)
RESIZE_JPGS = [
    # Terrain 5-layer texture arrays (albedo 1024, normal/arm 512)
    *[
        (f"textures/{layer}/diff.jpg", 1024, 82)
        for layer in ["leafy_grass", "dirt_floor", "aerial_rocks_02", "coast_sand_01", "snow_02"]
    ],
    *[
        (f"textures/{layer}/{m}.jpg", 512, 82)
        for layer in ["leafy_grass", "dirt_floor", "aerial_rocks_02", "coast_sand_01", "snow_02"]
        for m in ["nor_gl", "arm"]
    ],
    # City asphalt (diff 512, normal/arm 256)
    ("textures/asphalt_02/diff.jpg", 512, 82),
    ("textures/asphalt_02/nor_gl.jpg", 256, 82),
    ("textures/asphalt_02/arm.jpg", 256, 82),
    # Tree bark & branches (diff 512, normal/arm 256)
    ("textures/trees/fir_tree_01/bark_diff.jpg", 512, 82),
    ("textures/trees/fir_tree_01/bark_nor_gl.jpg", 256, 82),
    ("textures/trees/fir_tree_01/bark_arm.jpg", 256, 82),
    ("textures/trees/pine_tree_01/bark_diff.jpg", 512, 82),
    ("textures/trees/pine_tree_01/bark_nor_gl.jpg", 256, 82),
    ("textures/trees/pine_tree_01/bark_arm.jpg", 256, 82),
    ("textures/trees/tree_small_02/branch_diff.jpg", 512, 82),
    ("textures/trees/tree_small_02/branch_nor_gl.jpg", 256, 82),
    ("textures/trees/tree_small_02/branch_arm.jpg", 256, 82),
]


def dir_size(p: Path) -> int:
    return sum(f.stat().st_size for f in p.rglob("*") if f.is_file())


def optimize_glb_textures(path: Path, max_dim: int, jpeg_quality: int) -> None:
    """Downscale and recompress embedded textures in a GLB file in-place."""
    raw = path.read_bytes()
    if len(raw) < 20 or raw[:4] != b"glTF":
        return
    json_len, json_type = struct.unpack_from("<I4s", raw, 12)
    if json_type != b"JSON":
        return
    gltf = json.loads(raw[20 : 20 + json_len].decode("utf-8"))
    bin_header_off = 20 + json_len
    if bin_header_off + 8 > len(raw):
        return
    bin_len, bin_type = struct.unpack_from("<I4s", raw, bin_header_off)
    if bin_type != b"BIN\x00":
        return
    old_bin = raw[bin_header_off + 8 : bin_header_off + 8 + bin_len]

    images = gltf.get("images", [])
    bvs = gltf.get("bufferViews", [])
    if not images or not bvs:
        return

    # Map bufferView index -> list of image dicts referencing it (skip if shared with accessors).
    accessor_bvs = {a["bufferView"] for a in gltf.get("accessors", []) if "bufferView" in a}
    img_by_bv: dict[int, list[dict]] = {}
    for img in images:
        bvi = img.get("bufferView")
        if bvi is not None and bvi not in accessor_bvs:
            img_by_bv.setdefault(bvi, []).append(img)

    new_bin = bytearray()
    for bvi, bv in enumerate(bvs):
        pad = (-len(new_bin)) % 4
        if pad:
            new_bin.extend(b"\x00" * pad)
        old_off = bv.get("byteOffset", 0)
        old_len = bv["byteLength"]
        chunk = old_bin[old_off : old_off + old_len]

        if bvi in img_by_bv:
            with Image.open(io.BytesIO(chunk)) as im:
                if im.mode == "P" and "transparency" in im.info:
                    im = im.convert("RGBA")
                w, h = im.size
                if max(w, h) > max_dim:
                    scale = max_dim / max(w, h)
                    im = im.resize(
                        (max(1, round(w * scale)), max(1, round(h * scale))),
                        Image.Resampling.LANCZOS,
                    )
                has_alpha = (
                    im.mode in ("RGBA", "LA")
                    and im.getchannel("A").getextrema()[0] < 255
                )
                buf = io.BytesIO()
                if has_alpha:
                    im.convert("RGBA").save(buf, format="PNG", optimize=True)
                    new_mime = "image/png"
                else:
                    im.convert("RGB").save(
                        buf, format="JPEG", quality=jpeg_quality, optimize=True
                    )
                    new_mime = "image/jpeg"
                compressed = buf.getvalue()
                if len(compressed) < len(chunk):
                    chunk = compressed
                    for img in img_by_bv[bvi]:
                        img["mimeType"] = new_mime

        bv["byteOffset"] = len(new_bin)
        bv["byteLength"] = len(chunk)
        new_bin.extend(chunk)

    bin_pad = (-len(new_bin)) % 4
    if bin_pad:
        new_bin.extend(b"\x00" * bin_pad)
    if gltf.get("buffers"):
        gltf["buffers"][0]["byteLength"] = len(new_bin)

    new_json = json.dumps(gltf, separators=(",", ":")).encode("utf-8")
    json_pad = (-len(new_json)) % 4
    if json_pad:
        new_json += b" " * json_pad

    total_len = 12 + 8 + len(new_json) + 8 + len(new_bin)
    out = bytearray()
    out.extend(struct.pack("<4sII", b"glTF", 2, total_len))
    out.extend(struct.pack("<I4s", len(new_json), b"JSON"))
    out.extend(new_json)
    out.extend(struct.pack("<I4s", len(new_bin), b"BIN\x00"))
    out.extend(new_bin)
    path.write_bytes(out)
    print(
        f"Optimized GLB {path.name}: {len(raw) / 1024:.0f} KB -> {len(out) / 1024:.0f} KB"
    )


def main() -> None:
    if DST_ASSETS.exists():
        shutil.rmtree(DST_ASSETS)
    DST_ASSETS.mkdir(parents=True, exist_ok=True)

    for rel in COPY_DIRS:
        src = SRC_ASSETS / rel
        dst = DST_ASSETS / rel
        shutil.copytree(src, dst)

    for rel, max_dim, quality in OPTIMIZE_GLBS:
        dst = DST_ASSETS / rel
        if dst.exists():
            optimize_glb_textures(dst, max_dim, quality)

    for rel, size, quality in RESIZE_JPGS:
        src = SRC_ASSETS / rel
        dst = DST_ASSETS / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        with Image.open(src) as im:
            im = im.convert("RGB")
            if im.size != (size, size):
                im = im.resize((size, size), Image.Resampling.LANCZOS)
            im.save(dst, format="JPEG", quality=quality, optimize=True)

    src_mb = dir_size(SRC_ASSETS) / (1024 * 1024)
    dst_mb = dir_size(DST_ASSETS) / (1024 * 1024)
    print(f"Prepared web assets: {src_mb:.1f} MB -> {dst_mb:.1f} MB ({DST_ASSETS})")


if __name__ == "__main__":
    main()
