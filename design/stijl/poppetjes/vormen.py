"""Tien vormen voor de poppetjes: verhoudingen en silhouet, niet kleding of kleur.

Elke vorm is een lijstje maten in ontwerppixels. Het poppetje wordt van blokken
gebouwd zoals in ds_eng.figure, maar hoofd, romp, armen en benen mogen hier
afgeronde hoeken (trapjes), een taps lijf, een nek of een jurk zonder benen hebben.
Uitvoer gaat naar poppetjes/uit/. Draaien vanuit design/stijl:

    python3 poppetjes/vormen.py
"""
import os, sys, json
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from PIL import Image, ImageOps
import blk2
from blk2 import cube, finish, shadow, tones, chair, S
from eng import Layer, Canvas, P, sub, hx, mix, shade, light, INK, WHITE
from ds_eng import flat_order, flat_point, flat_cube, armchair, SKIN

UIT = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'uit')
os.makedirs(UIT, exist_ok=True)

PAL = {'blauw': '#3A6AB0', 'terra': '#D85A40', 'hemel': '#8ADCF0', 'denim': '#4A4A8A', 'hout': '#B07A50',
       'oranje': '#F0A030', 'blad': '#3FA85A', 'metaal': '#3A3550', 'room': '#F6EBD8'}
C = {k: hx(v) for k, v in PAL.items()}
V = dict(lt=0.28, dk=0.34, ol='ink', fabric=C['blauw'], fabric2=C['terra'], wood=C['hout'], accent=C['oranje'],
         metal=C['metaal'], floor=(hx('#C8D8E8'), hx('#B8CADC')), bg=hx('#FFF8EC'))

# Alle poppetjes dragen hetzelfde, zodat alleen de vorm verschilt.
LOOK = dict(skin=SKIN[1], top=C['hemel'], bottom=C['denim'], shoes=hx('#3A3550'), haircol=hx('#5A3A28'))


def vorm(**k):
    d = dict(leg=9, lw=4, gap=1, ld=3, shoe=1.5, shoeh=3, sw=None,
             tor=12, twb=6.5, twt=6.5, tdb=4, tdt=4, tround=0,
             neck=0, nw=2,
             arm=9, aw=3, hand=3, armgap=0, float_hands=False,
             hw=10, hy=9.5, hh=19, round=0, roundtop=None,
             ey=0.55, es=3.5, eye='groot', robe=False, bean=False)
    d.update(k)
    if d['roundtop'] is None: d['roundtop'] = d['round']
    return d


