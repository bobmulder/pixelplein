"""Zwembad: schetsen voor het Buitenbad in de stijl Grote koppen.

Maakt drie vellen in zwembad/:
- bad.png: het hele bad, met kleedhokjes, springplank, rij, zwemmers en jury;
- figuren.png: gewone kleren, zwemkleding, zwemmen en de vier sprongen;
- spul.png: kleedhokje, springplank, ligbed en reddingsboei los.

Draaien vanuit deze map: python3 zwembad.py
"""
import os, math
from PIL import Image
from ds_render import V, C, H, look, Canvas, P
from ds_eng import figure, cube, finish, SKIN
from ds_obj2 import parasol, plant_palm
from eng import Layer, shade, light, mix, WHITE, INK

os.makedirs('zwembad', exist_ok=True)

WATER = H('#7AC3E5'); WATER2 = H('#8FD0EC'); GLANS = H('#D6F2FA'); DIEP = H('#4F8FE0')
TEGEL = (H('#F6F2EA'), H('#E4ECF2')); RAND = H('#FBF3E4')
BAD = dict(V, floor=TEGEL, bg=H('#FFF8EC'))
SINK = 7  # zo veel pixels ligt het water lager dan de rand

def swim(lk, kleur):
    """Zwemkleding: één stuk in de lichaamskleur, blote armen en benen."""
    sk = lk['skin']
    return dict(lk, top=kleur, bottom=sk, shoes=sk, sole=None, sleeve=sk, skirt=kleur,
                jacket=None, collar=None, tie=None, pocket=False, stripe=None, belt=False, hat=None)

def tmp_canvas(w, h):
    t = Canvas(w, h, (0, 0, 0)); t.im = Image.new('RGBA', (w, h), (0, 0, 0, 0)); t.p = t.im.load(); return t

