"""Ronde 4: voorstellen voor nieuw spul in de stijl Grote koppen.

Elke tekenfunctie krijgt een stand s: 0 is zoals het spul neergezet wordt,
1 is wat je ziet als iemand het gebruikt.
"""
import math
from ds_eng import *
from ds_eng import cube, finish
from eng import Layer, hx, shade, light, WHITE

K = hx('#2E2A3A')
ROOD = hx('#E04040')
BLAUW = hx('#3A8AE0')


def _L(cv): return Layer(cv.w, cv.h)


def _px(L, o, x0, x1, y, h0, h1, c, V, t=0.02):
    """Een plat blokje in een vlak dat naar de kijker kijkt (vaste y)."""
    cube(L, o, x0, x1, y, y + t, h0, h1, c, V)


def kauwgomautomaat(cv, o, x, y, V, s=0):
    """Kauwgomballenautomaat: een bol vol ballen op een rode voet."""
    L = _L(cv); r = ROOD
    cube(L, o, x+0.3, x+0.7, y+0.3, y+0.7, 0, 4, shade(r, 0.2), V)
    cube(L, o, x+0.44, x+0.56, y+0.44, y+0.56, 4, 20, r, V)
    cube(L, o, x+0.28, x+0.72, y+0.28, y+0.72, 20, 34, r, V)
    cube(L, o, x+0.42, x+0.58, y+0.72, y+0.74, 24, 30, K, V)
    cube(L, o, x+0.44, x+0.56, y+0.72, y+0.76, 31, 33, hx('#C8C8D0'), V)
    finish(cv, L, V); G = _L(cv)
    glas = light(hx('#8ADCF0'), 0.45)
    for (a0, a1, h0, h1) in ((0.3, 0.7, 34, 38), (0.24, 0.76, 38, 58), (0.3, 0.7, 58, 62)):
        cube(G, o, x+a0, x+a1, y+a0, y+a1, h0, h1, glas, V)
    finish(cv, G, V); B = _L(cv)
    cols = [V['roze'], V['geel'], V['groen'], BLAUW, V['violet'], hx('#F07A30')]
    k = 0
    for h in (38, 45, 52):
        for (a, b) in ((0.3, 0.62), (0.48, 0.66), (0.64, 0.62), (0.66, 0.44)):
            if h == 52 and k % 3 == 2:
                k += 1; continue
            cube(B, o, x+a, x+a+0.09, y+b, y+b+0.09, h, h+5, cols[k % 6], V); k += 1
    cube(B, o, x+0.5, x+0.54, y+0.5, y+0.54, 62, 66, r, V)
    if s:
        cube(B, o, x+0.46, x+0.55, y+0.76, y+0.85, 24, 29, V['roze'], V)
    finish(cv, B, V)


def draairad(cv, o, x, y, V, s=0):
    """Draairad: een rad met acht vakken op een standaard, met een pijltje."""
    L = _L(cv); w = V['wood']
    cube(L, o, x+0.2, x+0.8, y+0.3, y+0.7, 0, 4, shade(w, 0.1), V)
    cube(L, o, x+0.46, x+0.54, y+0.46, y+0.54, 4, 22, w, V)
    finish(cv, L, V); R = _L(cv)
    cols = [V['roze'], V['geel'], V['groen'], BLAUW, V['violet'], hx('#F07A30'), V['hemel'], WHITE]
    cx, ch, rad = 0.5, 50, 0.4
    rot = 0.4 if s else 0.0
    n = 24
    for i in range(n):
        for j in range(n):
            u = (i + 0.5) / n * 2 - 1; v = (j + 0.5) / n * 2 - 1
            d = math.hypot(u, v)
            if d > 1: continue
            a0 = x + cx + u*rad - rad/n; a1 = a0 + 2*rad/n
            h0 = ch + v*rad*72 - rad*72/n; h1 = h0 + 2*rad*72/n
            if d > 0.9:
                c = hx('#B07A50')
            elif d < 0.14:
                c = hx('#E0B040')
            else:
                ang = (math.atan2(v, u) / (2*math.pi) + rot) % 1.0
                c = cols[int(ang*8) % 8]
            cube(R, o, a0, a1, y+0.54, y+0.58, h0, h1, c, V)
    finish(cv, R, V); A = _L(cv)
    cube(A, o, x+0.46, x+0.54, y+0.58, y+0.62, ch+rad*72-4, ch+rad*72+6, ROOD, V)
    finish(cv, A, V)


