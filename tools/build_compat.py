#!/usr/bin/env python3
"""Build KTN Color from hash-checked Twemoji sources and original supplements. See licenses/NOTICE.md."""
from fontTools.ttLib.tables._c_m_a_p import CmapSubtable
import argparse
from copy import deepcopy
from pathlib import Path
import hashlib
import json
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.reverseContourPen import ReverseContourPen
from fontTools.ttLib.tables.C_O_L_R_ import LayerRecord
from audit_font import ROOT, Face, need, standard

UPSTREAM="6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e"

from extend_fallback import extend, add_sequence

def keycap_forms(out):
    """Soften Qt's cross-font split without changing Nanum or the source string."""
    cmap=out.getBestCmap()
    glyf=out["glyf"]
    gs=out.getGlyphSet()
    layers=out["COLR"].ColorLayers
    ligs=out["GSUB"].table.LookupList.Lookup[0].SubTable[0].ligatures
    palette=out["CPAL"].palettes[0]
    need(out["head"].unitsPerEm==512 and str(palette[12])=="#3B88C3FF","keycap palette")
    # Qt can select this face for a standalone VS16 form. Use the original
    # positive contours, without the white-on-white or empty base glyph.
    for ch in "#*0123456789":
        base=cmap[ord(ch)]
        rule=ligs[base][0]
        need(rule.Component==[cmap[0xfe0f],cmap[0x20e3]],"unexpected keycap")
        stock=layers[rule.LigGlyph]
        need(stock[0].colorID==12 and len(stock)>1 and base not in layers
             and not glyf[base].numberOfContours,"unexpected standalone base")
        layers[base]=deepcopy(stock[1:])
        pen=TTGlyphPen(gs)
        for item in layers[base]:
            need(str(palette[item.colorID])=="#FFFFFFFF","missing keycap foreground")
            item.colorID=12
            pen.addComponent(item.name,(1,0,0,1,0,0))
        glyph=pen.glyph()
        glyph.recalcBounds(glyf)
        glyf[base]=glyph
        out["hmtx"][base]=(512,glyph.xMin)

    # Windows Qt default font merging lays out U+20E3 AFTER a Nanum digit
    # for unqualified forms. Keep the glyph class and GSUB ligatures intact.
    # Place a rounded stroke around Nanum's 606/1000-em advance. Leave
    # spacing for the next symbol when Qt splits consecutive keycaps.
    def box(pen,x0,y0,x1,y1,r):
        pen.moveTo((x0,y0+r))
        pen.lineTo((x0,y1-r))
        pen.qCurveTo((x0,y1),(x0+r,y1))
        pen.lineTo((x1-r,y1))
        pen.qCurveTo((x1,y1),(x1,y1-r))
        pen.lineTo((x1,y0+r))
        pen.qCurveTo((x1,y0),(x1-r,y0))
        pen.lineTo((x0+r,y0))
        pen.qCurveTo((x0,y0),(x0,y0+r))
        pen.closePath()
    cap=cmap[0x20e3]
    need(not glyf[cap].numberOfContours and cap not in layers,"unexpected keycap mark")
    pen=TTGlyphPen(None)
    box(pen,-344,-84,34,413,64)
    box(ReverseContourPen(pen),-321,-61,11,390,41)
    glyph=pen.glyph()
    glyph.recalcBounds(None)
    ink="short_keycap"
    need(ink not in glyf,"duplicate keycap ink")
    glyf[cap]=glyph
    glyf[ink]=deepcopy(glyph)
    out["hmtx"][ink]=out["hmtx"][cap]=(115,glyph.xMin)
    out.setGlyphOrder(list(glyf.glyphOrder))
    layers[cap]=[LayerRecord(ink,12)]

