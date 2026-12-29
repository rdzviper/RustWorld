#!/usr/bin/env python3
"""Prepare a compact assets/ directory for the GitHub Pages WASM build.

Copies runtime-needed fonts, models, shaders and foliage cards, and resizes
the 27 runtime-used Poly Haven JPEG textures to match the web resolution budget
(reducing total download from ~102 MB to ~10 MB).
"""

from pathlib import Path
import shutil
import sys
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC_ASSETS = ROOT / "assets"
DST_ASSETS = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist" / "assets"

COPY_DIRS = [
    "fonts",
    "models",
    "shaders",
    "textures/trees/cards",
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


def main() -> None:
    if DST_ASSETS.exists():
        shutil.rmtree(DST_ASSETS)
    DST_ASSETS.mkdir(parents=True, exist_ok=True)

    for rel in COPY_DIRS:
        src = SRC_ASSETS / rel
        dst = DST_ASSETS / rel
        shutil.copytree(src, dst)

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
