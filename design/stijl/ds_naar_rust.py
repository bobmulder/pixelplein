"""Zet het spul van het design system om in Rust voor de client.

Draait elke tekenfunctie uit ds_eng.py, blk2.py, ds_obj2.py en ds_obj3.py met een
nep-`cube` die de blokken opschrijft in plaats van ze te tekenen, en schrijft
ze als tabellen naar crates/client/src/spul_ds.rs. Zo tekent het spel
precies dezelfde blokken als de stijlgids. Losse pixels (vissen in het
aquarium, strepen op het whiteboard, het licht van de lantaarn) gaan niet
mee: die tekent de stijlgids niet als blok.

Draaien vanuit deze map, met Pillow geïnstalleerd:

    python3 ds_naar_rust.py
"""
import math, os
import blk2, ds_eng, ds_obj2, ds_obj3
from eng import hx, WHITE

H = hx
PAL = {'inkt': '#2B2340', 'room': '#F6EBD8', 'plint': '#6A5A7A', 'hout': '#B07A50', 'metaal': '#3A3550',
       'goud': '#E0B040', 'wit': '#F6F2EA', 'blauw': '#3A6AB0', 'terra': '#D85A40', 'oranje': '#F0A030',
       'roze': '#FF6A8A', 'hemel': '#8ADCF0', 'geel': '#FFD84A', 'violet': '#8A6AF0', 'groen': '#4AC07A',
       'blad': '#3FA85A', 'kastgroen': '#7AA89A'}
C = {k: H(v) for k, v in PAL.items()}
# Dezelfde waarden als ds_render.py en ds_render2.py.
V = dict(lt=0.28, dk=0.34, ol='ink', detail=True, furn='std',
         fabric=C['blauw'], fabric2=C['terra'], wood=C['hout'], accent=C['oranje'], metal=C['metaal'],
         gold=C['goud'], pot=C['terra'], leaf=C['blad'], shade=H('#FFF4D0'),
         books=[C['roze'], C['hemel'], C['geel'], C['violet'], C['groen']], pframe=H('#5A3E2B'),
         cabinet=C['kastgroen'], counter=C['wit'])
V.update({k: C[k] for k in ('roze', 'hemel', 'geel', 'violet', 'groen', 'terra')})

