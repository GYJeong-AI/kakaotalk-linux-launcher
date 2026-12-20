#!/usr/bin/env python3
"""Count Unicode input spellings separately from designs and rendered glyphs."""
import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path
import uharfbuzz as hb
from fontTools.ttLib import TTFont
ROOT = Path(__file__).resolve().parents[1]

UNICODE18 = "8f3735cda1f92a779d78af67cf86066bb1f07143dc22f2ac29394d9bc57ab21a"

def need(predicate, why):
    if not predicate:
        raise ValueError(why)

def standard(raw):
    need(hashlib.sha256(raw).hexdigest() == UNICODE18, "Use emoji-test.txt for Unicode 18.0")
    for line in raw.decode("utf-8").splitlines():
        row = line.partition("#")[0].strip()
        if not row:
            continue
        codes, status = row.split(";")
        yield "".join(chr(int(c, 16)) for c in codes.split()), status.strip()

class Face:
    def __init__(self, path):
        self.tt = TTFont(path)
        self.hb = hb.Font(hb.Face(path.read_bytes()))
        self.cm = self.tt.getBestCmap()

    def indices(self, text):
        buf = hb.Buffer()
        buf.add_str(text)
        buf.guess_segment_properties()
        hb.shape(self.hb, buf)
        return [i.codepoint for i in buf.glyph_infos]

# Sequence order matches the first layer of each original drawing.
PUDDING = """🙂 😢 🩵 👩‍🔧 🐱 🌸 😀 ❤️ 🧡 💛 💚 💙 💜 🖤 🤎 🤍 🩷 🩶 👩🏻‍🔧 👩🏼‍🔧 👩🏽‍🔧 👩🏾‍🔧 👩🏿‍🔧 🇰🇷 1️⃣ 👨‍👩‍👧‍👦 👩 👩🏻 👩🏼 👩🏽 👩🏾 👩🏿 🔧 👨 👧 👦 🫫 🫹 🫹🏻 🫹🏼 🫹🏽 🫹🏾 🫹🏿 🫺 🫺🏻 🫺🏼 🫺🏽 🫺🏾 🫺🏿 🫌 🫝 🛙 🪋 🪌 🪍""".split()


def audit(corpus):
    fonts = ROOT / "assets"
    for filename, digest in [
        ("MilkPuddingCompat.ttf", "c841911e8e9b322d5ef6d9ebc8753f1db46ae7117ca6decf901e81d44eabf9b3"),
        ("PuddingSymbols.ttf", "cc2c2f5037b9c7eb208196161ffa52f0de1022a42b79f602cd3c63d456acb3de"),
    ]:
        need(hashlib.sha256((fonts / filename).read_bytes()).hexdigest() == digest, filename)
    face = Face(fonts / "MilkPuddingCompat.ttf")
    symbols = Face(fonts / "PuddingSymbols.ttf")
    need(face.tt["name"].getDebugName(1) == "Milk Pudding", "emoji name")
    need(symbols.tt["name"].getDebugName(1) == "Pudding Symbols", "symbol name")
    need(len(set(PUDDING)) == 55, "originals")
    observed = {}
    counts = Counter()
    layers = face.tt["COLR"].ColorLayers
    for text, status in standard(corpus.read_bytes()):
        if status == "component":
            continue
        gids = face.indices(text)
        need(len(gids) == 1 and gids[0] != 0, f"shaping {text!r}")
        name = face.tt.getGlyphName(gids[0])
        need(layers.get(name), f"no color {text!r}")
        counts[status] += 1
        if status == "fully-qualified" and layers[name][0].name.startswith("mp"):
            observed[text] = layers[name][0].name
    need(observed == {s: f"mp{i:03d}L0" for i, s in enumerate(PUDDING)}, "original layers")
    need(counts == {"fully-qualified": 3963, "minimally-qualified": 1029, "unqualified": 243}, "coverage")
    print(json.dumps(dict(counts, originals=len(observed)), sort_keys=True))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    audit(parser.parse_args().corpus)
