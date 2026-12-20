#!/usr/bin/env python3
"""Build a separate OFL text-symbol face from the default Noto Emoji outlines."""
import argparse
import hashlib
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from variation_data import pairs

SOURCE="de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551"
# Exact overlap of the pinned NanumGothic Regular with Unicode 18 variation
# bases. Do not let fonts installed on the builder change this subset.
NANUM="#*0123456789©®‼™↔↕↖↗↘↙Ⓜ▶◀☎☝☯♀♂♠♣♥♨✖"

def build(source,records,target):
    if hashlib.sha256(source.read_bytes()).hexdigest()!=SOURCE:
        raise ValueError("expected Noto Emoji 3.002 from Google Fonts")
    src=TTFont(source,recalcTimestamp=False)
    chars=sorted(map(ord,set(records)-set(NANUM)))
    if len(chars)!=336 or len(NANUM)!=35:
        raise ValueError("unexpected Nanum overlap")
    font=FontBuilder(1000,isTTF=True)
    shapes={".notdef":TTGlyphPen(None).glyph(),"space":TTGlyphPen(None).glyph()}
    metrics={".notdef":(1000,0),"space":(250,0)}
    mapping={32:"space"}
    cm=src.getBestCmap()
    # getGlyphSet() with no location uses the original default weight 400.
    glyphs=src.getGlyphSet()
    for code in chars:
        name="symbol%04X"%code
        component=cm[code]
        if src["hmtx"][component][0]!=2600:
            raise ValueError("unexpected spacing")
        raw=DecomposingRecordingPen(glyphs)
        glyphs[component].draw(raw)
        pen=TTGlyphPen(None)
        raw.replay(TransformPen(pen,(.38,0,0,.38,6,48)))
        glyph=pen.glyph()
        glyph.recalcBounds(None)
        if (glyph.numberOfContours<=0 or not 0<=glyph.xMin<glyph.xMax<=1000
                or not -150<=glyph.yMin<glyph.yMax<=850):
            raise ValueError("invalid outline %x"%code)
        shapes[name]=glyph
        mapping[code]=name
        metrics[name]=(1000,glyph.xMin)
    font.setupGlyphOrder(list(shapes))
    font.setupCharacterMap(mapping,[(c,0xfe0e,None) for c in chars])
    font.setupGlyf(shapes)
    font.setupHorizontalMetrics(metrics)
    font.setupHorizontalHeader(ascent=850,descent=-150)
    font.setupNameTable({"familyName":"KTN Symbols","styleName":"Regular","fullName":"KTN Symbols",
        "uniqueFontIdentifier":"KTNSymbols/0.2","version":"Version 0.200","psName":"KTNSymbols-Regular",
        "copyright":src["name"].getDebugName(0),"licenseDescription":src["name"].getDebugName(13),
        "licenseInfoURL":src["name"].getDebugName(14)})
    font.setupOS2(sTypoAscender=850,sTypoDescender=-150,usWinAscent=850,usWinDescent=150,fsType=0,fsSelection=64)
    font.setupPost()
    font.font.recalcTimestamp=False
    font.font["head"].created=font.font["head"].modified=3800000000
    font.save(target)
    check=TTFont(target)
    if (check.getBestCmap()!=mapping or "COLR" in check or "GSUB" in check or "fvar" in check
            or not check["name"].getDebugName(13)):
        raise ValueError("unexpected text face")

if __name__=="__main__":
    cli=argparse.ArgumentParser()
    cli.add_argument("source",type=Path)
    cli.add_argument("variations",type=Path)
    cli.add_argument("--out",type=Path,required=True)
    args=cli.parse_args()
    build(args.source,pairs(args.variations.read_bytes()),args.out)