def prepare(upstream,archive,items):
    need(hashlib.sha256(upstream.read_bytes()).hexdigest()==UPSTREAM,"Incorrect Twemoji Mozilla source")
    src=Face(upstream)
    out=src.tt
    del out["FFTM"]
    out.recalcTimestamp=False
    out["head"].created=out["head"].modified=3800000000
    layers=out["COLR"].ColorLayers
    glyf=out["glyf"]
    # Empty base outlines can yield no ink under Qt on Wine, even when the
    # renderer reports the correct glyph ID. Reuse vector layers as components.
    gs=out.getGlyphSet()
    for base,parts in layers.items():
        if glyf[base].numberOfContours:
            continue
        pen=TTGlyphPen(gs)
        for layer in dict.fromkeys(n.name for n in parts):
            need(layer!=base,"recursive component")
            pen.addComponent(layer,(1,0,0,1,0,0))
        glyph=pen.glyph()
        glyph.recalcBounds(glyf)
        glyf[base]=glyph
        out["hmtx"][base]=(out["hmtx"][base][0],glyph.xMin)

    keycap_forms(out)
    # The Windows Qt shaper can consume FE0F before GSUB, e.g. 1 FE0F 20E3.
    # Preserve fully qualified ligatures and accept the same component list
    # without selectors. Never collapse a sequence to a bare digit or heart.
    for rules in out["GSUB"].table.LookupList.Lookup[0].SubTable[0].ligatures.values():
        seen={tuple(r.Component) for r in rules}
        for rule in rules.copy():
            short=tuple(n for n in rule.Component if n!="ufe0f")
            if not short or short in seen:
                continue
            alt=deepcopy(rule)
            alt.Component=list(short)
            alt.CompCount=len(short)+1
            rules.append(alt)
            seen.add(short)
        rules.sort(key=lambda r:-len(r.Component))
    # Legacy Twemoji uses generic kiss/couple glyphs for two selector-less
    # aliases, losing the specified people when Qt strips VS16. Derive aliases
    # from fully-qualified spellings, with a collision check.
    cmap=out.getBestCmap()
    ligs=out["GSUB"].table.LookupList.Lookup[0].SubTable[0].ligatures
    for seq in items:
        if "\ufe0f" not in seq or "\u200d" not in seq:
            continue
        ids=src.indices(seq)
        if len(ids)!=1 or not ids[0]:
            continue
        first,*rest=[cmap[ord(ch)] for ch in seq if ch!="\ufe0f"]
        for rule in ligs.get(first,[]):
            if rule.Component==rest:
                rule.LigGlyph=out.getGlyphName(ids[0])
    # The text-selector heart reuses the monochrome upstream contour.
    base=cmap[0x2764]
    glyf["heartText"]=deepcopy(glyf[base])
    out["hmtx"]["heartText"]=out["hmtx"][base]
    variation=CmapSubtable.newSubtable(14)
    variation.platformID=0
    variation.platEncID=5
    variation.language=0
    variation.cmap={}
    variation.uvsDict={0xfe0e:[(0x2764,"heartText")]}
    out["cmap"].tables.append(variation)
    out.setGlyphOrder(list(glyf.glyphOrder))
    names={0:"Modified Twemoji by Twitter and contributors (CC BY 4.0). Mozilla Foundation, Apache-2.0.",
           1:"KTN Color",2:"Regular",3:"KTNColor/0.4",4:"KTN Color",
           5:"Version 0.400",6:"KTNColor-Regular",
           13:"Twemoji artwork CC BY 4.0. Modified outlines and ligatures. See bundled notices.",
           14:"https://creativecommons.org/licenses/by/4.0/"}
    table=out["name"]
    for record in table.names:
        if record.nameID in names:
            record.string=names[record.nameID]
    for i,text in names.items():
        table.setName(text,i,3,1,0x0409)
    extra=extend(out,archive,items,src,{})
    from supplement import add
    add(out)
    return out,extra

def main():
    cli=argparse.ArgumentParser()
    cli.add_argument("twemoji",type=Path)
    cli.add_argument("standard",type=Path)
    cli.add_argument("artwork",type=Path)
    cli.add_argument("--out",type=Path,default=ROOT/"build/fonts")
    args=cli.parse_args()
    args.out.mkdir(parents=True,exist_ok=True)
    path=args.out/"KTNColor.ttf"
    items=[s for s,k in standard(args.standard.read_bytes()) if k=="fully-qualified"]
    font,extra=prepare(args.twemoji,args.artwork,items)
    font.save(path)
    compat=Face(path)
    for s,name in extra.items():
        need(compat.indices(s)==[compat.tt.getGlyphID(name)],"extended lookup "+s)
    need(compat.indices("❤︎")!=compat.indices("❤️"),"heart variants")
    colors=compat.tt["COLR"].ColorLayers
    groups={"supplement":[],"fallback":[],"twemoji17":[],"missing":[]}
    for s,kind in standard(args.standard.read_bytes()):
        if kind!="fully-qualified":
            continue
        ids=compat.indices(s)
        present=len(ids)==1 and compat.tt.getGlyphName(ids[0]) in colors
        key="supplement" if present and compat.tt.getGlyphName(ids[0]).startswith("ktn18_") else "twemoji17" if s in extra else "fallback" if present else "missing"
        groups[key].append(s)
    need(not groups["missing"], "missing "+repr(groups["missing"]))
    values={s.replace("\ufe0f",""):compat.indices(s) for s in items}
    spellings={}
    for seq,status in standard(args.standard.read_bytes()):
        if status=="component":
            continue
        glyph=compat.indices(seq)
        need(glyph==values[seq.replace("\ufe0f","")],"conflicting variant "+seq)
        need(len(glyph)==1 and glyph[0]!=0,"invalid glyph "+seq)
        spellings.setdefault(status,[]).append(seq)
    need(sum(map(len,spellings.values()))==5235,"incomplete Unicode 18 input set")
    (args.out/"spellings.json").write_text(json.dumps(spellings,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    print("shaped", {k:len(v) for k,v in spellings.items()})
    (args.out/"coverage.json").write_text(json.dumps(groups,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
    print(hashlib.sha256(path.read_bytes()).hexdigest(),path.name,{k:len(v) for k,v in groups.items()})

if __name__=="__main__":
    main()
