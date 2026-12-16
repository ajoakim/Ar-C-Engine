#!/usr/bin/env python3
"""Fetch CC0 PBR texture sets from Poly Haven (https://polyhaven.com, licence CC0-1.0) into
assets/photo/<name>/ (v1.19, ADR-0114).

    python scripts/fetch_polyhaven.py <out-dir> <local-name>=<polyhaven-id> ...

Per set: albedo.jpg (Diffuse, quality 88), normal.png (nor_gl, OpenGL +Y), orm.jpg (the `arm` map:
R occlusion, G roughness, B metallic, 4:4:4 quality 90), height.jpg (Displacement) and source.ron
(licence, source URL, author, retrieval date, polyhaven version hash). 1K only.
Needs Pillow. Writes nothing outside <out-dir>.
"""
import datetime, io, json, os, sys, urllib.request
from PIL import Image

# Smooth surfaces keep their normals at 512 px (the repository size budget, ADR-0114).
NORMAL_512 = ("plaster_", "ground_", "iron_", "timber_")

UA = {"User-Agent": "engine-asset-fetch/1.0"}


def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=60) as r:
        return r.read()


def main(out, pairs):
    today = datetime.date.today().isoformat()
    for pair in pairs:
        name, pid = pair.split("=")
        files = json.loads(get(f"https://api.polyhaven.com/files/{pid}"))
        info = json.loads(get(f"https://api.polyhaven.com/info/{pid}"))
        d = os.path.join(out, name)
        os.makedirs(d, exist_ok=True)
        pick = lambda k, f: files[k]["1k"][f]["url"]
        im = lambda url: Image.open(io.BytesIO(get(url)))
        im(pick("Diffuse", "jpg")).convert("RGB").save(f"{d}/albedo.jpg", quality=88, optimize=True)
        nor = im(pick("nor_gl", "png")).convert("RGB")
        if name.startswith(NORMAL_512):
            nor = nor.resize((512, 512), Image.LANCZOS)
        nor.save(f"{d}/normal.png", optimize=True)
        im(pick("arm", "jpg")).convert("RGB").save(f"{d}/orm.jpg", quality=90, subsampling=0, optimize=True)
        if "Displacement" in files:
            im(pick("Displacement", "jpg")).convert("L").save(f"{d}/height.jpg", quality=88, optimize=True)
        author = " and ".join(info["authors"])
        scale = info.get("scale", "")
        open(f"{d}/source.ron", "w", newline="\n").write(
            "(\n"
            f'    source_url: "https://polyhaven.com/a/{pid}",\n'
            '    licence: "CC0-1.0",\n'
            f'    author: "{author}",\n'
            f'    retrieved: "{today}",\n'
            f'    pack: "{pid}",\n'
            f'    scale_m: "{scale}",\n'
            ")\n"
        )
        print(name, pid, author, scale, sum(os.path.getsize(f"{d}/{f}") for f in os.listdir(d)) // 1024, "KB")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