def zandloper(cv, o, x, y, V, s=0):
    """Grote zandloper op een krukje: draai hem om en de tijd loopt."""
    L = _L(cv); w = V['wood']; zand = hx('#E8C890')
    cube(L, o, x+0.22, x+0.78, y+0.22, y+0.78, 0, 4, w, V)
    finish(cv, L, V); G = _L(cv)
    glas = light(hx('#8ADCF0'), 0.5)
    prof = [0.24, 0.22, 0.19, 0.15, 0.1, 0.05, 0.05, 0.1, 0.15, 0.19, 0.22, 0.24]
    for i, r in enumerate(prof):
        h = 6 + i*5
        cube(G, o, x+0.5-r, x+0.5+r, y+0.5-r, y+0.5+r, h, h+5, glas, V)
    finish(cv, G, V); Z = _L(cv)
    onder = 3 if not s else 5
    boven = 3 if not s else 1
    for i in range(onder):
        r = prof[i] - 0.03; h = 6 + i*5
        cube(Z, o, x+0.5-r, x+0.5+r, y+0.5-r, y+0.5+r, h, h+5, zand, V)
    for i in range(boven):
        k = 6 + i; r = prof[k] - 0.03; h = 6 + k*5
        cube(Z, o, x+0.5-r, x+0.5+r, y+0.5-r, y+0.5+r, h, h+5, zand, V)
    if s:
        cube(Z, o, x+0.49, x+0.51, y+0.49, y+0.51, 6+onder*5, 36, zand, V)
    finish(cv, Z, V); T = _L(cv)
    cube(T, o, x+0.2, x+0.8, y+0.2, y+0.8, 66, 70, w, V)
    for (a, b) in ((0.22, 0.22), (0.7, 0.22), (0.22, 0.7), (0.7, 0.7)):
        cube(T, o, x+a, x+a+0.08, y+b, y+b+0.08, 4, 66, shade(w, 0.1), V)
    finish(cv, T, V)


DIGITS = {
    '0': ['111', '101', '101', '101', '111'], '1': ['010', '110', '010', '010', '111'],
    '2': ['111', '001', '111', '100', '111'], '3': ['111', '001', '011', '001', '111'],
    '4': ['101', '101', '111', '001', '001'], '5': ['111', '100', '111', '001', '111'],
    '6': ['111', '100', '111', '101', '111'], '7': ['111', '001', '010', '010', '010'],
    '8': ['111', '101', '111', '101', '111'], '9': ['111', '101', '111', '001', '111'],
}


def _digit(L, o, x0, y, h_top, ch, c, V, px=0.045, ph=5):
    for r, row in enumerate(DIGITS[ch]):
        for k, b in enumerate(row):
            if b == '1':
                a = x0 + k*px; h = h_top - (r+1)*ph
                cube(L, o, a, a+px, y, y+0.02, h, h+ph, c, V)