# Sleutel in spul.ron, tekenfunctie, breedte en lengte in tegels.
CAT = [
    ('fauteuil', ds_eng.armchair, 1, 1), ('salontafel', ds_eng.coffee_table, 2, 1),
    ('boekenkast', blk2.shelf, 2, 1), ('dressoir', ds_eng.dresser, 2, 1), ('tv-meubel', ds_eng.tv_stand, 2, 1),
    ('nachtkastje', ds_eng.nightstand, 1, 1), ('bureau', ds_eng.desk, 2, 1), ('keukenblok', ds_eng.kitchen, 2, 1),
    ('koelkast', ds_eng.fridge, 1, 1), ('barkruk', ds_eng.stool, 1, 1), ('cafetafel', ds_eng.cafe_table, 1, 1),
    ('bijzettafel', ds_eng.table_lamp_side, 1, 1), ('platenspeler', ds_eng.record_player, 1, 1),
    ('piano', ds_eng.piano, 2, 1), ('aquarium', ds_eng.aquarium, 2, 1), ('bad', ds_eng.bathtub, 2, 1),
    ('kapstok', ds_eng.coat_rack, 1, 1), ('prullenbak', ds_eng.bin_, 1, 1), ('radiator', ds_eng.radiator, 2, 1),
    ('arcadekast', ds_eng.arcade, 1, 1), ('grote-plant', ds_eng.plant_big, 1, 1),
    ('cactus', ds_eng.plant_cactus, 1, 1), ('palm', ds_eng.plant_palm, 1, 1),
    ('wc', ds_obj2.toilet, 1, 1), ('wastafel', ds_obj2.sink, 1, 1), ('douche', ds_obj2.shower, 1, 1),
    ('fornuis', ds_obj2.stove, 1, 1), ('hoge-kast', ds_obj2.tall_cabinet, 1, 1),
    ('archiefkast', ds_obj2.filing, 1, 1), ('waterkoeler', ds_obj2.water_cooler, 1, 1),
    ('printer', ds_obj2.printer, 1, 1), ('whiteboard', ds_obj2.whiteboard, 2, 1), ('bar', ds_obj2.bar, 2, 1),
    ('koffiemachine', ds_obj2.coffee_machine, 1, 1), ('jukebox', ds_obj2.jukebox, 1, 1),
    ('dj-tafel', ds_obj2.dj_table, 2, 1), ('speaker', ds_obj2.speaker, 1, 1),
    ('parkbank', ds_obj2.park_bench, 2, 1), ('lantaarn', ds_obj2.street_lamp, 1, 1),
    ('boom', ds_obj2.tree, 1, 1), ('struik', ds_obj2.bush, 1, 1), ('hek', ds_obj2.fence, 2, 1),
    ('fontein', ds_obj2.fountain, 2, 2), ('picknicktafel', ds_obj2.picnic, 2, 2),
    ('parasol', ds_obj2.parasol, 1, 1), ('schildersezel', ds_obj2.easel, 1, 1),
    ('wereldbol', ds_obj2.globe, 1, 1), ('dozen', ds_obj2.boxes, 1, 1), ('kerstboom', ds_obj2.xmas_tree, 1, 1),
    # Ronde 3: strand.
    ('ligstoel', ds_obj3.deck_chair, 1, 2), ('zandkasteel', ds_obj3.sandcastle, 1, 1),
    ('surfplank', ds_obj3.surfboard, 1, 1), ('strandbal', ds_obj3.beach_ball, 1, 1),
    ('emmertje', ds_obj3.bucket, 1, 1), ('ijskar', ds_obj3.ice_cart, 1, 1),
    # Ronde 3: winter.
    ('sneeuwpop', ds_obj3.snowman, 1, 1), ('slee', ds_obj3.sled, 1, 2),
    ('openhaard', ds_obj3.fireplace, 2, 1), ('cadeautjes', ds_obj3.presents, 1, 1),
    ('skirek', ds_obj3.skis, 1, 1), ('iglo', ds_obj3.igloo, 2, 2),
    # Ronde 3: speeltuin.
    ('schommel', ds_obj3.swing, 1, 1), ('glijbaan', ds_obj3.slide, 1, 2),
    ('wip', ds_obj3.seesaw, 2, 1), ('zandbak', ds_obj3.sandpit, 2, 2),
    ('ballenbak', ds_obj3.ball_pit, 2, 2), ('trampoline', ds_obj3.trampoline, 2, 2),
    # Ronde 3: keukenhoek.
    ('eettafel', ds_obj3.dining_table, 2, 1), ('kookeiland', ds_obj3.kitchen_island, 2, 1),
    ('broodrooster', ds_obj3.toaster, 1, 1), ('magnetron', ds_obj3.microwave, 1, 1),
    ('vaatwasser', ds_obj3.dishwasher, 1, 1), ('pedaalemmer', ds_obj3.pedal_bin, 1, 1),
    # Ronde 3: losse stukken.
    ('discobal', ds_obj3.disco_ball, 1, 1), ('fotohokje', ds_obj3.photo_booth, 1, 1),
    ('hangmat', ds_obj3.hammock, 2, 1), ('zitzak', ds_obj3.beanbag, 1, 1),
    ('lavalamp', ds_obj3.lava_lamp, 1, 1), ('staandeklok', ds_obj3.grandfather_clock, 1, 1),
    # Ronde 3: kamperen.
    ('tent', ds_obj3.tent, 2, 2), ('kampvuur', ds_obj3.campfire, 1, 1),
    ('klapstoel', ds_obj3.camp_chair, 1, 1), ('koelbox', ds_obj3.cool_box, 1, 1),
    ('campinglamp', ds_obj3.camp_lamp, 1, 1), ('kano', ds_obj3.canoe, 1, 2),
    # Ronde 3: feest.
    ('taart', ds_obj3.cake, 1, 1), ('confettikanon', ds_obj3.confetti_cannon, 1, 1),
    ('ballonnen', ds_obj3.balloons, 1, 1), ('buffettafel', ds_obj3.buffet, 2, 1),
    ('pinata', ds_obj3.pinata, 1, 1), ('springkussen', ds_obj3.bouncy_castle, 2, 2),
    # Ronde 3: tuin.
    ('barbecue', ds_obj3.barbecue, 1, 1), ('sproeier', ds_obj3.sprinkler, 1, 1),
    ('vijver', ds_obj3.pond, 2, 2), ('vogelhuisje', ds_obj3.birdhouse, 1, 1),
    ('kruiwagen', ds_obj3.wheelbarrow, 1, 1), ('tuinkabouter', ds_obj3.gnome, 1, 1),
    # Ronde 3: sport.
    ('basketbalpaal', ds_obj3.hoop, 1, 1), ('boksbal', ds_obj3.punching_bag, 1, 1),
    ('hometrainer', ds_obj3.exercise_bike, 1, 1), ('pingpongtafel', ds_obj3.ping_pong, 2, 1),
    ('voetbaldoel', ds_obj3.goal, 2, 1), ('halters', ds_obj3.weights, 1, 1),
    # Ronde 3: ruimte.
    ('raket', ds_obj3.rocket, 1, 1), ('telescoop', ds_obj3.telescope, 1, 1),
    ('robot', ds_obj3.robot, 1, 1), ('ufo', ds_obj3.ufo, 1, 1),
    ('meteoriet', ds_obj3.meteorite, 1, 1), ('ruimtepak', ds_obj3.space_suit, 1, 1),
    # Spaarpad en seizoen: niet te koop, alleen te verdienen.
    ('sneeuwbol', ds_obj3.snow_globe, 1, 1), ('ijsbeer', ds_obj3.polar_bear, 1, 1),
    ('sterrenlantaarn', ds_obj3.star_lantern, 1, 1), ('sneeuwvlokkleed', ds_obj3.snowflake_rug, 2, 2),
    ('pleinbeker', ds_obj3.trophy, 1, 1),
]