VORMEN = [
    ('nu', 'Grote koppen (nu)', 'Het poppetje van nu, ter vergelijking: een groot kubushoofd op een klein lijf.',
     vorm()),
    ('knikker', 'Knikker', 'Een rond hoofd zo groot als het lijf, korte beentjes. Zacht en schattig, en kleiner dan nu.',
     vorm(leg=6, lw=3.5, tor=9, twb=4.5, twt=4.5, tdb=3.5, tdt=3.5, tround=1, arm=7, aw=2.5, hand=2.5,
          hw=9.5, hy=9, hh=18, round=3, ey=0.5)),
    ('slank', 'Slank', 'Echte verhoudingen: klein hoofd, nek, lange benen. Volwassener, past bij een 16+-publiek.',
     vorm(leg=17, lw=3.5, gap=1, tor=15, twb=5, twt=6.5, tdb=3.5, tdt=3.5, neck=2, nw=2, arm=14, aw=2.5,
          hand=2.5, hw=6, hy=6, hh=12, round=1, es=2.5, eye='klein')),
    ('pion', 'Pion', 'Geen benen: een klokvormig lijf met losse handjes, als een speelstuk op een bord.',
     vorm(robe=True, leg=0, tor=21, twb=8, twt=4.5, tdb=6.5, tdt=3.5, float_hands=True, hand=3,
          hw=7.5, hy=7.5, hh=15, round=2, es=3, shoe=2.5)),
    ('peer', 'Peer', 'Smalle schouders, breed onderlijf, korte benen. Knus en stevig, valt goed op in een kamer.',
     vorm(leg=6, lw=4, tor=15, twb=8, twt=4.5, tdb=5, tdt=3.5, arm=10, aw=2.5, hand=2.5,
          hw=7.5, hy=7, hh=14, round=1, es=3)),
    ('schouders', 'Brede schouders', 'Een V-lijf met grote handen en een middelgroot hoofd. Stoer en duidelijk bij het zwaaien.',
     vorm(leg=12, lw=3.5, tor=15, twb=4.5, twt=8.5, tdb=3.5, tdt=4.5, arm=14, aw=3.5, hand=4,
          hw=7, hy=7, hh=14, round=0, es=3)),
    ('stokje', 'Stokje', 'Dunne lange armen en benen onder een vierkant hoofd. Grappig en makkelijk te lezen.',
     vorm(leg=18, lw=2, gap=2.5, tor=13, twb=3.5, twt=3.5, tdb=2.5, tdt=2.5, arm=16, aw=1.5, hand=2.5,
          hw=8, hy=8, hh=16, round=0, shoe=2, sw=3)),
    ('plat', 'Plat en breed', 'Een breed, laag hoofd op een gedrongen lijf. Het kleinste poppetje, laat veel kamer zien.',
     vorm(leg=5, lw=5, gap=0.5, tor=9, twb=7.5, twt=7.5, tdb=4.5, tdt=4.5, arm=7, aw=3, hand=3,
          hw=11.5, hy=7.5, hh=11, round=2, ey=0.5, es=5)),
    ('eitje', 'Eitje', 'Een hoog, ovaal hoofd op een klein lijf. Opvallend silhouet, veel ruimte voor kapsels en hoeden.',
     vorm(leg=8, lw=3, tor=9, twb=4.5, twt=4.5, tdb=3, tdt=3, arm=8, aw=2.5, hand=2.5,
          hw=7, hy=7, hh=21, round=2, roundtop=4, ey=0.45, es=2.5)),
    ('klompvoet', 'Klompvoet', 'Grote schoenen en grote handen aan dunne ledematen, als een tekenfilm. Lopen ziet er vrolijk uit.',
     vorm(leg=8, lw=2.5, gap=1.5, shoe=5, shoeh=4, sw=5.5, tor=10, twb=5.5, twt=5.5, tdb=3.5, tdt=3.5, tround=1,
          arm=10, aw=2, hand=4.5, hw=8.5, hy=8, hh=16, round=2)),
    ('boontje', 'Boontje', 'Hoofd en lijf zijn één boon, met stompjes als armen en benen. Heel eigen, simpel en rond.',
     vorm(bean=True, leg=4, lw=3, gap=1.5, tor=30, twb=8, twt=8, tdb=6.5, tdt=6.5, round=3, arm=5, aw=2.5, hand=0,
          hw=8, hy=6.5, hh=0, ey=0.72, es=3.5)),
]


def slices(x0, x1, y0, y1, h0, h1, rb, rt):
    """Een blok met afgeronde hoeken: de staande hoeken schuin afgesneden (een kruis van
    twee blokken) en boven en onder een trapje naar binnen. rb onder, rt boven, in pixels."""
    out = []
    def kruis(a0, a1, b0, b1, z0, z1, r):
        if z1 - z0 <= 0: return
        r = min(r, (a1 - a0) / 3, (b1 - b0) / 3)
        if r <= 0: out.append((a0, a1, b0, b1, z0, z1)); return
        # drie blokken die elkaar niet overlappen, in tekenvolgorde: links, midden, rechts
        out.append((a0, a0 + r, b0 + r, b1 - r, z0, z1)); out.append((a0 + r, a1 - r, b0, b1, z0, z1))
        out.append((a1 - r, a1, b0 + r, b1 - r, z0, z1))
    r = max(rb, rt)
    zb = h0 + (1 if rb else 0); zt = h1 - (max(1, round(rt * 0.6)) if rt else 0)
    if rb: kruis(x0 + rb, x1 - rb, y0 + rb, y1 - rb, h0, zb, rb)
    kruis(x0, x1, y0, y1, zb, zt, r)
    if rt:
        if rt >= 3:
            zm = zt + (h1 - zt) / 2
            kruis(x0 + rt / 2, x1 - rt / 2, y0 + rt / 2, y1 - rt / 2, zt, zm, rt)
            kruis(x0 + rt, x1 - rt, y0 + rt, y1 - rt, zm, h1, rt)
        else:
            kruis(x0 + rt, x1 - rt, y0 + rt, y1 - rt, zt, h1, rt)
    return out