def scorebord(cv, o, x, y, V, s=0):
    """Scorebord, 2 bij 1: twee teams, wie mag bouwen telt op en af."""
    L = _L(cv); m = V['metal']
    for a in (0.2, 1.72):
        cube(L, o, x+a, x+a+0.08, y+0.46, y+0.54, 0, 40, m, V)
    cube(L, o, x+0.1, x+1.9, y+0.44, y+0.56, 40, 82, K, V)
    finish(cv, L, V); D = _L(cv)
    cube(D, o, x+0.2, x+0.9, y+0.56, y+0.57, 72, 78, V['roze'], V)
    cube(D, o, x+1.1, x+1.8, y+0.56, y+0.57, 72, 78, BLAUW, V)
    a, b = ('03', '02') if not s else ('04', '02')
    for i, ch in enumerate(a):
        _digit(D, o, x+0.28+i*0.2, y+0.57, 69, ch, hx('#FFD84A'), V)
    for i, ch in enumerate(b):
        _digit(D, o, x+1.18+i*0.2, y+0.57, 69, ch, hx('#FFD84A'), V)
    cube(D, o, x+0.96, x+1.04, y+0.57, y+0.58, 50, 54, WHITE, V)
    cube(D, o, x+0.96, x+1.04, y+0.57, y+0.58, 58, 62, WHITE, V)
    finish(cv, D, V)


def spaarvarken(cv, o, x, y, V, s=0):
    """Spaarvarken: de eigenaar stopt er Knopen in, bezoekers tikken hem samen stuk."""
    L = _L(cv); p = hx('#FF9AB0'); g = V['gold']
    cube(L, o, x+0.2, x+0.8, y+0.2, y+0.8, 0, 6, V['wood'], V)
    finish(cv, L, V); B = _L(cv)
    if not s:
        for (a, b) in ((0.3, 0.32), (0.6, 0.32), (0.3, 0.6), (0.6, 0.6)):
            cube(B, o, x+a, x+a+0.1, y+b, y+b+0.1, 6, 12, shade(p, 0.1), V)
        cube(B, o, x+0.26, x+0.74, y+0.28, y+0.72, 12, 34, p, V)
        cube(B, o, x+0.3, x+0.7, y+0.32, y+0.68, 34, 37, p, V)
        cube(B, o, x+0.36, x+0.64, y+0.72, y+0.8, 18, 30, p, V)
        cube(B, o, x+0.42, x+0.58, y+0.8, y+0.84, 20, 26, shade(p, 0.12), V)
        for a in (0.45, 0.52):
            cube(B, o, x+a, x+a+0.03, y+0.84, y+0.85, 22, 24, K, V)
        for a in (0.38, 0.56):
            cube(B, o, x+a, x+a+0.06, y+0.8, y+0.81, 26, 28, K, V)
            cube(B, o, x+a, x+a+0.08, y+0.66, y+0.72, 37, 43, shade(p, 0.05), V)
        cube(B, o, x+0.46, x+0.54, y+0.36, y+0.56, 37, 37.6, K, V)
        cube(B, o, x+0.47, x+0.53, y+0.24, y+0.28, 24, 30, shade(p, 0.15), V)
    else:
        for (a, b, h) in ((0.24, 0.28, 6), (0.58, 0.24, 6), (0.62, 0.6, 6), (0.22, 0.62, 6)):
            cube(B, o, x+a, x+a+0.16, y+b, y+b+0.14, h, h+8, p, V)
        for (a, b) in ((0.36, 0.4), (0.48, 0.5), (0.42, 0.62), (0.56, 0.44), (0.3, 0.5), (0.5, 0.32)):
            cube(B, o, x+a, x+a+0.1, y+b, y+b+0.1, 6, 8, g, V)
        cube(B, o, x+0.4, x+0.6, y+0.74, y+0.84, 6, 16, p, V)
    finish(cv, B, V)


