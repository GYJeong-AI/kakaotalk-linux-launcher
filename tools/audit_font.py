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

