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

WINTER = dict(V, floor=(H('#EEF4FA'), H('#E0EAF4')), cellbg=H('#F6FAFF'))

KEUKEN = dict(V, floor=(H('#E8E0D4'), H('#DCD2C4')), cellbg=H('#FBF7F0'))

LOS = dict(V, floor=(H('#D8D0E8'), H('#CCC4DE')), cellbg=H('#F8F5FC'))

KAMP = dict(V, floor=(H('#8CC070'), H('#80B464')), cellbg=H('#F0F6E6'))

FEEST = dict(V, floor=(H('#F4D8E4'), H('#ECCCDA')), cellbg=H('#FFF4F8'))

TUIN = dict(V, floor=(H('#9AD07A'), H('#8CC46C')), cellbg=H('#F0F8E8'))

SPORT = dict(V, floor=(H('#E8C898'), H('#DCBC8A')), cellbg=H('#FBF4EA'))

RUIMTE = dict(V, floor=(H('#3A3458'), H('#332D50')), cellbg=H('#ECEAF6'))

SPEEL = dict(V, floor=(H('#9AD07A'), H('#8CC46C')), cellbg=H('#F3F8E8'))

cat = [
    ('ligstoel', deck_chair, 1, 2, STRAND), ('zandkasteel', sandcastle, 1, 1, STRAND),
    ('surfplank', surfboard, 1, 1, STRAND), ('strandbal', beach_ball, 1, 1, STRAND),
    ('emmertje', bucket, 1, 1, STRAND), ('ijskar', ice_cart, 1, 1, STRAND),
    ('sneeuwpop', snowman, 1, 1, WINTER), ('slee', sled, 1, 2, WINTER),
    ('open haard', fireplace, 2, 1, WINTER), ('cadeautjes', presents, 1, 1, WINTER),
    ('ski-rek', skis, 1, 1, WINTER), ('iglo', igloo, 2, 2, WINTER),
    ('schommel', swing, 1, 1, SPEEL), ('glijbaan', slide, 1, 2, SPEEL),
    ('wip', seesaw, 2, 1, SPEEL), ('zandbak', sandpit, 2, 2, SPEEL),
    ('ballenbak', ball_pit, 2, 2, SPEEL), ('trampoline', trampoline, 2, 2, SPEEL),
    ('eettafel', dining_table, 2, 1, KEUKEN), ('kookeiland', kitchen_island, 2, 1, KEUKEN),
    ('broodrooster', toaster, 1, 1, KEUKEN), ('magnetron', microwave, 1, 1, KEUKEN),
    ('vaatwasser', dishwasher, 1, 1, KEUKEN), ('pedaalemmer', pedal_bin, 1, 1, KEUKEN),
    ('discobal', disco_ball, 1, 1, LOS), ('fotohokje', photo_booth, 1, 1, LOS),
    ('hangmat', hammock, 2, 1, LOS), ('zitzak', beanbag, 1, 1, LOS),
    ('lavalamp', lava_lamp, 1, 1, LOS), ('staande klok', grandfather_clock, 1, 1, LOS),
    ('tent', tent, 2, 2, KAMP), ('kampvuur', campfire, 1, 1, KAMP),
    ('klapstoel', camp_chair, 1, 1, KAMP), ('koelbox', cool_box, 1, 1, KAMP),
    ('campinglamp', camp_lamp, 1, 1, KAMP), ('kano', canoe, 1, 2, KAMP),
    ('taart', cake, 1, 1, FEEST), ('confettikanon', confetti_cannon, 1, 1, FEEST),
    ('ballonnen', balloons, 1, 1, FEEST), ('buffettafel', buffet, 2, 1, FEEST),
    ('pinata', pinata, 1, 1, FEEST), ('springkussen', bouncy_castle, 2, 2, FEEST),
    ('barbecue', barbecue, 1, 1, TUIN), ('sproeier', sprinkler, 1, 1, TUIN),
    ('vijver', pond, 2, 2, TUIN), ('vogelhuisje', birdhouse, 1, 1, TUIN),
    ('kruiwagen', wheelbarrow, 1, 1, TUIN), ('tuinkabouter', gnome, 1, 1, TUIN),
    ('basketbalpaal', hoop, 1, 1, SPORT), ('boksbal', punching_bag, 1, 1, SPORT),
    ('hometrainer', exercise_bike, 1, 1, SPORT), ('pingpongtafel', ping_pong, 2, 1, SPORT),
    ('voetbaldoel', goal, 2, 1, SPORT), ('halters', weights, 1, 1, SPORT),
    ('raket', rocket, 1, 1, RUIMTE), ('telescoop', telescope, 1, 1, RUIMTE),
    ('robot', robot, 1, 1, RUIMTE), ('ufo', ufo, 1, 1, RUIMTE),
    ('meteoriet', meteorite, 1, 1, RUIMTE), ('ruimtepak', space_suit, 1, 1, RUIMTE),
]

os.makedirs('ds', exist_ok=True)
items = []
for i, (n, f, w, d, VV) in enumerate(cat):
    fn = f'ds/obj3-{i:02d}.png'; cell(VV, f, w, d, fn, W=200, H=180); items.append((n, fn, w, d))
json.dump(items, open('ds/meta3.json', 'w'), ensure_ascii=False)
print('ok')