def draaimolen(cv, o, x, y, V, s=0):
    """Draaimolen, 2 bij 2: vier zitjes rond een paal onder een dakje."""
    L = _L(cv); w = V['wood']
    cube(L, o, x+0.1, x+1.9, y+0.1, y+1.9, 0, 6, shade(w, 0.05), V)
    cube(L, o, x+0.25, x+1.75, y+0.25, y+1.75, 6, 8, V['geel'], V)
    finish(cv, L, V); S = _L(cv)
    cols = [V['roze'], V['groen'], BLAUW, V['violet']]
    rot = math.pi/4 if s else 0.0
    seats = []
    for i in range(4):
        a = rot + i*math.pi/2 + math.pi/4
        seats.append((1+0.6*math.cos(a), 1+0.6*math.sin(a), cols[i]))
    seats.sort(key=lambda t: t[0]+t[1])
    cube(S, o, x+0.94, x+1.06, y+0.94, y+1.06, 8, 80, V['metal'], V)
    for (a, b, c) in seats:
        cube(S, o, x+a-0.02, x+a+0.02, y+b-0.02, y+b+0.02, 8, 80, hx('#C8C8D0'), V)
        cube(S, o, x+a-0.16, x+a+0.16, y+b-0.12, y+b+0.12, 22, 28, c, V)
        cube(S, o, x+a-0.16, x+a+0.16, y+b-0.12, y+b-0.06, 28, 40, c, V)
    finish(cv, S, V); D = _L(cv)
    roof = [V['roze'], WHITE]
    for i, (r, h) in enumerate(((0.95, 80), (0.75, 86), (0.5, 92), (0.25, 97))):
        cube(D, o, x+1-r, x+1+r, y+1-r, y+1+r, h, h+6, roof[i % 2], V)
    cube(D, o, x+0.97, x+1.03, y+0.97, y+1.03, 103, 110, V['gold'], V)
    if s:
        for (a, b) in ((0.06, 0.06), (1.9, 0.06), (0.06, 1.9), (1.9, 1.9), (1.0, 1.92), (1.92, 1.0)):
            cube(D, o, x+a-0.04, x+a+0.04, y+b-0.04, y+b+0.04, 76, 80, hx('#FFD84A'), V)
    finish(cv, D, V)


def microfoon(cv, o, x, y, V, s=0):
    """Microfoon op een standaard: wie erachter staat, spreekt de hele plek toe."""
    L = _L(cv); m = V['metal']
    cube(L, o, x+0.32, x+0.68, y+0.32, y+0.68, 0, 3, K, V)
    cube(L, o, x+0.48, x+0.52, y+0.48, y+0.52, 3, 54, m, V)
    cube(L, o, x+0.48, x+0.52, y+0.52, y+0.62, 52, 55, m, V)
    cube(L, o, x+0.44, x+0.56, y+0.58, y+0.7, 55, 66, hx('#C8C8D0'), V)
    cube(L, o, x+0.46, x+0.54, y+0.6, y+0.68, 66, 68, shade(hx('#C8C8D0'), 0.15), V)
    lamp = ROOD if s else shade(ROOD, 0.45)
    cube(L, o, x+0.48, x+0.52, y+0.7, y+0.71, 58, 61, lamp, V)
    finish(cv, L, V)
    if s:
        W = _L(cv)
        for k, (d, n) in enumerate(((0.12, 2), (0.22, 3))):
            for j in range(-n, n+1):
                cube(W, o, x+0.5+j*0.06, x+0.5+j*0.06+0.04, y+0.74+d, y+0.76+d, 62-abs(j)*3+k*2, 66-abs(j)*3+k*2, hx('#FFD84A'), V)
        finish(cv, W, V)


def passpiegel(cv, o, x, y, V, s=0):
    """Passpiegel: dubbelklik en je past meteen ander uiterlijk."""
    L = _L(cv); w = V['wood']
    cube(L, o, x+0.2, x+0.8, y+0.36, y+0.64, 0, 4, shade(w, 0.1), V)
    cube(L, o, x+0.22, x+0.78, y+0.48, y+0.56, 4, 90, w, V)
    finish(cv, L, V); G = _L(cv)
    glas = light(hx('#8ADCF0'), 0.35)
    cube(G, o, x+0.27, x+0.73, y+0.56, y+0.57, 10, 84, glas, V)
    for i in range(6):
        a = 0.32 + i*0.05; h = 70 - i*8
        cube(G, o, x+a, x+a+0.04, y+0.57, y+0.58, h, h+10, WHITE, V)
    if s:
        for (a, h) in ((0.62, 78), (0.34, 30), (0.66, 46)):
            cube(G, o, x+a, x+a+0.04, y+0.58, y+0.59, h, h+4, hx('#FFD84A'), V)
            cube(G, o, x+a-0.03, x+a+0.07, y+0.58, y+0.59, h+1.5, h+2.5, hx('#FFD84A'), V)
    finish(cv, G, V)


