"""Ronde 3: reeksen spul in de stijl Grote koppen (strand, winter,
speeltuin, keukenhoek en losse stukken).

Elke tekenfunctie tekent het spul zoals het neergezet wordt (stand 0). Wat
het spel per stand anders tekent (een vlag op het zandkasteel, de bal op
een andere plek) staat in crates/client/src/spul.rs.
"""
from ds_eng import *
from ds_eng import cube, finish
from eng import Layer, P, hx, shade, light, mix, INK, WHITE

SAND = hx('#E8C890')


def _L(cv): return Layer(cv.w, cv.h)


# ---- strand
def deck_chair(cv, o, x, y, V):
    """Ligstoel, 1 bij 2: een doek van strepen over een houten frame."""
    L = _L(cv); w = V['wood']; f = V['fabric']
    for a in (0.18, 0.76):
        cube(L, o, x+a, x+a+0.06, y+0.3, y+1.85, 6, 8, w, V)
        for b in (0.35, 1.75):
            cube(L, o, x+a, x+a+0.06, y+b, y+b+0.06, 0, 6, w, V)
    for i in range(6):
        b = 0.75+i*0.18
        cube(L, o, x+0.22, x+0.78, y+b, y+b+0.18, 8, 10, [f, WHITE][i % 2], V)
    for i, (b, h) in enumerate(((0.6, 10), (0.48, 16), (0.36, 22), (0.24, 28), (0.12, 34))):
        cube(L, o, x+0.22, x+0.78, y+b, y+b+0.12, h, h+6, [WHITE, f][i % 2], V)
    finish(cv, L, V)


def sandcastle(cv, o, x, y, V):
    """Zandkasteel met vier torens; de vlag staat er als je hem plant."""
    L = _L(cv); s = SAND; d = shade(s, 0.1)
    cube(L, o, x+0.12, x+0.88, y+0.12, y+0.88, 0, 8, s, V)
    for (a, b) in ((0.15, 0.15), (0.65, 0.15), (0.15, 0.65), (0.65, 0.65)):
        cube(L, o, x+a, x+a+0.2, y+b, y+b+0.2, 8, 22, light(s, 0.05), V)
        cube(L, o, x+a+0.03, x+a+0.17, y+b+0.03, y+b+0.17, 22, 25, d, V)
    cube(L, o, x+0.32, x+0.68, y+0.32, y+0.68, 8, 30, s, V)
    cube(L, o, x+0.38, x+0.62, y+0.38, y+0.62, 30, 33, d, V)
    cube(L, o, x+0.44, x+0.56, y+0.68, y+0.7, 8, 18, shade(s, 0.35), V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.48, x+0.52, y+0.48, y+0.52, 34, 50, V['wood'], V)
    cube(I, o, x+0.52, x+0.72, y+0.49, y+0.51, 43, 50, V['roze'], V)
    finish(cv, I, V)


def surfboard(cv, o, x, y, V):
    """Surfplank, rechtop in een hoopje zand."""
    L = _L(cv); c = V['hemel']
    cube(L, o, x+0.2, x+0.8, y+0.3, y+0.7, 0, 4, SAND, V)
    cube(L, o, x+0.3, x+0.7, y+0.44, y+0.52, 2, 66, c, V)
    cube(L, o, x+0.36, x+0.64, y+0.44, y+0.52, 66, 74, c, V)
    cube(L, o, x+0.3, x+0.7, y+0.52, y+0.53, 30, 36, V['roze'], V)
    cube(L, o, x+0.47, x+0.53, y+0.52, y+0.53, 4, 66, WHITE, V)
    finish(cv, L, V)


def beach_ball(cv, o, x, y, V, a=0.5, b=0.5):
    """Strandbal met gekleurde banen."""
    L = _L(cv)
    cube(L, o, x+a-0.16, x+a+0.16, y+b-0.16, y+b+0.16, 0, 16, WHITE, V)
    cube(L, o, x+a-0.17, x+a-0.06, y+b-0.17, y+b+0.17, 2, 14, V['roze'], V)
    cube(L, o, x+a+0.06, x+a+0.17, y+b-0.17, y+b+0.17, 2, 14, hx('#3A8AE0'), V)
    cube(L, o, x+a-0.07, x+a+0.07, y+b-0.07, y+b+0.07, 16, 17, V['geel'], V)
    finish(cv, L, V)


def bucket(cv, o, x, y, V):
    """Emmertje met schepje en een hoopje zand."""
    L = _L(cv); c = V['roze']
    cube(L, o, x+0.12, x+0.46, y+0.6, y+0.9, 0, 5, SAND, V)
    cube(L, o, x+0.26, x+0.58, y+0.26, y+0.58, 0, 14, c, V)
    cube(L, o, x+0.24, x+0.6, y+0.24, y+0.6, 14, 16, light(c, 0.15), V)
    cube(L, o, x+0.4, x+0.44, y+0.24, y+0.6, 16, 21, V['metal'], V)
    cube(L, o, x+0.66, x+0.72, y+0.36, y+0.42, 0, 26, V['geel'], V)
    cube(L, o, x+0.62, x+0.76, y+0.34, y+0.44, 0, 8, V['geel'], V)
    finish(cv, L, V)


def ice_cart(cv, o, x, y, V):
    """IJskar met een parasolletje; de klep gaat open als je een ijsje pakt."""
    L = _L(cv); c = WHITE; m = V['metal']
    for a in (0.16, 0.74):
        cube(L, o, x+a, x+a+0.1, y+0.7, y+0.82, 0, 9, m, V)
    cube(L, o, x+0.12, x+0.88, y+0.18, y+0.82, 7, 32, c, V)
    cube(L, o, x+0.12, x+0.88, y+0.82, y+0.84, 14, 20, hx('#3A8AE0'), V)
    cube(L, o, x+0.3, x+0.7, y+0.84, y+0.85, 22, 28, V['roze'], V)
    cube(L, o, x+0.14, x+0.86, y+0.2, y+0.8, 32, 34, m, V)
    cube(L, o, x+0.04, x+0.12, y+0.3, y+0.7, 26, 28, m, V)
    cube(L, o, x+0.47, x+0.53, y+0.27, y+0.33, 34, 70, c, V)
    cube(L, o, x+0.06, x+0.94, y+0.02, y+0.6, 66, 70, V['roze'], V)
    cube(L, o, x+0.28, x+0.72, y+0.12, y+0.48, 70, 73, c, V)
    finish(cv, L, V)
