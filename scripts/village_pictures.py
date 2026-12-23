#!/usr/bin/env python3
"""Render the village pictures of docs/images/village (run `cargo build --release -p village-demo`
first): every shot at 1280x720, then the side-by-side comparisons (bump off | on, dry | wet) and the
four times of day. Needs Pillow."""
import os, subprocess, sys, tempfile
from PIL import Image

EXE = os.path.abspath("target/release/village" + (".exe" if os.name == "nt" else ""))
OUT = sys.argv[1] if len(sys.argv) > 1 else "docs/images/village"


def shot(name, out, *extra, size="960x540"):
    subprocess.run([EXE, "--shot", name, "--out", out, "--size", size, *extra], check=True, stdout=subprocess.DEVNULL)
    return Image.open(os.path.join(out, name + ".png")).convert("RGB")


def grid(path, tiles, cols):
    w, h = tiles[0].size
    img = Image.new("RGB", (w * cols, h * ((len(tiles) + cols - 1) // cols)))
    for i, t in enumerate(tiles):
        img.paste(t, ((i % cols) * w, (i // cols) * h))
    img.save(os.path.join(OUT, path))


subprocess.run([EXE, "--shot", "all", "--out", OUT], check=True, stdout=subprocess.DEVNULL)
# The valley shots are daylight (blue sky, clouds); the streets, the square and the interiors are blue hour.
for name in ["aerial", "bridge", "mill", "stream", "vineyard", "vineyard-close", "barn", "castle", "abbey", "sky", "meadow", "street-eye", "corner", "courtyard", "hilltop", "tower", "arch", "stairs", "waterside", "steps", "footpath", "wallfoot"]:
    shot(name, OUT, "--sun", "38", size="1280x720").close()
with tempfile.TemporaryDirectory() as t:
    shot("square", t, "--weather", "snow", size="1280x720").save(os.path.join(OUT, "square-snow.png"))
    for name, file in [("cobbles", "bump-cobbles.png"), ("roofs", "bump-roofs.png"), ("wall", "bump-wall.png")]:
        grid(file, [shot(name, t, "--no-bump"), shot(name, t)], 2)
    grid("ssr-off-on.png", [shot("cobbles", t, "--weather", "wet", "--ssr", "0"), shot("cobbles", t, "--weather", "wet")], 2)
    shot("aerial", t, "--sun", "3", "--azimuth", "242", "--shafts", "0.8", size="1280x720").save(os.path.join(OUT, "aerial-shafts.png"))
    grid("cloud-shadow-off-on.png", [shot("aerial", t, "--sun", "38", "--cloud-shadow", "0"), shot("aerial", t, "--sun", "38")], 1)
    grid("props-off-on.png", [shot("clutter", t, "--props", "0"), shot("clutter", t)], 2)
    shot("puddles", t, "--weather", "wet", "--sun", "8", size="1280x720").save(os.path.join(OUT, "puddles.png"))
    grid("wet-dry-cobbles.png", [shot("cobbles", t), shot("cobbles", t, "--weather", "wet")], 2)
    grid("times-of-day.png", [
        shot("street", t, "--sun", "8", "--azimuth", "340"),
        shot("street", t, "--sun", "38"),
        shot("street", t, "--sun", "8"),
        shot("street", t, "--sun", "-1.2"),
    ], 2)