def spelletjestafel(cv, o, x, y, V, s=0):
    """Spelletjestafel met een bord van drie bij drie, voor twee spelers."""
    L = _L(cv); w = V['wood']
    for (a, b) in ((0.14, 0.14), (0.78, 0.14), (0.14, 0.78), (0.78, 0.78)):
        cube(L, o, x+a, x+a+0.08, y+b, y+b+0.08, 0, 20, shade(w, 0.1), V)
    cube(L, o, x+0.08, x+0.92, y+0.08, y+0.92, 20, 24, V['groen'], V)
    finish(cv, L, V); B = _L(cv)
    for i in range(3):
        for j in range(3):
            c = light(V['groen'], 0.35) if (i+j) % 2 == 0 else V['groen']
            cube(B, o, x+0.2+i*0.2, x+0.4+i*0.2, y+0.2+j*0.2, y+0.4+j*0.2, 24, 25, c, V)
    if s:
        for (i, j, c) in ((0, 0, V['roze']), (1, 1, V['roze']), (2, 0, BLAUW), (0, 2, BLAUW), (2, 2, V['roze'])):
            a = 0.24 + i*0.2; b = 0.24 + j*0.2
            if c == BLAUW:
                cube(B, o, x+a+0.02, x+a+0.1, y+b+0.02, y+b+0.1, 25, 31, c, V)
            else:
                cube(B, o, x+a, x+a+0.12, y+b, y+b+0.12, 25, 28, c, V)
                cube(B, o, x+a+0.03, x+a+0.09, y+b+0.03, y+b+0.09, 28, 31, c, V)
    finish(cv, B, V)


def dierenmand(cv, o, x, y, V, s=0):
    """Dierenmand met een kussen; een dier dat in je plek woont, slaapt erin."""
    L = _L(cv); mand = hx('#C8945A'); k = V['roze']
    cube(L, o, x+0.12, x+0.88, y+0.12, y+0.88, 0, 4, shade(mand, 0.1), V)
    for (a0, a1, b0, b1) in ((0.12, 0.88, 0.12, 0.24), (0.12, 0.24, 0.24, 0.88), (0.76, 0.88, 0.24, 0.88), (0.24, 0.76, 0.76, 0.88)):
        hh = 18 if b0 == 0.12 or a0 == 0.12 else 10
        cube(L, o, x+a0, x+a1, y+b0, y+b1, 4, hh, mand, V)
    cube(L, o, x+0.24, x+0.76, y+0.24, y+0.76, 4, 9, k, V)
    finish(cv, L, V)
    if s:
        D = _L(cv); f = hx('#C88A50')
        cube(D, o, x+0.3, x+0.66, y+0.34, y+0.66, 9, 17, f, V)
        cube(D, o, x+0.52, x+0.72, y+0.48, y+0.7, 9, 19, f, V)
        cube(D, o, x+0.54, x+0.62, y+0.66, y+0.72, 19, 23, shade(f, 0.2), V)
        cube(D, o, x+0.7, x+0.72, y+0.56, y+0.6, 13, 14, K, V)
        cube(D, o, x+0.26, x+0.34, y+0.6, y+0.68, 9, 13, shade(f, 0.1), V)
        finish(cv, D, V); Z = _L(cv)
        for (a, h, sz) in ((0.82, 34, 0.05), (0.9, 44, 0.07)):
            cube(Z, o, x+a, x+a+sz, y+0.5, y+0.52, h, h+sz*60, WHITE, V)
        finish(cv, Z, V)
