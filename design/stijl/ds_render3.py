"""Vellen van ronde 3 (ds_obj3.py), naar ds/obj3-*.png.

Draaien vanuit deze map, met Pillow geïnstalleerd:

    python3 ds_render3.py
"""
import json, os
from ds_render import V, C, H
from ds_eng import cell
from ds_obj3 import *

V = dict(V); V.update({k: C[k] for k in ('roze', 'hemel', 'geel', 'violet', 'groen', 'terra')})
STRAND = dict(V, floor=(H('#F0DCA8'), H('#E8D098')), cellbg=H('#FFF6E0'))

cat = [
    ('ligstoel', deck_chair, 1, 2, STRAND), ('zandkasteel', sandcastle, 1, 1, STRAND),
    ('surfplank', surfboard, 1, 1, STRAND), ('strandbal', beach_ball, 1, 1, STRAND),
    ('emmertje', bucket, 1, 1, STRAND), ('ijskar', ice_cart, 1, 1, STRAND),
]

os.makedirs('ds', exist_ok=True)
items = []
for i, (n, f, w, d, VV) in enumerate(cat):
    fn = f'ds/obj3-{i:02d}.png'; cell(VV, f, w, d, fn, W=200, H=180); items.append((n, fn, w, d))
json.dump(items, open('ds/meta3.json', 'w'), ensure_ascii=False)
print('ok')
