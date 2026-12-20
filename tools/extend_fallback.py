"""Import only previously missing Twemoji 17 artwork, never untrusted XML.

The input is the hash-pinned release archive. Do not extract its paths.
Graphics by Twitter, Jason Sofonia, Justine De Caires and contributors,
CC BY 4.0. See licenses/NOTICE.md.
"""
import hashlib
import tarfile
from fontTools.ttLib.tables.C_P_A_L_ import Color
from fontTools.ttLib.tables.C_O_L_R_ import LayerRecord
from fontTools.ttLib.tables.otTables import Ligature
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.svgLib.path import parse_path
from picosvg.svg import SVG
from PIL import ImageColor
from audit_font import need

ARCHIVE="a0855654b633045ae2337537e77f1bb4361162f7fcd910e613eaab1d6d9c5fca"

def add_sequence(font,seq,name):
    if len(seq)==1:
        need(ord(seq) not in font.getBestCmap(),"would overwrite an existing scalar")
        for t in font["cmap"].tables:
            if t.isUnicode() and (t.format==12 or t.format==4 and ord(seq)<65536):
                t.cmap[ord(seq)]=name
        return
    cmap=font.getBestCmap()
    rules=font["GSUB"].table.LookupList.Lookup[0].SubTable[0].ligatures
    for spelling in dict.fromkeys((seq,seq.replace("\ufe0f",""))):
        first,*rest=[cmap[ord(ch)] for ch in spelling]
        need(rest,"empty ligature")
        items=rules.setdefault(first,[])
        need(not any(r.Component==rest for r in items),"duplicate substitution")
        alt=Ligature()
        alt.Component=rest
        alt.CompCount=len(rest)+1
        alt.LigGlyph=name
        items.append(alt)
        items.sort(key=lambda r:-len(r.Component))

def layers(font,svg,base):
    pic=SVG.fromstring(svg).topicosvg()
    pal=font["CPAL"].palettes[0]
    glyf=font["glyf"]
    scale=512/36
    records=[]
    def put(name,glyph):
        glyph.recalcBounds(glyf)
        glyf[name]=glyph
        font["hmtx"][name]=(512,glyph.xMin)
    for i,s in enumerate(pic.shapes()):
        pen=TTGlyphPen(None)
        parse_path(s.d,TransformPen(Cu2QuPen(pen,.35),(scale,0,0,-scale,0,448)))
        part=pen.glyph()
        if not part.numberOfContours:
            continue
        name=base+"L"+str(i)
        put(name,part)
        r,g,b=ImageColor.getrgb(s.fill)
        color=Color(b,g,r,round(255*s.opacity*s.fill_opacity))
        if color not in pal:
            pal.append(color)
        record=LayerRecord()
        record.name=name
        record.colorID=pal.index(color)
        records.append(record)
    need(records,"empty fallback")
    pen=TTGlyphPen(glyf)
    for record in records:
        pen.addComponent(record.name,(1,0,0,1,0,0))
    put(base,pen.glyph())
    font["CPAL"].numPaletteEntries=len(pal)
    font["COLR"].ColorLayers[base]=records

def extend(font,archive,items,source,own):
    need(hashlib.sha256(archive.read_bytes()).hexdigest()==ARCHIVE,"unexpected artwork archive")
    plus={}
    with tarfile.open(archive,"r:gz") as tar:
        files={m.name:m for m in tar.getmembers() if m.isfile() and m.size<1024*1024}
        for seq in sorted(items,key=len):
            if seq in own:
                continue
            ids=source.indices(seq)
            if len(ids)==1 and source.tt.getGlyphName(ids[0]) in font["COLR"].ColorLayers:
                continue
            for s in dict.fromkeys([seq,seq.replace('\ufe0f','')]):
                stem="-".join(f"{ord(c):x}" for c in s)
                path="twemoji-17.0.3/assets/svg/"+stem+".svg"
                if path not in files:
                    continue
                svg=tar.extractfile(files[path]).read().decode("utf-8")
                name="tw17_"+stem.replace("-","_")
                layers(font,svg,name)
                add_sequence(font,seq,name)
                plus[seq]=name
                break
    font.setGlyphOrder(list(font["glyf"].glyphOrder))
    return plus