def figuur(cv, fx, fy, A, view='schuin', back=False, look=LOOK):
    """view: 'schuin' (naar linksonder), 'voor' of 'zij' (naar links). back: van achteren."""
    o = (fx, fy); L = Layer(cv.w, cv.h)
    flat = view != 'schuin'; zij = view == 'zij'; voor = view == 'voor'
    if zij: back = False
    q = lambda v: v * S
    Y = lambda a, b: (q(-b), q(-a)) if back else (q(a), q(b))
    bx = []

    def cb(x0, x1, ya, yb, h0, h1, c):
        if x1 - x0 <= 0 or yb - ya <= 0 or h1 - h0 <= 0: return
        if not flat:
            y0, y1 = Y(ya, yb); cube(L, o, q(x0), q(x1), y0, y1, h0, h1, c, V); return
        if back: ya, yb = -yb, -ya
        bx.append((x0, x1, ya, yb, h0, h1, c) if voor else (-yb, -ya, x0, x1, h0, h1, c))

    sk, tp, pa, sh, hc = look['skin'], look['top'], look['bottom'], look['shoes'], look['haircol']
    breed = max(A['twb'], A['hw'], A['twt'] + A['aw'])
    shadow(cv, fx, fy, max(9, breed * 1.25), max(4, breed * 0.5), V)
    leg = A['leg']; lw = A['lw']; g = A['gap'] / 2; sw = A['sw'] or lw
    # benen en schoenen
    if not A['robe']:
        for sx in (-1, 1):
            x0 = -g - lw if sx < 0 else g
            cb(x0, x0 + lw, -A['ld'], A['ld'], A['shoeh'], max(leg, A['shoeh']), pa)
            sx0 = x0 + (lw - sw) / 2 + (-0.5 * (sw - lw) * sx if sw > lw else 0)
            cb(sx0, sx0 + sw, -A['ld'], A['ld'] + A['shoe'], 0, A['shoeh'], sh)
    else:
        for sx in (-1, 1):
            x0 = -3.5 if sx < 0 else 0.5
            cb(x0, x0 + 3, -2, A['tdb'] + A['shoe'] - 1, 0, 2, sh)
    # romp: taps in plakjes
    tor = A['tor']; h0 = 1 if A['robe'] else leg
    if A['bean']:
        h0 = leg; hb = h0 + tor; cut = h0 + tor * 0.38
        for (a0, a1, b0, b1, z0, z1) in slices(-A['twb'], A['twb'], -A['tdb'], A['tdb'], h0, hb, 1, A['round']):
            # onderste deel kleding, bovenste deel huid met haar
            if z1 <= cut: cb(a0, a1, b0, b1, z0, z1, tp)
            else: cb(a0, a1, b0, b1, max(z0, cut), z1, sk); cb(a0, a1, b0, b1, z0, min(z1, cut), tp) if z0 < cut else None
        for (a0, a1, b0, b1, z0, z1) in slices(-A['twb'] - 0.5, A['twb'] + 0.5, -A['tdb'] - 0.5, A['tdb'] + 0.5, h0 + tor * 0.82, hb + 0.5, 0, A['round']):
            cb(a0, a1, b0, b1, z0, z1, hc)
        cb(-A['twb'] - 0.5, A['twb'] + 0.5, -A['tdb'] - 0.5, A['tdb'] - 3, h0 + tor * 0.55, h0 + tor * 0.82, hc)
        face_h0, face_hh, hw, hy = h0 + tor * 0.38, tor * 0.44, A['twb'], A['tdb']
    else:
        n = max(1, int(tor // 3)) if A['twb'] != A['twt'] or A['tdb'] != A['tdt'] else 1
        for i in range(n):
            t = (i + 0.5) / n; w = A['twb'] + (A['twt'] - A['twb']) * t; d = A['tdb'] + (A['tdt'] - A['tdb']) * t
            z0 = h0 + tor * i / n; z1 = h0 + tor * (i + 1) / n
            r = A['tround'] if i == n - 1 else 0
            for (a0, a1, b0, b1, za, zb) in slices(-w, w, -d, d, z0, z1, 0, r): cb(a0, a1, b0, b1, za, zb, tp if not A['robe'] or i >= n * 0.45 else pa)
    top = h0 + tor
    # armen
    tw = A['twt']; aw = A['aw']; arm = A['arm']; hd = A['hand']
    for sx in (-1, 1):
        x0 = -tw - aw - A['armgap'] if sx < 0 else tw + A['armgap']
        if A['float_hands']:
            hz = h0 + tor * 0.4; w = A['twb'] + (A['twt'] - A['twb']) * 0.45; d = A['tdb'] + (A['tdt'] - A['tdb']) * 0.45
            hx0 = -w - 0.5 if sx < 0 else w + 0.5 - hd
            cb(hx0, hx0 + hd, d - 1, d + 1.5, hz, hz + hd, sk)
            continue
        if A['bean']:
            hz = h0 + tor * 0.3
            xb = -A['twb'] - aw if sx < 0 else A['twb']
            cb(xb, xb + aw, -1.5, 1.5, hz, hz + arm, tp); cb(xb, xb + aw, -1.5, 1.5, hz - 2.5, hz, sk)
            continue
        # hangt de arm langs een lijf dat onderaan breder is, dan komt hij ervoor
        dv = max(aw / 2 + 0.5, A['tdb'] + 0.3) if A['twb'] > A['twt'] + 0.4 else aw / 2 + 0.5
        cb(x0, x0 + aw, -aw / 2 - 0.5, dv, top - arm, top, tp)
        hx0 = x0 + (aw - hd) / 2
        cb(hx0, hx0 + hd, dv - hd, dv, top - arm - hd, top - arm, sk)
    # nek en hoofd
    if not A['bean']:
        if A['neck']: cb(-A['nw'], A['nw'], -A['nw'], A['nw'], top, top + A['neck'] + 1, sk)
        h0 = top + A['neck']; hw, hy, hh = A['hw'], A['hy'], A['hh']; rb, rt = A['round'], A['roundtop']
        # het hoofd in twee helften: achter is haar vanaf de nek, voor is huid tot de haarlijn
        hl = h0 + hh * 0.72; bl = h0 + hh * 0.3; cut = -hy * 0.2
        for (a0, a1, b0, b1, z0, z1) in slices(-hw, hw, -hy, hy, h0, h0 + hh + 1.5, rb, rt):
            for (c0, c1, achter) in ((b0, min(b1, cut), True), (max(b0, cut), b1, False)):
                if c1 <= c0: continue
                g = bl if achter else hl
                if z0 < g: cb(a0, a1, c0, c1, z0, min(z1, g), sk)
                if z1 > g: cb(a0, a1, c0, c1, max(z0, g), z1, hc)
        face_h0, face_hh = h0, hh
    if flat:
        if zij and not back: cb(-1, 1, hy, hy + 1.2, face_h0 + face_hh * 0.36, face_h0 + face_hh * 0.46, sk)
        for b in flat_order(bx): flat_cube(L, o, b, V, 1.0)
    if not back:
        gezicht(L, o, A, view, sk, hc, hw, hy, face_h0, face_hh, max(A['round'], A['roundtop']))
    finish(cv, L, V, 'av')


def gezicht(L, o, A, view, sk, hc, hw, hy, h0, hh, r=0):
    klein = A['eye'] == 'klein' or hh < 13
    es = A['es']; ez = h0 + hh * A['ey']; mz = ez - max(4, hh * 0.28)
    if view == 'zij':
        FP = lambda x, h: flat_point(o, -(hy - 2 - r), hw, h)
        pts = [FP(0, ez)]
        m = flat_point(o, -(hy - 1 - r * 0.5), hw, mz)
    elif view == 'voor':
        FP = lambda x, h: flat_point(o, x, hy, h)
        pts = [FP(-es - 0.5, ez), FP(es - 0.5, ez)]
        m = FP(-0.5, mz)
    else:
        FP = lambda x, h: P(o, x * S, hy * S, h)
        pts = [FP(-es - 0.5, ez), FP(es - 0.5, ez)]
        m = FP(-0.5, mz)
    bc = shade(hc, 0.3)
    for p in pts:
        if klein:
            L.rect(p[0] - 1, p[1] - 2, 2, 3, INK); L.px(p[0] - 1, p[1] - 2, WHITE)
            L.rect(p[0] - 1, p[1] - 4, 3, 1, bc)
        else:
            L.rect(p[0] - 2, p[1] - 3, 4, 4, WHITE); L.rect(p[0] - 1, p[1] - 2, 2, 3, INK); L.px(p[0] - 1, p[1] - 2, WHITE)
            L.rect(p[0] - 2, p[1] - 5, 4, 1, bc)
        if not klein: L.rect(p[0] - 3, p[1] + 2, 2, 1, mix(sk, hx('#F07A7A'), 0.45))
    mc = shade(sk, 0.5)
    if view == 'zij':
        L.px(m[0] - 1, m[1], mc); L.px(m[0], m[1], mc)
    else:
        L.px(m[0] - 2, m[1] - 1, mc); L.rect(m[0] - 1, m[1], 3, 1, mc); L.px(m[0] + 2, m[1] - 1, mc)


def los(A, view, back, W=64, H=96):
    cv = Canvas(W, H, (0, 0, 0)); cv.im = Image.new('RGBA', (W, H), (0, 0, 0, 0)); cv.p = cv.im.load()
    figuur(cv, W // 2, H - 10, A, view, back)
    return cv.im


RICHTINGEN = [('voor', False, False, 'voor'), ('schuin', False, False, 'schuin voor'), ('zij', False, False, 'opzij'),
              ('schuin', True, True, 'schuin achter'), ('voor', True, False, 'achter')]


def vel_richtingen(A, path, scale=3):
    step = 60; W = step * len(RICHTINGEN) + 10; H = 76
    cv = Canvas(W, H, V['bg'])
    for i, (view, back, spiegel, _) in enumerate(RICHTINGEN):
        im = los(A, view, back, 64, H)
        if spiegel: im = ImageOps.mirror(im)
        cv.im.alpha_composite(im, (5 + i * step + (step - 64) // 2, 0))
    cv.p = cv.im.load(); cv.save(path, scale)


def vel_kamer(A, path, scale=3):
    """Het poppetje tussen een stoel en een fauteuil, op drie tegels."""
    W, H = 200, 140; cv = Canvas(W, H, V['bg']); o = (84, 46)
    Fl = Layer(W, H)
    for i in range(3):
        for j in range(2):
            a = P(o, i, j); Fl.poly([a, P(o, i + 1, j), P(o, i + 1, j + 1), P(o, i, j + 1)], V['floor'][(i + j) % 2])
    cv.put(Fl)
    def fig(x, y, view):
        p = P(o, x, y); figuur(cv, p[0], p[1], A, view)
    stuk = [(1.0, lambda: chair(cv, o, 0, 0, V)), (2.0, lambda: fig(1.5, 0.5, 'schuin')),
            (3.0, lambda: armchair(cv, o, 2, 0, V)), (2.1, lambda: fig(0.5, 1.5, 'voor'))]
    for _, f in sorted(stuk, key=lambda t: t[0]): f()
    cv.save(path, scale)


def vel_rij(path, scale=3):
    """Alle vormen naast elkaar, even groot getekend, met een stoel als maat."""
    step = 46; W = step * (len(VORMEN) + 1) + 30; H = 86
    cv = Canvas(W, H, V['bg'])
    o = (30, H - 30)
    Fl = Layer(W, H)
    cv.put(Fl)
    cvc = Canvas(80, 80, (0, 0, 0)); cvc.im = Image.new('RGBA', (80, 80), (0, 0, 0, 0)); cvc.p = cvc.im.load()
    chair(cvc, (40, 30), 0, 0, V)
    cv.im.alpha_composite(cvc.im, (2, H - 80 - 4)); cv.p = cv.im.load()
    for i, (_, _, _, A) in enumerate(VORMEN):
        figuur(cv, 30 + step * (i + 1), H - 14, A, 'schuin')
    cv.save(path, scale)


if __name__ == '__main__':
    meta = []
    for key, naam, uitleg, A in VORMEN:
        vel_richtingen(A, os.path.join(UIT, f'{key}-richtingen.png'))
        vel_kamer(A, os.path.join(UIT, f'{key}-kamer.png'))
        meta.append(dict(key=key, naam=naam, uitleg=uitleg))
    vel_rij(os.path.join(UIT, 'alle-vormen.png'))
    json.dump(meta, open(os.path.join(UIT, 'vormen.json'), 'w'), ensure_ascii=False, indent=1)
    print('ok', len(meta))