class NepLaag:
    """Een laag die niets tekent maar de blokken verzamelt."""
    def __init__(s, *_): s.pieces = []
    def __getattr__(s, _): return lambda *a, **k: None


class NepDoek:
    w = h = 0
    def __init__(s): s.groups = []
    def put(s, layer):
        if getattr(layer, 'pieces', None): s.groups.append(layer.pieces)


def nep_cube(L, o, x0, x1, y0, y1, h0, h1, c, V):
    L.pieces.append((x0, x1, y0, y1, h0, h1, tuple(c)))


def nep_finish(cv, L, V, kind='obj'):
    cv.put(L)


for m in (blk2, ds_eng, ds_obj2, ds_obj3):
    for name, fn in (('cube', nep_cube), ('finish', nep_finish), ('Layer', NepLaag)):
        if hasattr(m, name): setattr(m, name, fn)


def f(v):
    s = ('%.3f' % v).rstrip('0')
    return s + '0' if s.endswith('.') else s


def run(fn, w, l):
    cv = NepDoek(); fn(cv, (0, 0), 0, 0, V)
    out = []
    for g in cv.groups:
        ps = []
        for (x0, x1, y0, y1, h0, h1, c) in g:
            # Alles binnen de eigen tegels: de parasol steekt in de stijlgids
            # iets uit, in het spel zou dat over buren heen tekenen.
            x0, x1 = sorted((min(max(x0, 0), w), min(max(x1, 0), w)))
            y0, y1 = sorted((min(max(y0, 0), l), min(max(y1, 0), l)))
            ps.append((x0, x1, y0, y1, h0, h1, c))
        out.append(ps)
    return out


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    target = os.path.join(here, '..', '..', 'crates', 'client', 'src', 'spul_ds.rs')
    lines = ['//! Spul uit het design system "Grote koppen", als blokken.',
             '//!',
             '//! Gemaakt door `design/stijl/ds_naar_rust.py`; niet met de hand bijwerken.',
             '//! Elk blok is `(u0, u1, v0, v1, h0, h1, kleur)`: `u` langs de breedte en',
             '//! `v` langs de lengte in tegels, `h` in pixels boven de vloer, de kleur als',
             '//! `0xRRGGBB`. Elke groep krijgt een eigen omlijning.',
             '',
             '/// Een blok: `(u0, u1, v0, v1, h0, h1, kleur)`.',
             'pub type DsPiece = (f32, f32, f32, f32, f32, f32, u32);',
             '',
             '/// De blokken van spul `key`, of niets als het design system het niet kent.',
             'pub fn pieces(key: &str) -> Option<&\'static [&\'static [DsPiece]]> {',
             '    Some(match key {']
    tables = []
    tops = {}
    for key, fn, w, l in CAT:
        const = key.upper().replace('-', '_')
        lines.append('        "%s" => %s,' % (key, const))
        groups = run(fn, w, l)
        tops[key] = max(p[5] for g in groups for p in g)
        tables.append('#[rustfmt::skip]')
        tables.append('const %s: &[&[DsPiece]] = &[' % const)
        for g in groups:
            tables.append('    &[')
            for (x0, x1, y0, y1, h0, h1, c) in g:
                tables.append('        (%s, %s, %s, %s, %s, %s, 0x%02X%02X%02X),' % (
                    f(x0), f(x1), f(y0), f(y1), f(h0), f(h1), *c))
            tables.append('    ],')
        tables.append('];')
        tables.append('')
    lines += ['        _ => return None,', '    })', '}', ''] + tables
    with open(target, 'w') as fh:
        fh.write('\n'.join(lines).rstrip() + '\n')
    for key, top in tops.items():
        print('%-14s top %5.1f px = %d halve stappen' % (key, top, math.ceil(top / 16)))


if __name__ == '__main__':
    main()