def fig_img(lk, w=60, h=96):
    t = tmp_canvas(w, h); figure(t, w // 2, h - 10, BAD, lk); return t.im

def put_img(cv, im, cx, foot, foot_in=86):
    """Zet een figuurplaatje met de voeten op (cx, foot)."""
    cv.im.alpha_composite(im, (int(cx - im.width // 2), int(foot - foot_in))); cv.p = cv.im.load()

def swimmer(cv, cx, cy, lk, stroke=0):
    """Een zwemmer: alleen boven water, met een kring eromheen."""
    im = fig_img(dict(lk, step=stroke))
    cut = 86 - 14  # de waterlijn ligt halverwege het lijf
    px = im.load()
    for y in range(cut, im.height):
        for x in range(im.width): px[x, y] = (0, 0, 0, 0)
    L = Layer(cv.w, cv.h)
    L.ell(cx, cy + 1, 15, 6, GLANS); L.ell(cx, cy + 1, 12, 4, WATER2)
    cv.put(L)
    put_img(cv, im, cx, cy + 14)
    L = Layer(cv.w, cv.h)
    for dx in (-13, -12, 12, 13): L.px(cx + dx, cy + 1, WHITE)
    cv.put(L)

def jumper(cv, cx, cy, lk, kind):
    im = fig_img(lk)
    if kind == 'salto': im = im.rotate(150, resample=Image.NEAREST, center=(30, 60))
    if kind == 'schroef': im = im.rotate(-25, resample=Image.NEAREST, center=(30, 60))
    if kind == 'bommetje':
        im = im.resize((im.width, int(im.height * 0.72)), Image.NEAREST)
    cv.im.alpha_composite(im, (int(cx - im.width // 2), int(cy - im.height // 2))); cv.p = cv.im.load()

def splash(cv, cx, cy, big=1.0):
    L = Layer(cv.w, cv.h)
    L.ell(cx, cy, 18 * big, 7 * big, GLANS); L.ell(cx, cy, 12 * big, 4 * big, WHITE)
    for i, (dx, up) in enumerate([(-10, 14), (-4, 22), (3, 26), (9, 17), (14, 10), (-15, 8)]):
        x = cx + dx * big; y = cy - up * big
        L.ell(x, y, 2.5, 2.5, WHITE if i % 2 else GLANS)
    cv.put(L)

def card(cv, cx, cy, n, best=False):
    """Een cijferkaartje boven het hoofd van een jurylid."""
    L = Layer(cv.w, cv.h)
    L.rect(cx, cy + 10, 1, 8, INK)
    L.rect(cx - 7, cy - 1, 15, 12, INK); L.rect(cx - 6, cy, 13, 10, H('#FFF9EE') if not best else H('#FFC93C'))
    digits = {
        '1': ['010', '110', '010', '010', '111'], '2': ['111', '001', '111', '100', '111'],
        '3': ['111', '001', '011', '001', '111'], '4': ['101', '101', '111', '001', '001'],
        '5': ['111', '100', '111', '001', '111'], '6': ['111', '100', '111', '101', '111'],
        '7': ['111', '001', '010', '010', '010'], '8': ['111', '101', '111', '101', '111'],
        '9': ['111', '101', '111', '001', '111'], '0': ['111', '101', '101', '101', '111']}
    s = str(n); x0 = cx - (len(s) * 4 - 1) // 2
    for k, ch in enumerate(s):
        for r, row in enumerate(digits[ch]):
            for c_, bit in enumerate(row):
                if bit == '1': L.px(x0 + k * 4 + c_, cy + 2 + r, INK)
    cv.put(L)

# ---------- spul ----------
def kleedhokje(cv, o, x, y, V, kleur=H('#FFC93C'), gordijn=H('#4F8FE0')):
    """Een hokje van een tegel: drie wanden in strepen, een dakje, een gordijn dat half open is."""
    L = Layer(cv.w, cv.h)
    cube(L, o, x + 0.04, x + 0.96, y + 0.04, y + 0.12, 0, 66, kleur, V)          # achterwand
    cube(L, o, x + 0.04, x + 0.12, y + 0.12, y + 0.96, 0, 66, kleur, V)          # zijwand links
    cube(L, o, x + 0.88, x + 0.96, y + 0.12, y + 0.96, 0, 66, kleur, V)          # zijwand rechts
    for h in (14, 32, 50):
        cube(L, o, x + 0.88, x + 0.96, y + 0.12, y + 0.96, h, h + 6, WHITE, V)
    cube(L, o, x + 0.14, x + 0.3, y + 0.14, y + 0.22, 22, 24, V['wood'], V)      # bankje
    cube(L, o, x + 0.0, x + 1.0, y + 0.0, y + 1.0, 66, 70, light(kleur, 0.2), V)  # dak
    cube(L, o, x + 0.2, x + 0.8, y + 0.2, y + 0.8, 70, 73, WHITE, V)
    finish(cv, L, V)
    G = Layer(cv.w, cv.h)
    cube(G, o, x + 0.12, x + 0.88, y + 0.9, y + 0.93, 60, 62, V['metal'], V)     # roede
    for i, u in enumerate((0.12, 0.24, 0.36)):                                   # gordijn opzij
        cube(G, o, x + u, x + u + 0.12, y + 0.88, y + 0.94, 6, 60, gordijn if i % 2 == 0 else light(gordijn, 0.25), V)
    finish(cv, G, V)

def springplank(cv, o, x, y, V):
    """Toren met trap aan de achterkant en een plank die over het water steekt."""
    L = Layer(cv.w, cv.h); m = H('#F6F2EA'); acc = H('#FF8A3D')
    for u in (0.1, 0.78):                                                         # trapbomen
        cube(L, o, x + u, x + u + 0.1, y + 0.02, y + 0.12, 0, 74, m, V)
    for h in range(10, 74, 12):
        cube(L, o, x + 0.2, x + 0.78, y + 0.04, y + 0.1, h, h + 3, H('#B9C2D3'), V)
    for u in (0.1, 0.78):                                                         # poten voor
        cube(L, o, x + u, x + u + 0.1, y + 0.8, y + 0.9, 0, 70, m, V)
    cube(L, o, x + 0.06, x + 0.94, y + 0.0, y + 0.96, 70, 76, H('#B9C2D3'), V)    # platform
    for u in (0.06, 0.88):                                                        # leuning
        cube(L, o, x + u, x + u + 0.06, y + 0.0, y + 0.6, 76, 92, m, V)
        cube(L, o, x + u, x + u + 0.06, y + 0.0, y + 0.6, 90, 93, acc, V)
    finish(cv, L, V)
    P2 = Layer(cv.w, cv.h)
    cube(P2, o, x + 0.3, x + 0.7, y + 0.6, y + 2.0, 74, 78, acc, V)               # plank
    cube(P2, o, x + 0.3, x + 0.7, y + 1.84, y + 2.0, 78, 79, light(acc, 0.4), V)
    finish(cv, P2, V)

def ligbed(cv, o, x, y, V, kleur=H('#4AC07A')):
    L = Layer(cv.w, cv.h)
    for u in (0.12, 0.8):
        for v in (0.1, 1.8): cube(L, o, x + u, x + u + 0.08, y + v, y + v + 0.08, 0, 8, WHITE, V)
    cube(L, o, x + 0.1, x + 0.9, y + 0.1, y + 1.9, 8, 11, WHITE, V)
    for i in range(6):
        cube(L, o, x + 0.14, x + 0.86, y + 0.5 + i * 0.23, y + 0.5 + i * 0.23 + 0.2, 11, 13, kleur if i % 2 == 0 else WHITE, V)
    cube(L, o, x + 0.14, x + 0.86, y + 0.12, y + 0.46, 11, 26, kleur, V)          # rugleuning
    finish(cv, L, V)

def boei(cv, o, x, y, V):
    L = Layer(cv.w, cv.h); w = V['wood']
    cube(L, o, x + 0.44, x + 0.56, y + 0.44, y + 0.56, 0, 58, w, V)
    cube(L, o, x + 0.2, x + 0.8, y + 0.4, y + 0.6, 0, 3, w, V)
    finish(cv, L, V)
    R = Layer(cv.w, cv.h)
    for i, (h0, h1, c) in enumerate([(28, 34, H('#EE7A93')), (34, 40, WHITE), (40, 46, H('#EE7A93')), (46, 52, WHITE)]):
        cube(R, o, x + 0.2, x + 0.34, y + 0.56, y + 0.62, h0, h1, c, V); cube(R, o, x + 0.66, x + 0.8, y + 0.56, y + 0.62, h0, h1, c if i % 2 else WHITE, V)
    cube(R, o, x + 0.2, x + 0.8, y + 0.56, y + 0.62, 24, 28, H('#EE7A93'), V)
    cube(R, o, x + 0.2, x + 0.8, y + 0.56, y + 0.62, 52, 56, H('#EE7A93'), V)
    finish(cv, R, V)

# ---------- het bad ----------
NX, NY = 12, 10
POOL = (3, 10, 3, 8)  # x0, x1, y0, y1: het water

def is_water(i, j):
    return POOL[0] <= i < POOL[1] and POOL[2] <= j < POOL[3]

def floor(cv, o):
    Fl = Layer(cv.w, cv.h)
    for i in range(NX):
        for j in range(NY):
            a = P(o, i, j)
            if is_water(i, j):
                d = [P(o, i, j, -SINK), P(o, i + 1, j, -SINK), P(o, i + 1, j + 1, -SINK), P(o, i, j + 1, -SINK)]
                Fl.poly(d, WATER if (i * 3 + j) % 5 else WATER2)
                # binnenwanden aan de achterkant van het bassin
                if not is_water(i - 1, j):
                    Fl.poly([P(o, i, j), P(o, i, j + 1), P(o, i, j + 1, -SINK), P(o, i, j, -SINK)], H('#BFE0F5'))
                if not is_water(i, j - 1):
                    Fl.poly([P(o, i, j), P(o, i + 1, j), P(o, i + 1, j, -SINK), P(o, i, j, -SINK)], H('#D7ECF8'))
                # glinsteringen
                if (i + 2 * j) % 3 == 0:
                    c = P(o, i + 0.5, j + 0.5, -SINK)
                    Fl.hline(c[0] - 5, c[0] - 1, c[1], GLANS); Fl.hline(c[0] + 1, c[0] + 3, c[1] + 1, GLANS)
            else:
                rim = any(is_water(i + di, j + dj) for di in (-1, 0, 1) for dj in (-1, 0, 1))
                Fl.poly([a, P(o, i + 1, j), P(o, i + 1, j + 1), P(o, i, j + 1)], RAND if rim else TEGEL[(i + j) % 2])
    A = P(o, 0, NY); B = P(o, NX, NY); Cc = P(o, NX, 0)
    Fl.poly([A, B, (B[0], B[1] + 8), (A[0], A[1] + 8)], shade(TEGEL[0], 0.25))
    Fl.poly([B, Cc, (Cc[0], Cc[1] + 8), (B[0], B[1] + 8)], shade(TEGEL[0], 0.42))
    cv.put(Fl)
    # Hek langs de achterkant: buitenbad, dus lage witte spijlen en lucht.
    W = Layer(cv.w, cv.h)
    for i in range(NX * 2):
        x0 = i / 2
        W.poly([P(o, x0, 0), P(o, x0 + 0.08, 0), P(o, x0 + 0.08, 0, 30), P(o, x0, 0, 30)], H('#F6F2EA'))
    for j in range(NY * 2):
        y0 = j / 2
        W.poly([P(o, 0, y0), P(o, 0, y0 + 0.08), P(o, 0, y0 + 0.08, 30), P(o, 0, y0, 30)], H('#E4DCCB'))
    W.poly([P(o, 0, 0, 28), P(o, NX, 0, 28), P(o, NX, 0, 32), P(o, 0, 0, 32)], H('#FF8A3D'))
    W.poly([P(o, 0, 0, 28), P(o, 0, NY, 28), P(o, 0, NY, 32), P(o, 0, 0, 32)], shade(H('#FF8A3D'), 0.2))
    cv.put(W)

def scene():
    Wd, Hd = 660, 470
    cv = Canvas(Wd, Hd, H('#BFE0F5')); o = (300, 110)
    floor(cv, o)
    lk = [
        look(skin=SKIN[1], hair='kort', haircol=H('#5A3A28')),
        look(skin=SKIN[3], hair='knot', haircol=H('#24202E')),
        look(skin=SKIN[0], hair='staart', haircol=H('#F0B840')),
        look(skin=SKIN[4], hair='afro', haircol=H('#2E2018')),
        look(skin=SKIN[2], hair='hoog', haircol=H('#7A2E22')),
        look(skin=SKIN[5], hair='krul', haircol=H('#24202E')),
        look(skin=SKIN[1], hair='lang', haircol=H('#8A5A30')),
        look(skin=SKIN[3], hair='pony', haircol=H('#3A2A20')),
    ]
    sw = [C['roze'], C['hemel'], C['geel'], C['violet'], C['groen'], C['terra'], C['oranje'], C['blauw']]
    S = [swim(l, sw[i]) for i, l in enumerate(lk)]
    jobs = []  # (diepte, functie)
    add = lambda d, f: jobs.append((d, f))
    # Kleedhokjes linksachter
    for k, (kl, gd) in enumerate([(H('#FFC93C'), H('#4F8FE0')), (H('#EE7A93'), H('#5DB86A')), (H('#7AC3E5'), H('#FF8A3D'))]):
        add(k + 0.5, lambda k=k, kl=kl, gd=gd: kleedhokje(cv, o, k, 0, BAD, kl, gd))
    # Springplank: toren op de rand achter het water, plank over het water
    add(6 + 1.0, lambda: springplank(cv, o, 6, 1, BAD))
    # Ligbedden rechts
    for k in range(3): add(10 + 2 + k * 2.2, lambda k=k: ligbed(cv, o, 10.5, 2.2 + k * 2.2, BAD, [C['groen'], C['roze'], C['hemel']][k]))
    add(11 + 0.5, lambda: parasol(cv, o, 10.4, 0.2, dict(BAD, terra=H('#FF8A3D'))))
    add(9 + 9.2, lambda: boei(cv, o, 9.2, 8.6, BAD))
    add(1.3 + 9.0, lambda: plant_palm(cv, o, 0.2, 8.8, BAD))
    # De rij: drie mensen in zwemkleding achter de toren
    for k, (x, y) in enumerate([(5.0, 1.3), (4.1, 1.5), (3.2, 1.6)]):
        p = P(o, x + 0.5, y + 0.5)
        add(x + y + 0.6, lambda p=p, k=k: figure(cv, p[0], p[1], BAD, S[k + 1]))
    # Wie op de plank staat (op het platform, 76 px hoog)
    top = P(o, 6.5, 2.6, 78)
    add(6 + 3.5, lambda: figure(cv, top[0], top[1], BAD, dict(S[0], expr='blij')))
    # Iemand midden in een salto, boven het water voor de plank
    air = P(o, 6.5, 4.4, 60)
    add(30, lambda: jumper(cv, air[0], air[1], dict(S[4], expr='verbaasd'), 'salto'))
    # Plons waar de vorige landde
    sp = P(o, 6.4, 5.6, -SINK)
    add(12.1, lambda: splash(cv, sp[0], sp[1], 0.9))
    # Zwemmers
    for k, (x, y, st) in enumerate([(4.2, 6.6, 1), (8.6, 4.4, -1), (8.9, 7.2, 1)]):
        p = P(o, x, y, -SINK)
        add(x + y, lambda p=p, k=k, st=st: swimmer(cv, p[0], p[1], S[5 + k] if 5 + k < 8 else S[2], st))
    # Jury op de voorrand, met kaartjes (8, 7, 9)
    for k, (x, y, n, l) in enumerate([(4.5, 8.6, 8, lk[5]), (6.4, 8.7, 7, lk[6]), (8.3, 8.6, 9, lk[7])]):
        p = P(o, x, y)
        add(x + y + 0.5, lambda p=p, l=l, k=k: figure(cv, p[0], p[1], BAD, dict(l, back=True)))
        add(40 + k, lambda p=p, n=n: card(cv, p[0] + 9, p[1] - 70, n))
    # Iemand op een ligbed (gewone kleren mag op de kant)
    pl = P(o, 11.0, 4.0, 10)
    add(10.5 + 4.5, lambda: figure(cv, pl[0], pl[1], BAD, dict(lk[0], top=C['hemel'], expr='slaperig')))
    for _, f in sorted(jobs, key=lambda t: t[0]): f()
    # Uitslag boven het water
    L = Layer(cv.w, cv.h); bx, by = P(o, 6.5, 6.0, 100)
    L.rect(bx - 21, by - 1, 44, 18, INK); L.rect(bx - 20, by, 42, 16, H('#FF8A3D'))
    cv.put(L)
    card(cv, bx - 9, by + 3, 8, best=True); card(cv, bx + 9, by + 3, 3, best=True)
    L = Layer(cv.w, cv.h); L.rect(bx, by + 11, 2, 3, INK); cv.put(L)
    cv.save('zwembad/bad.png', 2)

def figuren():
    base = [look(skin=SKIN[1], hair='kort', haircol=H('#5A3A28'), top=C['hemel']),
            look(skin=SKIN[3], hair='knot', haircol=H('#24202E'), top=C['roze'], sleeve=C['wit'])]
    W_, H_ = 560, 96
    cv = Canvas(W_, H_, H('#FFF9EE'))
    xs = [36, 86, 146, 196, 260, 320, 390, 455, 515]
    figure(cv, xs[0], 84, BAD, base[0]); figure(cv, xs[1], 84, BAD, base[1])
    figure(cv, xs[2], 84, BAD, swim(base[0], C['oranje'])); figure(cv, xs[3], 84, BAD, swim(base[1], C['violet']))
    # zwemmen
    L = Layer(W_, H_); L.poly([(236, 86), (290, 86), (290, 96), (236, 96)], WATER); cv.put(L)
    swimmer(cv, xs[4], 86, swim(base[0], C['oranje']), 1)
    # sprongen
    jumper(cv, xs[5], 52, swim(base[1], C['violet']), 'bommetje')
    jumper(cv, xs[6], 52, swim(base[0], C['oranje']), 'salto')
    jumper(cv, xs[7], 52, swim(base[1], C['violet']), 'schroef')
    jumper(cv, xs[8], 52, swim(dict(base[0], expr='blij'), C['oranje']), 'spreid')
    cv.save('zwembad/figuren.png', 3)

def spul():
    W_, H_ = 640, 200
    cv = Canvas(W_, H_, H('#FFF9EE'))
    def cell(cx, w, d, fn):
        o = (cx - (w - d) * 16, H_ - 24 - (w + d) * 16)
        Fl = Layer(W_, H_)
        for i in range(w):
            for j in range(d):
                Fl.poly([P(o, i, j), P(o, i + 1, j), P(o, i + 1, j + 1), P(o, i, j + 1)], TEGEL[(i + j) % 2])
        cv.put(Fl); fn(cv, o, 0, 0, BAD)
    cell(70, 1, 1, kleedhokje)
    cell(210, 1, 3, springplank)
    cell(380, 1, 2, ligbed)
    cell(540, 1, 1, boei)
    cv.save('zwembad/spul.png', 3)

if __name__ == '__main__':
    spul(); figuren(); scene(); print('ok')
