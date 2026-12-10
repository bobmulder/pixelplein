"""Vellen van ronde 4 (ds_obj4.py): elk voorstel in rust en in gebruik.

Draaien vanuit deze map, met Pillow geïnstalleerd:

    python3 ds_render4.py

Uitvoer: ds/obj4-*.png per stuk en ds/ronde4.png als overzicht.
"""
import os
from PIL import Image, ImageDraw, ImageFont
from ds_render import V, C, H
from ds_eng import cell
from ds_obj4 import *

V = dict(V); V.update({k: C[k] for k in ('roze', 'hemel', 'geel', 'violet', 'groen', 'terra')})
VL = dict(V, floor=(H('#D8D0E8'), H('#CCC4DE')), cellbg=H('#F8F5FC'))

cat = [
    ('Kauwgomautomaat', kauwgomautomaat, 1, 1),
    ('Draairad', draairad, 1, 1),
    ('Zandloper', zandloper, 1, 1),
    ('Scorebord', scorebord, 2, 1),
    ('Spaarvarken', spaarvarken, 1, 1),
    ('Draaimolen', draaimolen, 2, 2),
    ('Microfoon', microfoon, 1, 1),
    ('Passpiegel', passpiegel, 1, 1),
    ('Spelletjestafel', spelletjestafel, 1, 1),
    ('Dierenmand', dierenmand, 1, 1),
]

os.makedirs('ds', exist_ok=True)
FONT = '../../assets/fonts/PixelifySans.ttf'
paden = []
for i, (n, f, w, d) in enumerate(cat):
    rij = []
    for s in (0, 1):
        fn = f'ds/obj4-{i:02d}-{s}.png'
        cell(VL, lambda cv, o, x, y, V, f=f, s=s: f(cv, o, x, y, V, s), w, d, fn, W=200, H=200)
        rij.append(fn)
    paden.append((n, rij))

# Overzicht: vijf rijen van twee voorstellen, elk in rust en in gebruik.
cw, ch = 600, 600
kop = 70
im = Image.new('RGB', (cw*4, (ch+kop)*5), (248, 245, 252))
cw2 = cw
dr = ImageDraw.Draw(im)
ft = ImageFont.truetype(FONT, 44)
fs = ImageFont.truetype(FONT, 26)
for i, (n, rij) in enumerate(paden):
    r, k = divmod(i, 2)
    x0 = k*cw*2; y0 = r*(ch+kop)
    dr.text((x0+24, y0+14), f'{i+1}. {n}', fill=(43, 35, 64), font=ft)
    for j, fn in enumerate(rij):
        c = Image.open(fn).convert('RGB')
        bg = c.getpixel((0, 0))
        diff = Image.new('RGB', c.size, bg)
        from PIL import ImageChops
        bb = ImageChops.difference(c, diff).getbbox()
        c = c.crop(bb)
        f_ = min((cw-60)/c.width, (ch-80)/c.height, 2.0)
        f_ = max(1, int(f_*3))/3
        c = c.resize((int(c.width*f_), int(c.height*f_)), Image.NEAREST)
        im.paste(c, (x0+j*cw+(cw-c.width)//2, y0+kop+50+(ch-50-c.height)//2))
        dr.text((x0+j*cw+24, y0+kop+10), ('in rust', 'in gebruik')[j], fill=(106, 90, 122), font=fs)
im.save('ds/ronde4.png')
print('ok')
