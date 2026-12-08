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


# ---- winter
SNOW = hx('#F4F8FC')


def snowman(cv, o, x, y, V):
    """Sneeuwpop met wortelneus, sjaal en hoge hoed."""
    L = _L(cv); s = SNOW
    cube(L, o, x+0.22, x+0.78, y+0.22, y+0.78, 0, 20, s, V)
    cube(L, o, x+0.3, x+0.7, y+0.3, y+0.7, 20, 36, s, V)
    cube(L, o, x+0.28, x+0.72, y+0.28, y+0.72, 34, 37, V['terra'], V)
    cube(L, o, x+0.6, x+0.68, y+0.7, y+0.76, 26, 36, V['terra'], V)
    cube(L, o, x+0.36, x+0.64, y+0.36, y+0.64, 37, 50, s, V)
    cube(L, o, x+0.47, x+0.53, y+0.64, y+0.76, 43, 45, V['oranje'] if 'oranje' in V else hx('#F0A030'), V)
    cube(L, o, x+0.4, x+0.44, y+0.64, y+0.65, 46, 48, INK, V)
    cube(L, o, x+0.56, x+0.6, y+0.64, y+0.65, 46, 48, INK, V)
    for h in (12, 26):
        cube(L, o, x+0.47, x+0.53, y+0.78, y+0.79, h, h+2, INK, V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.32, x+0.68, y+0.32, y+0.68, 50, 52, INK, V)
    cube(I, o, x+0.38, x+0.62, y+0.38, y+0.62, 52, 62, INK, V)
    cube(I, o, x+0.38, x+0.62, y+0.38, y+0.62, 54, 56, V['terra'], V)
    finish(cv, I, V)


def sled(cv, o, x, y, V):
    """Slee, 1 bij 2: twee glijders en een houten zitting."""
    L = _L(cv); w = V['terra']; m = V['metal']
    for a in (0.2, 0.74):
        cube(L, o, x+a, x+a+0.06, y+0.15, y+1.8, 0, 2, m, V)
        cube(L, o, x+a, x+a+0.06, y+1.8, y+1.9, 2, 8, m, V)
        for b in (0.4, 1.4):
            cube(L, o, x+a, x+a+0.06, y+b, y+b+0.08, 2, 10, m, V)
    for i in range(5):
        b = 0.2+i*0.32
        cube(L, o, x+0.16, x+0.84, y+b, y+b+0.26, 10, 13, w, V)
    cube(L, o, x+0.16, x+0.84, y+0.12, y+0.2, 10, 22, w, V)
    finish(cv, L, V)


def fireplace(cv, o, x, y, V):
    """Open haard, 2 bij 1, met vuur en een schoorsteenmantel."""
    L = _L(cv); b = hx('#C8735A'); st = hx('#E8DCC8')
    cube(L, o, x+0.1, x+1.9, y+0.1, y+0.7, 0, 46, b, V)
    cube(L, o, x+0.05, x+1.95, y+0.05, y+0.8, 46, 50, st, V)
    cube(L, o, x+0.5, x+1.5, y+0.7, y+0.72, 4, 30, hx('#2E2A3A'), V)
    cube(L, o, x+0.4, x+1.6, y+0.7, y+0.9, 0, 3, st, V)
    finish(cv, L, V); F = _L(cv)
    cube(F, o, x+0.62, x+1.38, y+0.6, y+0.68, 4, 7, hx('#7A5232'), V)
    cube(F, o, x+0.68, x+1.32, y+0.62, y+0.72, 7, 16, hx('#F0A030'), V)
    cube(F, o, x+0.8, x+1.2, y+0.64, y+0.73, 16, 24, hx('#FFD84A'), V)
    cube(F, o, x+0.92, x+1.08, y+0.66, y+0.74, 24, 28, hx('#FFF4D0'), V)
    finish(cv, F, V); I = _L(cv)
    cube(I, o, x+0.3, x+0.5, y+0.3, y+0.5, 50, 58, V['groen'], V)
    cube(I, o, x+1.4, x+1.62, y+0.3, y+0.5, 50, 60, V['gold'], V)
    finish(cv, I, V)


def presents(cv, o, x, y, V):
    """Cadeautjes: twee pakjes met strik; het bovenste gaat open."""
    L = _L(cv)
    cube(L, o, x+0.12, x+0.62, y+0.3, y+0.82, 0, 16, V['roze'], V)
    cube(L, o, x+0.33, x+0.41, y+0.3, y+0.82, 0, 16.5, V['geel'], V)
    cube(L, o, x+0.55, x+0.9, y+0.15, y+0.5, 0, 12, V['groen'], V)
    cube(L, o, x+0.55, x+0.9, y+0.29, y+0.36, 0, 12.5, V['roze'], V)
    cube(L, o, x+0.2, x+0.54, y+0.38, y+0.74, 16, 26, hx('#3A8AE0'), V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.18, x+0.56, y+0.36, y+0.76, 26, 29, light(hx('#3A8AE0'), 0.1), V)
    cube(I, o, x+0.33, x+0.41, y+0.36, y+0.76, 29, 30, V['geel'], V)
    cube(I, o, x+0.3, x+0.44, y+0.52, y+0.6, 30, 34, V['geel'], V)
    finish(cv, I, V)


def skis(cv, o, x, y, V):
    """Ski's en stokken, rechtop tegen een rekje."""
    L = _L(cv); c = V['terra']; w = V['wood']
    cube(L, o, x+0.15, x+0.85, y+0.2, y+0.3, 0, 36, w, V)
    cube(L, o, x+0.15, x+0.85, y+0.2, y+0.3, 36, 38, shade(w, 0.1), V)
    for a in (0.3, 0.46):
        cube(L, o, x+a, x+a+0.1, y+0.32, y+0.38, 0, 70, c, V)
        cube(L, o, x+a, x+a+0.1, y+0.38, y+0.42, 64, 72, c, V)
    for a in (0.64, 0.74):
        cube(L, o, x+a, x+a+0.03, y+0.34, y+0.37, 0, 52, V['metal'], V)
        cube(L, o, x+a-0.02, x+a+0.05, y+0.32, y+0.39, 46, 52, INK, V)
    finish(cv, L, V)


def igloo(cv, o, x, y, V):
    """Iglo, 2 bij 2, van blokken sneeuw met een ingang."""
    L = _L(cv); s = SNOW; d = hx('#D8E4F0')
    for i, (a, h) in enumerate(((0.1, 0), (0.25, 12), (0.42, 24), (0.62, 34))):
        cube(L, o, x+a, x+2-a, y+a, y+2-a, h, h+12, [s, d][i % 2], V)
    cube(L, o, x+0.7, x+1.3, y+1.6, y+2.0, 0, 22, s, V)
    cube(L, o, x+0.82, x+1.18, y+1.99, y+2.0, 0, 16, hx('#3A4A6A'), V)
    finish(cv, L, V)
