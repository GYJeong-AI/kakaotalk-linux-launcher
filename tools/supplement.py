"""Flat 36-unit outlines for the Unicode 18 additions absent in Twemoji 17.
Copyright 2026 KakaoTalk Linux Launcher contributors. MIT license."""
from extend_fallback import layers, add_sequence

def shape(d, color):
    return f'<path fill="#{color}" d="{d}"/>'

def dot(x, y, r, color):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="#{color}"/>'

def add(font):
    ink, gold, orange, white = '283347','FFCB43','EF832D','FFFFFF'
    drawings = {
        0x1faeb: dot(18,18,16,gold) + dot(11,16,2,ink) + dot(24,16,2,ink)
        + shape('M16 2H21L17 7L21 9L14 15L16 10L12 8Z M10 28Q18 17 26 28Q18 24 10 28',ink),
        0x1facc: shape('M18 15Q-3 -5 3 15L7 20Q0 34 13 31L18 25L23 31Q36 34 29 20L33 15Q39 -5 18 15',ink)
        + shape('M15 18L6 14L5 7L14 13Z M15 21L10 20L7 27L12 28Z M21 18L30 14L31 7L22 13Z M21 21L26 20L29 27L24 28Z',orange)
        + shape('M17 19L13 4L18 12L23 4L19 19Z',ink)+dot(5,16,1,white)+dot(31,16,1,white),
        0x1fadd: shape('M5 24Q18 22 22 7C26 -3 37 4 33 15Q28 32 9 34C1 35 -1 26 5 24','428752')
        +shape('M4 27Q21 23 24 7Q25 4 28 5Q24 25 4 29','A0CB54')
        +''.join(dot(x,y,1.45,'275844') for x,y in [(12,30),(19,26),(26,21),(30,12)]),
        0x1f6d9: shape('M13 8H23L36 4V16L23 12H13L0 16V4Z','FFCF52')
        +shape('M12 8H24L28 33H8Z','DFE9EE')+shape('M7 8L18 1L29 8Z M8 14H28V17H8Z M10 22H26L27 27H9Z','DF4049')
        +shape('M12 8H15V14H12Z M21 8H24V14H21Z M15 29H21V34H15Z M4 33H32V36H4Z',ink),
        0x1fa8b: shape('M2 22L24 4L21 12L35 1L27 20L33 17L18 34Z','F24F30')
        +shape('M6 23L29 8L16 29Z',gold)+dot(11,25,9,'744B4C')+dot(9,22,3,'AA7760')+dot(15,27,2,'452D44'),
        0x1fa8c: shape('M2 23L23 2L35 14L16 33H12Z','F18FA8')+shape('M14 11L23 2L35 14L26 23Z','4599DA')
        +shape('M6 19L9 16L21 28L18 31Z','FFEFE5')+shape('M17 31H34V34H14Z','AEBAC7'),
        0x1fa8d: shape('M2 13Q3 -3 21 3Q33 8 23 24L8 30Q2 30 2 13','9ED7F7')
        +shape('M2 10L5 7L21 23L18 26Z M8 4L10 3L26 17L24 20Z M3 18L5 16L15 26L12 28Z M3 18L18 3L20 5L4 21Z M6 27L25 8L27 10L9 29Z','478EB2')
        +shape('M20 24L24 20L35 31L31 35Z','C37339')
    }
    rows={chr(cp):v for cp,v in drawings.items()}
    for cp in [0x1faf9,0x1fafa]:
        for i,color in enumerate(['FFCB43','F7DECE','EECB9E','D6A270','A26942','694635']):
            d=shape('M13 13H5Q-1 9 5 6H24Q33 6 33 16V26Q33 32 26 32H14Q9 32 10 27L8 24L9 20Q6 15 13 13',color)
            d+=shape('M12 13H24L22 15H11Z M9 19H22L20 21H9Z M10 25H21L19 27H10Z',ink)
            if cp==0x1fafa:
                d=f'<g transform="translate(36 0) scale(-1 1)">{d}</g>'
            rows[chr(cp)+(chr(0x1f3fa+i) if i else '')]=d
    for seq,drawing in rows.items():
        name="ktn18_"+"_".join(format(ord(c),'x') for c in seq)
        layers(font,f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 36">{drawing}</svg>',name)
        add_sequence(font,seq,name)
    font.setGlyphOrder(list(font["glyf"].glyphOrder))
    return rows.keys()
