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


# ---- speeltuin
def swing(cv, o, x, y, V):
    """Schommel: een rek met een zitje aan twee kettingen."""
    L = _L(cv); f = V['terra']; m = V['metal']
    for a in (0.1, 0.84):
        cube(L, o, x+a, x+a+0.06, y+0.2, y+0.26, 0, 70, f, V)
        cube(L, o, x+a, x+a+0.06, y+0.74, y+0.8, 0, 70, f, V)
        cube(L, o, x+a, x+a+0.06, y+0.2, y+0.8, 66, 70, f, V)
    cube(L, o, x+0.1, x+0.9, y+0.47, y+0.53, 70, 73, f, V)
    finish(cv, L, V); S = _L(cv)
    for a in (0.3, 0.66):
        cube(S, o, x+a, x+a+0.03, y+0.49, y+0.51, 16, 70, m, V)
    cube(S, o, x+0.26, x+0.74, y+0.4, y+0.6, 13, 16, V['geel'], V)
    finish(cv, S, V)


def slide(cv, o, x, y, V):
    """Glijbaan, 1 bij 2: een trapje achter, de baan naar voren."""
    L = _L(cv); c = V['geel']; m = V['metal']
    for a in (0.2, 0.74):
        cube(L, o, x+a, x+a+0.06, y+0.1, y+0.16, 0, 52, m, V)
        cube(L, o, x+a, x+a+0.06, y+0.5, y+0.56, 0, 52, m, V)
    for i in range(5):
        cube(L, o, x+0.26, x+0.74, y+0.1, y+0.16, 8+i*10, 10+i*10, m, V)
    cube(L, o, x+0.2, x+0.8, y+0.1, y+0.56, 50, 54, V['terra'], V)
    for i, (b, h) in enumerate(((0.56, 46), (0.76, 38), (0.96, 30), (1.16, 22), (1.36, 14), (1.56, 6))):
        cube(L, o, x+0.24, x+0.76, y+b, y+b+0.22, h, h+4, c, V)
        cube(L, o, x+0.2, x+0.24, y+b, y+b+0.22, h, h+8, shade(c, 0.1), V)
        cube(L, o, x+0.76, x+0.8, y+b, y+b+0.22, h, h+8, shade(c, 0.1), V)
    cube(L, o, x+0.24, x+0.76, y+1.78, y+1.92, 0, 6, c, V)
    finish(cv, L, V)


def seesaw(cv, o, x, y, V, tilt=1):
    """Wip, 2 bij 1: een balk over een bok, de ene kant omlaag."""
    L = _L(cv); c = V['groen']; m = V['metal']
    cube(L, o, x+0.85, x+1.15, y+0.35, y+0.65, 0, 14, m, V)
    for i in range(8):
        a = 0.08+i*0.23
        h = 14 + (i-3.5)*2.6*tilt
        cube(L, o, x+a, x+a+0.23, y+0.38, y+0.62, h, h+3, c, V)
    for (a, k) in ((0.2, -1), (1.72, 1)):
        h = 14 + k*9*tilt + 3
        cube(L, o, x+a, x+a+0.06, y+0.44, y+0.56, h, h+8, V['terra'], V)
    finish(cv, L, V)


def sandpit(cv, o, x, y, V):
    """Zandbak, 2 bij 2, met een rand om op te zitten."""
    L = _L(cv); w = V['wood']
    cube(L, o, x+0.05, x+1.95, y+0.05, y+1.95, 0, 6, SAND, V)
    for (a0, a1, b0, b1) in ((0.0, 2.0, 0.0, 0.16), (0.0, 2.0, 1.84, 2.0), (0.0, 0.16, 0.16, 1.84), (1.84, 2.0, 0.16, 1.84)):
        cube(L, o, x+a0, x+a1, y+b0, y+b1, 0, 12, w, V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.5, x+0.9, y+0.5, y+0.9, 6, 12, light(SAND, 0.06), V)
    cube(I, o, x+1.2, x+1.5, y+1.1, y+1.4, 6, 16, V['roze'], V)
    cube(I, o, x+1.18, x+1.52, y+1.08, y+1.42, 16, 18, light(V['roze'], 0.15), V)
    finish(cv, I, V)


def ball_pit(cv, o, x, y, V):
    """Ballenbak, 2 bij 2: zachte rand en een zee van ballen."""
    L = _L(cv); e = V['hemel']
    cube(L, o, x+0.05, x+1.95, y+0.05, y+1.95, 0, 10, light(e, 0.2), V)
    for (a0, a1, b0, b1) in ((0.0, 2.0, 0.0, 0.18), (0.0, 2.0, 1.82, 2.0), (0.0, 0.18, 0.18, 1.82), (1.82, 2.0, 0.18, 1.82)):
        cube(L, o, x+a0, x+a1, y+b0, y+b1, 0, 18, e, V)
    finish(cv, L, V); B = _L(cv)
    cols = [V['roze'], V['geel'], V['groen'], hx('#3A8AE0'), V['violet']]
    k = 0
    for i in range(6):
        for j in range(6):
            a = 0.22+i*0.27; b = 0.22+j*0.27
            h = 10 + ((i*7+j*3) % 3)
            cube(B, o, x+a, x+a+0.2, y+b, y+b+0.2, h, h+5, cols[k % 5], V); k += 1
    finish(cv, B, V)


def trampoline(cv, o, x, y, V):
    """Trampoline, 2 bij 2: een rond-ish mat op poten met een rand."""
    L = _L(cv); m = V['metal']; r = V['violet']
    for (a, b) in ((0.25, 0.25), (1.65, 0.25), (0.25, 1.65), (1.65, 1.65)):
        cube(L, o, x+a, x+a+0.1, y+b, y+b+0.1, 0, 12, m, V)
    cube(L, o, x+0.15, x+1.85, y+0.15, y+1.85, 12, 15, r, V)
    cube(L, o, x+0.3, x+1.7, y+0.3, y+1.7, 15, 15.5, hx('#2E2A3A'), V)
    finish(cv, L, V)


# ---- keukenhoek
CER = hx('#F4F2EE')


def _base(L, o, x, y, V, c=None):
    """Een keukenkastje met werkblad, waar het apparaat op staat."""
    c = c or V['cabinet']; top = V['counter']
    cube(L, o, x+0.06, x+0.94, y+0.08, y+0.88, 0, 3, shade(c, 0.3), V)
    cube(L, o, x+0.06, x+0.94, y+0.06, y+0.86, 3, 26, c, V)
    cube(L, o, x+0.12, x+0.88, y+0.86, y+0.88, 5, 23, shade(c, 0.06), V)
    cube(L, o, x+0.7, x+0.76, y+0.88, y+0.9, 15, 21, V['metal'], V)
    cube(L, o, x+0.04, x+0.96, y+0.04, y+0.9, 26, 29, top, V)


def dining_table(cv, o, x, y, V):
    """Eettafel, 2 bij 1: een loper over het blad, twee borden en een kan."""
    L = _L(cv); w = V['wood']; f = V['roze']
    for (a, b) in ((0.12, 0.14), (1.8, 0.14), (0.12, 0.76), (1.8, 0.76)):
        cube(L, o, x+a, x+a+0.08, y+b, y+b+0.08, 0, 22, shade(w, 0.1), V)
    cube(L, o, x+0.06, x+1.94, y+0.06, y+0.9, 22, 25, w, V)
    cube(L, o, x+0.04, x+1.96, y+0.28, y+0.68, 25, 25.5, f, V)
    cube(L, o, x+0.04, x+1.96, y+0.68, y+0.7, 19, 25.5, f, V)
    finish(cv, L, V); I = _L(cv)
    for a in (0.35, 1.4):
        cube(I, o, x+a, x+a+0.26, y+0.34, y+0.6, 25.5, 26.5, WHITE, V)
        cube(I, o, x+a+0.06, x+a+0.2, y+0.4, y+0.54, 26.5, 27, light(V['geel'], 0.1), V)
    cube(I, o, x+0.92, x+1.08, y+0.4, y+0.56, 25.5, 36, light(V['hemel'], 0.3), V)
    cube(I, o, x+0.94, x+1.06, y+0.42, y+0.54, 36, 37, WHITE, V)
    finish(cv, I, V)


def kitchen_island(cv, o, x, y, V):
    """Kookeiland, 2 bij 1: lades aan de voorkant, een snijplank op het blad."""
    L = _L(cv); c = V['groen']; top = V['counter']
    cube(L, o, x+0.06, x+1.94, y+0.1, y+0.86, 0, 3, shade(c, 0.3), V)
    cube(L, o, x+0.06, x+1.94, y+0.08, y+0.84, 3, 26, c, V)
    for i in range(3):
        a = 0.12+i*0.6
        cube(L, o, x+a, x+a+0.54, y+0.84, y+0.86, 15, 23, shade(c, 0.06), V)
        cube(L, o, x+a, x+a+0.54, y+0.84, y+0.86, 5, 13, shade(c, 0.06), V)
        cube(L, o, x+a+0.2, x+a+0.34, y+0.86, y+0.88, 18, 20, V['metal'], V)
        cube(L, o, x+a+0.2, x+a+0.34, y+0.86, y+0.88, 8, 10, V['metal'], V)
    cube(L, o, x+0.02, x+1.98, y+0.02, y+0.92, 26, 29, top, V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+1.45, x+1.85, y+0.2, y+0.5, 29, 30.5, V['wood'], V)
    cube(I, o, x+1.55, x+1.62, y+0.28, y+0.42, 30.5, 32, V['terra'], V)
    finish(cv, I, V)


def toaster(cv, o, x, y, V):
    """Broodrooster op een kastje; aan springen de boterhammen omhoog."""
    L = _L(cv); r = V['roze']
    _base(L, o, x, y, V)
    finish(cv, L, V); T = _L(cv)
    for a in (0.36, 0.52):
        cube(T, o, x+a, x+a+0.1, y+0.4, y+0.58, 34, 41, hx('#E8B870'), V)
    finish(cv, T, V); I = _L(cv)
    cube(I, o, x+0.28, x+0.72, y+0.36, y+0.62, 29, 40, r, V)
    for a in (0.36, 0.52):
        cube(I, o, x+a, x+a+0.1, y+0.4, y+0.58, 40, 40.5, hx('#2E2A3A'), V)
    cube(I, o, x+0.72, x+0.76, y+0.46, y+0.52, 34, 37, V['metal'], V)
    cube(I, o, x+0.3, x+0.36, y+0.62, y+0.63, 31, 33, hx('#F0A030'), V)
    finish(cv, I, V)


def microwave(cv, o, x, y, V):
    """Magnetron op een kastje; aan brandt het lampje achter het raam."""
    L = _L(cv); m = V['metal']
    _base(L, o, x, y, V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.12, x+0.88, y+0.22, y+0.76, 29, 46, CER, V)
    cube(I, o, x+0.16, x+0.64, y+0.76, y+0.78, 32, 44, hx('#FFE9A8'), V)
    cube(I, o, x+0.7, x+0.84, y+0.76, y+0.78, 40, 43, hx('#4AC07A'), V)
    for h in (33, 36):
        cube(I, o, x+0.72, x+0.82, y+0.76, y+0.79, h, h+2, m, V)
    finish(cv, I, V)


def dishwasher(cv, o, x, y, V):
    """Vaatwasser onder het werkblad; aan brandt het lampje en dampt hij."""
    L = _L(cv); m = V['metal']
    cube(L, o, x+0.06, x+0.94, y+0.08, y+0.88, 0, 3, shade(CER, 0.3), V)
    cube(L, o, x+0.06, x+0.94, y+0.06, y+0.86, 3, 26, CER, V)
    cube(L, o, x+0.1, x+0.9, y+0.86, y+0.88, 4, 20, shade(CER, 0.04), V)
    cube(L, o, x+0.1, x+0.9, y+0.86, y+0.88, 21, 25, m, V)
    cube(L, o, x+0.3, x+0.7, y+0.88, y+0.9, 17, 19, m, V)
    cube(L, o, x+0.76, x+0.84, y+0.88, y+0.89, 22, 24, hx('#4AC07A'), V)
    cube(L, o, x+0.04, x+0.96, y+0.04, y+0.9, 26, 29, V['counter'], V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.2, x+0.5, y+0.25, y+0.55, 29, 30, WHITE, V)
    cube(I, o, x+0.21, x+0.49, y+0.26, y+0.54, 30, 31, WHITE, V)
    cube(I, o, x+0.6, x+0.74, y+0.3, y+0.44, 29, 36, light(V['hemel'], 0.3), V)
    finish(cv, I, V)


def pedal_bin(cv, o, x, y, V):
    """Pedaalemmer; aan staat het deksel open."""
    L = _L(cv); c = V['hemel']
    cube(L, o, x+0.28, x+0.72, y+0.28, y+0.72, 0, 24, c, V)
    cube(L, o, x+0.3, x+0.7, y+0.72, y+0.73, 2, 22, light(c, 0.1), V)
    cube(L, o, x+0.4, x+0.6, y+0.73, y+0.84, 0, 3, V['metal'], V)
    finish(cv, L, V); D = _L(cv)
    cube(D, o, x+0.26, x+0.74, y+0.26, y+0.74, 24, 27, light(c, 0.15), V)
    cube(D, o, x+0.44, x+0.56, y+0.44, y+0.56, 27, 28.5, V['metal'], V)
    finish(cv, D, V)


# ---- losse stukken
STRIP = hx('#FFFDF6')


def disco_ball(cv, o, x, y, V):
    """Discobal aan een standaard; aan glimmen de spiegeltjes in kleur."""
    L = _L(cv); m = V['metal']; k = hx('#2E2A3A')
    cube(L, o, x+0.2, x+0.5, y+0.2, y+0.5, 0, 3, k, V)
    cube(L, o, x+0.32, x+0.38, y+0.32, y+0.38, 3, 80, k, V)
    cube(L, o, x+0.32, x+0.62, y+0.47, y+0.53, 78, 80, k, V)
    cube(L, o, x+0.58, x+0.6, y+0.49, y+0.51, 68, 78, m, V)
    finish(cv, L, V); B = _L(cv)
    cube(B, o, x+0.44, x+0.76, y+0.34, y+0.66, 50, 68, hx('#D8DCE4'), V)
    for (a, b, h, c) in ((0.44, 0.66, 62, '#FF6A8A'), (0.56, 0.66, 56, '#8ADCF0'), (0.68, 0.66, 60, '#FFD84A'),
                         (0.76, 0.4, 54, '#FF6A8A'), (0.76, 0.52, 62, '#8ADCF0'), (0.48, 0.66, 52, '#FFD84A')):
        cube(B, o, x+a, x+a+0.06 if b > 0.6 else x+a+0.01, y+b, y+b+(0.01 if b > 0.6 else 0.06), h, h+3, hx(c), V)
    finish(cv, B, V)


def photo_booth(cv, o, x, y, V):
    """Fotohokje met een gordijn; aan flitst het en komt er een strookje uit."""
    L = _L(cv); c = V['roze']; f = V['geel']
    cube(L, o, x+0.08, x+0.92, y+0.08, y+0.9, 0, 84, CER, V)
    cube(L, o, x+0.08, x+0.92, y+0.9, y+0.92, 74, 84, c, V)
    cube(L, o, x+0.18, x+0.82, y+0.9, y+0.92, 8, 70, c, V)
    for a in (0.3, 0.46, 0.62):
        cube(L, o, x+a, x+a+0.04, y+0.92, y+0.93, 8, 70, shade(c, 0.12), V)
    cube(L, o, x+0.92, x+0.94, y+0.3, y+0.7, 36, 40, hx('#2E2A3A'), V)
    cube(L, o, x+0.2, x+0.8, y+0.3, y+0.7, 84, 92, f, V)
    cube(L, o, x+0.44, x+0.56, y+0.7, y+0.72, 86, 90, hx('#FFF4D0'), V)
    finish(cv, L, V); S = _L(cv)
    cube(S, o, x+0.94, x+0.95, y+0.44, y+0.56, 22, 38, STRIP, V)
    for h in (25, 30, 35):
        cube(S, o, x+0.95, x+0.955, y+0.46, y+0.54, h, h+3, V['hemel'], V)
    finish(cv, S, V)


def hammock(cv, o, x, y, V):
    """Hangmat, 2 bij 1, tussen twee palen; in het midden zak je erin."""
    L = _L(cv); w = V['wood']; c = V['groen']
    for a in (0.04, 1.86):
        cube(L, o, x+a, x+a+0.1, y+0.44, y+0.56, 0, 40, w, V)
    for (a0, a1, h) in ((0.14, 0.3, 30), (0.3, 0.5, 23), (0.5, 0.75, 17), (0.75, 1.25, 14),
                        (1.25, 1.5, 17), (1.5, 1.7, 23), (1.7, 1.86, 30)):
        cube(L, o, x+a0, x+a1, y+0.32, y+0.68, h, h+3, c, V)
        cube(L, o, x+a0, x+a1, y+0.48, y+0.52, h+3, h+3.5, WHITE, V)
    finish(cv, L, V)


def beanbag(cv, o, x, y, V):
    """Zitzak: een zachte hoop met een rug achterin."""
    L = _L(cv); c = V['violet']
    cube(L, o, x+0.14, x+0.86, y+0.14, y+0.86, 0, 8, c, V)
    cube(L, o, x+0.18, x+0.82, y+0.2, y+0.82, 8, 13, light(c, 0.05), V)
    cube(L, o, x+0.18, x+0.82, y+0.16, y+0.42, 13, 24, c, V)
    cube(L, o, x+0.24, x+0.76, y+0.18, y+0.38, 24, 27, light(c, 0.08), V)
    finish(cv, L, V)


def lava_lamp(cv, o, x, y, V):
    """Lavalamp; aan gloeit het glas en drijven de bellen omhoog."""
    L = _L(cv); m = V['metal']
    cube(L, o, x+0.34, x+0.66, y+0.34, y+0.66, 0, 8, m, V)
    cube(L, o, x+0.38, x+0.62, y+0.38, y+0.62, 8, 36, hx('#B89AF0'), V)
    cube(L, o, x+0.4, x+0.6, y+0.4, y+0.6, 36, 42, m, V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.42, x+0.54, y+0.62, y+0.63, 11, 16, hx('#FF8A3D'), V)
    cube(I, o, x+0.48, x+0.58, y+0.62, y+0.63, 20.5, 24, hx('#FF8A3D'), V)
    finish(cv, I, V)


def grandfather_clock(cv, o, x, y, V):
    """Staande klok met een slinger achter het glas."""
    L = _L(cv); w = V['wood']; d = shade(w, 0.15)
    cube(L, o, x+0.2, x+0.8, y+0.24, y+0.76, 0, 6, d, V)
    cube(L, o, x+0.26, x+0.74, y+0.28, y+0.72, 6, 62, w, V)
    cube(L, o, x+0.2, x+0.8, y+0.22, y+0.78, 62, 88, w, V)
    cube(L, o, x+0.18, x+0.82, y+0.2, y+0.8, 88, 92, d, V)
    cube(L, o, x+0.3, x+0.7, y+0.72, y+0.73, 12, 56, hx('#3A3550'), V)
    cube(L, o, x+0.28, x+0.72, y+0.78, y+0.79, 66, 84, CER, V)
    cube(L, o, x+0.49, x+0.51, y+0.79, y+0.8, 74, 82, INK, V)
    cube(L, o, x+0.5, x+0.62, y+0.79, y+0.8, 74, 76, INK, V)
    finish(cv, L, V); P_ = _L(cv)
    cube(P_, o, x+0.485, x+0.515, y+0.73, y+0.74, 26, 54, hx('#D8B048'), V)
    cube(P_, o, x+0.44, x+0.56, y+0.73, y+0.745, 18, 26, hx('#D8B048'), V)
    finish(cv, P_, V)


# ---- kamperen
FLAME = (hx('#F0A030'), hx('#FFD84A'), hx('#FFF4D0'))
LOG = hx('#7A5232')


def tent(cv, o, x, y, V):
    """Tent, 2 bij 2: een nok over twee schuine doeken; aan brandt binnen een lampje."""
    L = _L(cv); c = V['groen']; d = shade(c, 0.12)
    cube(L, o, x+0.1, x+1.9, y+0.1, y+1.9, 0, 2, shade(c, 0.3), V)
    for i in range(8):
        a = 0.15+i*0.1
        h = 6+i*6
        cube(L, o, x+a, x+a+0.1, y+0.15, y+1.78, 0, h, c, V)
        cube(L, o, x+1.75-i*0.1, x+1.85-i*0.1, y+0.15, y+1.78, 0, h, d, V)
    cube(L, o, x+0.95, x+1.05, y+0.15, y+1.78, 0, 52, c, V)
    cube(L, o, x+0.65, x+1.35, y+1.78, y+1.8, 0, 26, hx('#FFE9A8'), V)
    cube(L, o, x+0.8, x+1.2, y+1.78, y+1.8, 26, 38, hx('#FFE9A8'), V)
    cube(L, o, x+0.96, x+1.04, y+1.78, y+1.95, 52, 60, V['wood'], V)
    for a in (0.08, 1.84):
        cube(L, o, x+a, x+a+0.08, y+1.86, y+1.94, 0, 4, V['metal'], V)
    finish(cv, L, V)


def campfire(cv, o, x, y, V):
    """Kampvuur in een kring van stenen; aan laaien de vlammen op."""
    L = _L(cv); s = hx('#9A94A8')
    for (a, b) in ((0.15, 0.4), (0.4, 0.15), (0.65, 0.4), (0.4, 0.68), (0.2, 0.18), (0.62, 0.18), (0.2, 0.64), (0.62, 0.64)):
        cube(L, o, x+a, x+a+0.18, y+b, y+b+0.16, 0, 6, s, V)
    cube(L, o, x+0.3, x+0.7, y+0.44, y+0.56, 2, 7, LOG, V)
    cube(L, o, x+0.44, x+0.56, y+0.3, y+0.7, 4, 9, shade(LOG, 0.1), V)
    finish(cv, L, V); F = _L(cv)
    cube(F, o, x+0.36, x+0.64, y+0.36, y+0.64, 9, 20, FLAME[0], V)
    cube(F, o, x+0.42, x+0.58, y+0.42, y+0.58, 20, 30, FLAME[1], V)
    cube(F, o, x+0.46, x+0.54, y+0.46, y+0.54, 30, 36, FLAME[2], V)
    finish(cv, F, V)


def camp_chair(cv, o, x, y, V):
    """Klapstoel: een doek tussen gekruiste poten, met een bekerhouder."""
    L = _L(cv); c = V['hemel']; m = V['metal']
    for (a, b) in ((0.22, 0.25), (0.72, 0.25), (0.22, 0.72), (0.72, 0.72)):
        cube(L, o, x+a, x+a+0.06, y+b, y+b+0.06, 0, 16, m, V)
    cube(L, o, x+0.22, x+0.78, y+0.28, y+0.75, 13, 16, c, V)
    cube(L, o, x+0.22, x+0.78, y+0.22, y+0.28, 16, 40, c, V)
    for a in (0.18, 0.78):
        cube(L, o, x+a, x+a+0.04, y+0.3, y+0.7, 24, 26, m, V)
    cube(L, o, x+0.8, x+0.9, y+0.6, y+0.7, 22, 26, shade(c, 0.15), V)
    finish(cv, L, V)


def cool_box(cv, o, x, y, V):
    """Koelbox met een hengsel; open het deksel en pak er iets uit."""
    L = _L(cv); c = V['roze']
    cube(L, o, x+0.18, x+0.82, y+0.26, y+0.74, 0, 18, c, V)
    cube(L, o, x+0.2, x+0.8, y+0.74, y+0.75, 3, 15, WHITE, V)
    finish(cv, L, V); D = _L(cv)
    cube(D, o, x+0.16, x+0.84, y+0.24, y+0.76, 18, 22, WHITE, V)
    cube(D, o, x+0.18, x+0.22, y+0.46, y+0.54, 22, 28, V['metal'], V)
    cube(D, o, x+0.78, x+0.82, y+0.46, y+0.54, 22, 28, V['metal'], V)
    cube(D, o, x+0.18, x+0.82, y+0.46, y+0.54, 28, 30, V['metal'], V)
    finish(cv, D, V)


def camp_lamp(cv, o, x, y, V):
    """Campinglamp aan een haak op een stok in een boomstronk."""
    L = _L(cv); m = V['metal']
    cube(L, o, x+0.25, x+0.75, y+0.25, y+0.75, 0, 12, LOG, V)
    cube(L, o, x+0.28, x+0.72, y+0.28, y+0.72, 12, 13, hx('#D8B888'), V)
    cube(L, o, x+0.46, x+0.54, y+0.46, y+0.54, 13, 70, shade(LOG, 0.1), V)
    cube(L, o, x+0.46, x+0.74, y+0.47, y+0.53, 66, 70, shade(LOG, 0.1), V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.68, x+0.7, y+0.49, y+0.51, 56, 66, m, V)
    cube(I, o, x+0.6, x+0.78, y+0.41, y+0.59, 53, 56, hx('#2E2A3A'), V)
    cube(I, o, x+0.62, x+0.76, y+0.43, y+0.57, 41, 53, hx('#FFE9A8'), V)
    cube(I, o, x+0.6, x+0.78, y+0.41, y+0.59, 38, 41, hx('#2E2A3A'), V)
    finish(cv, I, V)


def canoe(cv, o, x, y, V):
    """Kano, 1 bij 2, op de kant gelegd, met een peddel erin."""
    L = _L(cv); c = V['terra']
    for (b0, b1, a0, a1) in ((0.1, 0.3, 0.38, 0.62), (0.3, 0.55, 0.26, 0.74), (0.55, 1.45, 0.2, 0.8),
                             (1.45, 1.7, 0.26, 0.74), (1.7, 1.9, 0.38, 0.62)):
        cube(L, o, x+a0, x+a1, y+b0, y+b1, 0, 12, c, V)
    cube(L, o, x+0.26, x+0.74, y+0.6, y+1.4, 10, 12.5, light(c, 0.25), V)
    for b in (0.75, 1.2):
        cube(L, o, x+0.22, x+0.78, y+b, y+b+0.08, 12, 13, V['wood'], V)
    finish(cv, L, V); P_ = _L(cv)
    cube(P_, o, x+0.46, x+0.52, y+0.4, y+1.5, 13, 14.5, V['wood'], V)
    cube(P_, o, x+0.4, x+0.58, y+1.5, y+1.8, 13, 14.5, V['geel'], V)
    finish(cv, P_, V)


# ---- feest
def cake(cv, o, x, y, V):
    """Taart op een taartplateau, met kaarsjes; aan branden ze."""
    L = _L(cv); c = V['roze']
    cube(L, o, x+0.4, x+0.6, y+0.4, y+0.6, 0, 14, WHITE, V)
    cube(L, o, x+0.18, x+0.82, y+0.18, y+0.82, 14, 16, WHITE, V)
    cube(L, o, x+0.22, x+0.78, y+0.22, y+0.78, 16, 26, hx('#F4E0C0'), V)
    cube(L, o, x+0.21, x+0.79, y+0.21, y+0.79, 22, 23, c, V)
    cube(L, o, x+0.21, x+0.79, y+0.21, y+0.79, 26, 29, c, V)
    for (a, b) in ((0.3, 0.3), (0.62, 0.3), (0.3, 0.62), (0.62, 0.62)):
        cube(L, o, x+a+0.02, x+a+0.06, y+b+0.02, y+b+0.06, 29, 31, hx('#E04040'), V)
    finish(cv, L, V); K = _L(cv)
    for (a, b, k) in ((0.38, 0.38, '#8ADCF0'), (0.56, 0.38, '#FFD84A'), (0.38, 0.56, '#4AC07A'), (0.56, 0.56, '#8A6AF0')):
        cube(K, o, x+a, x+a+0.05, y+b, y+b+0.05, 29, 37, hx(k), V)
    finish(cv, K, V); F = _L(cv)
    for (a, b) in ((0.38, 0.38), (0.56, 0.38), (0.38, 0.56), (0.56, 0.56)):
        cube(F, o, x+a, x+a+0.05, y+b, y+b+0.05, 38, 41, hx('#FFC040'), V)
    finish(cv, F, V)


def confetti_cannon(cv, o, x, y, V):
    """Confettikanon op een voet, schuin omhoog gericht."""
    L = _L(cv); c = V['violet']; m = V['metal']
    cube(L, o, x+0.25, x+0.75, y+0.25, y+0.75, 0, 6, hx('#2E2A3A'), V)
    cube(L, o, x+0.44, x+0.56, y+0.44, y+0.56, 6, 14, m, V)
    for i in range(5):
        cube(L, o, x+0.38, x+0.62, y+0.34+i*0.08, y+0.46+i*0.08, 14+i*6, 22+i*6, c, V)
    cube(L, o, x+0.36, x+0.64, y+0.7, y+0.8, 38, 46, V['geel'], V)
    cube(L, o, x+0.4, x+0.6, y+0.74, y+0.8, 46, 47, hx('#2E2A3A'), V)
    finish(cv, L, V)


def balloons(cv, o, x, y, V):
    """Een bos ballonnen aan touwtjes, vastgemaakt aan een gewichtje."""
    L = _L(cv)
    cube(L, o, x+0.4, x+0.6, y+0.4, y+0.6, 0, 6, V['metal'], V)
    finish(cv, L, V); B = _L(cv)
    for (a, b, h, k) in ((0.3, 0.42, 60, V['roze']), (0.56, 0.32, 66, V['geel']), (0.5, 0.6, 72, hx('#3A8AE0')),
                         (0.22, 0.62, 52, V['groen'])):
        cube(B, o, x+0.49, x+0.51, y+0.49, y+0.51, 6, 8, WHITE, V)
        cube(B, o, x+a+0.09, x+a+0.11, y+b+0.09, y+b+0.11, 8, h, WHITE, V)
        cube(B, o, x+a, x+a+0.2, y+b, y+b+0.2, h, h+14, k, V)
        cube(B, o, x+a+0.04, x+a+0.16, y+b+0.04, y+b+0.16, h+14, h+16, k, V)
    finish(cv, B, V)


def buffet(cv, o, x, y, V):
    """Buffettafel, 2 bij 1, met een kleed, een bowl en hapjes."""
    L = _L(cv); c = V['hemel']
    for (a, b) in ((0.1, 0.12), (1.82, 0.12), (0.1, 0.78), (1.82, 0.78)):
        cube(L, o, x+a, x+a+0.08, y+b, y+b+0.08, 0, 22, V['metal'], V)
    cube(L, o, x+0.04, x+1.96, y+0.06, y+0.92, 22, 25, c, V)
    cube(L, o, x+0.04, x+1.96, y+0.9, y+0.92, 12, 22, c, V)
    for i in range(6):
        cube(L, o, x+0.12+i*0.31, x+0.26+i*0.31, y+0.92, y+0.93, 14, 20, WHITE, V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.25, x+0.65, y+0.25, y+0.65, 25, 33, light(c, 0.5), V)
    cube(I, o, x+0.28, x+0.62, y+0.28, y+0.62, 33, 33.5, hx('#E04070'), V)
    for (a, k) in ((1.0, '#E8A050'), (1.35, '#F4E0C0'), (1.65, '#4AC07A')):
        cube(I, o, x+a, x+a+0.22, y+0.35, y+0.6, 25, 26, WHITE, V)
        cube(I, o, x+a+0.04, x+a+0.18, y+0.4, y+0.55, 26, 29, hx(k), V)
    finish(cv, I, V)


def pinata(cv, o, x, y, V):
    """Pinata in de vorm van een ezeltje aan een galg."""
    L = _L(cv); w = V['wood']; c = V['geel']
    cube(L, o, x+0.1, x+0.4, y+0.35, y+0.65, 0, 3, w, V)
    cube(L, o, x+0.2, x+0.28, y+0.46, y+0.54, 3, 80, w, V)
    cube(L, o, x+0.2, x+0.7, y+0.46, y+0.54, 76, 80, w, V)
    finish(cv, L, V); P_ = _L(cv)
    cube(P_, o, x+0.6, x+0.62, y+0.49, y+0.51, 58, 76, WHITE, V)
    cube(P_, o, x+0.42, x+0.8, y+0.4, y+0.6, 42, 56, c, V)
    cube(P_, o, x+0.42, x+0.8, y+0.4, y+0.6, 46, 48, V['roze'], V)
    cube(P_, o, x+0.42, x+0.8, y+0.4, y+0.6, 51, 53, hx('#3A8AE0'), V)
    cube(P_, o, x+0.74, x+0.88, y+0.44, y+0.56, 52, 62, c, V)
    for a in (0.46, 0.72):
        cube(P_, o, x+a, x+a+0.05, y+0.44, y+0.56, 34, 42, c, V)
    finish(cv, P_, V)


def bouncy_castle(cv, o, x, y, V):
    """Springkussen, 2 bij 2: dikke wanden met torentjes en een zachte vloer."""
    L = _L(cv); c = V['roze']; e = V['geel']
    cube(L, o, x+0.05, x+1.95, y+0.05, y+1.95, 0, 8, e, V)
    for (a0, a1, b0, b1) in ((0.05, 1.95, 0.05, 0.3), (0.05, 0.3, 0.3, 1.95), (1.7, 1.95, 0.3, 1.95)):
        cube(L, o, x+a0, x+a1, y+b0, y+b1, 8, 30, c, V)
    for (a, b) in ((0.05, 0.05), (1.65, 0.05), (0.05, 1.65), (1.65, 1.65)):
        cube(L, o, x+a, x+a+0.3, y+b, y+b+0.3, 8, 42, hx('#3A8AE0'), V)
        cube(L, o, x+a+0.05, x+a+0.25, y+b+0.05, y+b+0.25, 42, 48, V['geel'], V)
    finish(cv, L, V); F = _L(cv)
    cube(F, o, x+0.3, x+1.7, y+0.3, y+1.95, 8, 10, light(e, 0.1), V)
    finish(cv, F, V)


# ---- tuin
def barbecue(cv, o, x, y, V):
    """Barbecue op drie poten; aan gloeien de kolen en liggen er worstjes op."""
    L = _L(cv); k = hx('#2E2A3A'); m = V['metal']
    for (a, b) in ((0.24, 0.3), (0.7, 0.3), (0.47, 0.72)):
        cube(L, o, x+a, x+a+0.06, y+b, y+b+0.06, 0, 22, m, V)
    cube(L, o, x+0.2, x+0.8, y+0.22, y+0.8, 22, 32, k, V)
    cube(L, o, x+0.24, x+0.76, y+0.26, y+0.76, 32, 33, hx('#F0A030'), V)
    cube(L, o, x+0.22, x+0.78, y+0.24, y+0.78, 33, 33.5, m, V)
    cube(L, o, x+0.8, x+0.94, y+0.47, y+0.53, 30, 32, V['wood'], V)
    finish(cv, L, V); W = _L(cv)
    for b in (0.34, 0.48, 0.62):
        cube(W, o, x+0.3, x+0.66, y+b, y+b+0.08, 33.5, 36, hx('#B85A3A'), V)
    finish(cv, W, V)


def sprinkler(cv, o, x, y, V):
    """Tuinsproeier op een pin, met een slang; aan spuit hij water rond."""
    L = _L(cv); c = V['geel']; g = V['groen']
    for i in range(4):
        cube(L, o, x+0.05+i*0.1, x+0.15+i*0.1, y+0.78-i*0.06, y+0.86-i*0.06, 0, 2, g, V)
    cube(L, o, x+0.42, x+0.58, y+0.42, y+0.58, 0, 4, c, V)
    cube(L, o, x+0.47, x+0.53, y+0.47, y+0.53, 4, 14, V['metal'], V)
    cube(L, o, x+0.3, x+0.7, y+0.46, y+0.54, 14, 16, c, V)
    finish(cv, L, V)


def pond(cv, o, x, y, V):
    """Vijver, 2 bij 2, met stenen rand, een waterlelie en vissen."""
    L = _L(cv); s = hx('#9A94A8'); w = hx('#5AB8E0')
    cube(L, o, x+0.15, x+1.85, y+0.15, y+1.85, 0, 2, w, V)
    for (a0, a1, b0, b1) in ((0.05, 1.95, 0.05, 0.2), (0.05, 1.95, 1.8, 1.95), (0.05, 0.2, 0.2, 1.8), (1.8, 1.95, 0.2, 1.8)):
        cube(L, o, x+a0, x+a1, y+b0, y+b1, 0, 5, s, V)
    cube(L, o, x+1.2, x+1.5, y+0.4, y+0.7, 2, 2.5, V['groen'], V)
    cube(L, o, x+1.3, x+1.4, y+0.5, y+0.6, 2.5, 4, V['roze'], V)
    finish(cv, L, V); F = _L(cv)
    for (a, b) in ((0.5, 0.6), (0.9, 1.3), (1.4, 1.2)):
        cube(F, o, x+a, x+a+0.2, y+b, y+b+0.08, 1, 2.2, hx('#FF8A3D'), V)
    finish(cv, F, V)


def birdhouse(cv, o, x, y, V):
    """Vogelhuisje op een paal; soms zit het vogeltje voor het gat."""
    L = _L(cv); w = V['wood']; r = V['terra']
    cube(L, o, x+0.44, x+0.56, y+0.44, y+0.56, 0, 50, shade(w, 0.1), V)
    cube(L, o, x+0.3, x+0.7, y+0.32, y+0.68, 50, 66, w, V)
    cube(L, o, x+0.44, x+0.56, y+0.68, y+0.69, 56, 62, hx('#2E2A3A'), V)
    cube(L, o, x+0.46, x+0.54, y+0.68, y+0.76, 53, 54, shade(w, 0.1), V)
    cube(L, o, x+0.24, x+0.76, y+0.26, y+0.74, 66, 68, r, V)
    cube(L, o, x+0.32, x+0.68, y+0.34, y+0.66, 68, 71, r, V)
    finish(cv, L, V); B = _L(cv)
    cube(B, o, x+0.44, x+0.56, y+0.7, y+0.8, 54, 60, hx('#3A8AE0'), V)
    cube(B, o, x+0.47, x+0.53, y+0.8, y+0.83, 57, 58, V['geel'], V)
    finish(cv, B, V)


def wheelbarrow(cv, o, x, y, V):
    """Kruiwagen vol aarde, met een plantje erin."""
    L = _L(cv); c = V['groen']; k = hx('#2E2A3A')
    cube(L, o, x+0.44, x+0.56, y+0.08, y+0.24, 0, 10, k, V)
    for a in (0.3, 0.64):
        cube(L, o, x+a, x+a+0.06, y+0.7, y+0.76, 0, 10, V['metal'], V)
        cube(L, o, x+a, x+a+0.06, y+0.78, y+0.96, 12, 14, V['wood'], V)
    cube(L, o, x+0.28, x+0.72, y+0.2, y+0.78, 8, 20, c, V)
    cube(L, o, x+0.32, x+0.68, y+0.24, y+0.74, 20, 20.5, hx('#6A4A32'), V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.42, x+0.58, y+0.4, y+0.56, 20.5, 28, V['groen'], V)
    cube(I, o, x+0.46, x+0.54, y+0.44, y+0.52, 28, 31, V['roze'], V)
    finish(cv, I, V)


def gnome(cv, o, x, y, V):
    """Tuinkabouter met een puntmuts; dubbelklik en hij zwaait."""
    L = _L(cv); r = hx('#E04040'); b = hx('#3A8AE0')
    cube(L, o, x+0.36, x+0.64, y+0.36, y+0.64, 0, 4, V['wood'], V)
    cube(L, o, x+0.38, x+0.62, y+0.38, y+0.62, 4, 18, b, V)
    cube(L, o, x+0.4, x+0.6, y+0.4, y+0.6, 18, 22, hx('#5A3A2A'), V)
    cube(L, o, x+0.4, x+0.6, y+0.6, y+0.64, 10, 22, WHITE, V)
    cube(L, o, x+0.41, x+0.59, y+0.41, y+0.59, 22, 28, hx('#F4C8A0'), V)
    cube(L, o, x+0.39, x+0.61, y+0.39, y+0.61, 28, 32, r, V)
    cube(L, o, x+0.43, x+0.57, y+0.43, y+0.57, 32, 37, r, V)
    cube(L, o, x+0.47, x+0.53, y+0.47, y+0.53, 37, 41, r, V)
    finish(cv, L, V); A = _L(cv)
    cube(A, o, x+0.62, x+0.68, y+0.47, y+0.53, 12, 20, hx('#F4C8A0'), V)
    finish(cv, A, V)


# ---- sport
ORANGE = hx('#F07A30')


def hoop(cv, o, x, y, V):
    """Basketbalpaal met bord en ring; de bal ligt ernaast tot je gooit."""
    L = _L(cv); m = V['metal']
    cube(L, o, x+0.3, x+0.7, y+0.2, y+0.5, 0, 6, hx('#2E2A3A'), V)
    cube(L, o, x+0.46, x+0.54, y+0.3, y+0.38, 6, 84, m, V)
    cube(L, o, x+0.46, x+0.54, y+0.38, y+0.5, 80, 84, m, V)
    cube(L, o, x+0.2, x+0.8, y+0.5, y+0.53, 76, 100, WHITE, V)
    cube(L, o, x+0.38, x+0.62, y+0.53, y+0.54, 80, 90, hx('#E04040'), V)
    for (a0, a1, b0, b1) in ((0.38, 0.62, 0.54, 0.58), (0.38, 0.62, 0.78, 0.82), (0.38, 0.42, 0.58, 0.78), (0.58, 0.62, 0.58, 0.78)):
        cube(L, o, x+a0, x+a1, y+b0, y+b1, 80, 81.5, hx('#E04040'), V)
    finish(cv, L, V); B = _L(cv)
    cube(B, o, x+0.66, x+0.86, y+0.7, y+0.9, 0, 11, ORANGE, V)
    finish(cv, B, V)


def punching_bag(cv, o, x, y, V):
    """Boksbal aan een galg; geef hem een duw en hij zwaait."""
    L = _L(cv); m = V['metal']
    cube(L, o, x+0.1, x+0.4, y+0.35, y+0.65, 0, 3, hx('#2E2A3A'), V)
    cube(L, o, x+0.21, x+0.29, y+0.46, y+0.54, 3, 84, m, V)
    cube(L, o, x+0.21, x+0.7, y+0.46, y+0.54, 80, 84, m, V)
    finish(cv, L, V); B = _L(cv)
    cube(B, o, x+0.59, x+0.61, y+0.49, y+0.51, 66, 80, m, V)
    cube(B, o, x+0.48, x+0.72, y+0.38, y+0.62, 22, 66, hx('#E04040'), V)
    cube(B, o, x+0.48, x+0.72, y+0.38, y+0.62, 58, 61, hx('#2E2A3A'), V)
    finish(cv, B, V)


def exercise_bike(cv, o, x, y, V):
    """Hometrainer met een schermpje; aan draaien de pedalen en telt hij."""
    L = _L(cv); c = V['hemel']; k = hx('#2E2A3A')
    cube(L, o, x+0.35, x+0.65, y+0.1, y+0.9, 0, 3, k, V)
    cube(L, o, x+0.44, x+0.56, y+0.62, y+0.8, 3, 26, c, V)
    cube(L, o, x+0.4, x+0.6, y+0.3, y+0.62, 3, 18, c, V)
    cube(L, o, x+0.42, x+0.58, y+0.32, y+0.48, 18, 32, c, V)
    cube(L, o, x+0.38, x+0.62, y+0.28, y+0.46, 32, 35, k, V)
    cube(L, o, x+0.44, x+0.56, y+0.74, y+0.84, 26, 46, c, V)
    cube(L, o, x+0.3, x+0.7, y+0.78, y+0.84, 46, 48, k, V)
    cube(L, o, x+0.42, x+0.58, y+0.84, y+0.86, 40, 46, hx('#3A8AE0'), V)
    finish(cv, L, V); P_ = _L(cv)
    cube(P_, o, x+0.3, x+0.4, y+0.5, y+0.58, 8, 10, k, V)
    cube(P_, o, x+0.6, x+0.7, y+0.5, y+0.58, 14, 16, k, V)
    finish(cv, P_, V)


def ping_pong(cv, o, x, y, V):
    """Tafeltennistafel, 2 bij 1, met een netje en twee batjes."""
    L = _L(cv); g = hx('#2E7A5A'); m = V['metal']
    for (a, b) in ((0.15, 0.15), (1.78, 0.15), (0.15, 0.78), (1.78, 0.78)):
        cube(L, o, x+a, x+a+0.07, y+b, y+b+0.07, 0, 20, m, V)
    cube(L, o, x+0.04, x+1.96, y+0.06, y+0.94, 20, 22, g, V)
    cube(L, o, x+0.04, x+1.96, y+0.49, y+0.51, 22, 22.3, WHITE, V)
    cube(L, o, x+0.99, x+1.01, y+0.02, y+0.98, 22, 27, WHITE, V)
    finish(cv, L, V); I = _L(cv)
    cube(I, o, x+0.3, x+0.48, y+0.2, y+0.38, 22, 23, hx('#E04040'), V)
    cube(I, o, x+1.5, x+1.68, y+0.6, y+0.78, 22, 23, hx('#2E2A3A'), V)
    finish(cv, I, V); B = _L(cv)
    cube(B, o, x+0.7, x+0.76, y+0.46, y+0.52, 30, 33, WHITE, V)
    finish(cv, B, V)


def goal(cv, o, x, y, V):
    """Voetbaldoel, 2 bij 1, met een net; de bal ligt ervoor."""
    L = _L(cv); w = WHITE; n = hx('#D8DCE4')
    for a in (0.05, 1.89):
        cube(L, o, x+a, x+a+0.06, y+0.7, y+0.76, 0, 46, w, V)
        cube(L, o, x+a, x+a+0.06, y+0.1, y+0.7, 0, 3, w, V)
    cube(L, o, x+0.05, x+1.95, y+0.7, y+0.76, 46, 50, w, V)
    cube(L, o, x+0.11, x+1.89, y+0.1, y+0.12, 3, 40, n, V)
    for i in range(6):
        cube(L, o, x+0.2+i*0.3, x+0.22+i*0.3, y+0.12, y+0.14, 3, 40, w, V)
    finish(cv, L, V); B = _L(cv)
    cube(B, o, x+0.9, x+1.1, y+0.85, y+1.0, 0, 9, WHITE, V)
    cube(B, o, x+0.96, x+1.04, y+0.84, y+0.86, 3, 6, hx('#2E2A3A'), V)
    finish(cv, B, V)


def weights(cv, o, x, y, V):
    """Halterrek met drie paar gewichten."""
    L = _L(cv); k = hx('#2E2A3A'); m = V['metal']; c = V['roze']
    for a in (0.15, 0.8):
        cube(L, o, x+a, x+a+0.06, y+0.3, y+0.7, 0, 22, k, V)
    for h in (8, 20):
        cube(L, o, x+0.15, x+0.86, y+0.3, y+0.7, h, h+2, k, V)
    for (b, h) in ((0.36, 22), (0.56, 22), (0.46, 10)):
        cube(L, o, x+0.22, x+0.78, y+b+0.03, y+b+0.05, h, h+2, m, V)
        for a in (0.22, 0.68):
            cube(L, o, x+a, x+a+0.1, y+b, y+b+0.08, h, h+5, c, V)
    finish(cv, L, V)


# ---- ruimte
def rocket(cv, o, x, y, V):
    """Raket op drie vinnen; aan spuit er vuur uit en komt hij los."""
    L = _L(cv); c = WHITE; r = hx('#E04040')
    cube(L, o, x+0.3, x+0.7, y+0.3, y+0.7, 0, 3, hx('#9A94A8'), V)
    finish(cv, L, V); R = _L(cv)
    for (a0, a1, b0, b1) in ((0.24, 0.36, 0.44, 0.56), (0.64, 0.76, 0.44, 0.56), (0.44, 0.56, 0.24, 0.36)):
        cube(R, o, x+a0, x+a1, y+b0, y+b1, 4, 18, r, V)
    cube(R, o, x+0.36, x+0.64, y+0.36, y+0.64, 4, 60, c, V)
    cube(R, o, x+0.4, x+0.6, y+0.4, y+0.6, 60, 70, c, V)
    cube(R, o, x+0.45, x+0.55, y+0.45, y+0.55, 70, 78, r, V)
    cube(R, o, x+0.42, x+0.58, y+0.64, y+0.65, 40, 52, hx('#3A8AE0'), V)
    cube(R, o, x+0.36, x+0.64, y+0.36, y+0.64, 24, 27, r, V)
    finish(cv, R, V); F = _L(cv)
    cube(F, o, x+0.4, x+0.6, y+0.4, y+0.6, -6, 4, FLAME[0], V)
    cube(F, o, x+0.44, x+0.56, y+0.44, y+0.56, -12, -6, FLAME[1], V)
    finish(cv, F, V)


def telescope(cv, o, x, y, V):
    """Telescoop op een driepoot, schuin omhoog naar de sterren."""
    L = _L(cv); k = hx('#2E2A3A'); c = V['violet']
    for (a, b) in ((0.22, 0.3), (0.72, 0.3), (0.47, 0.74)):
        cube(L, o, x+a, x+a+0.06, y+b, y+b+0.06, 0, 32, k, V)
    cube(L, o, x+0.36, x+0.64, y+0.36, y+0.64, 30, 34, k, V)
    finish(cv, L, V); T = _L(cv)
    cube(T, o, x+0.46, x+0.54, y+0.62, y+0.7, 32, 38, k, V)
    for i in range(6):
        cube(T, o, x+0.42, x+0.58, y+0.52-i*0.07, y+0.64-i*0.07, 34+i*5, 42+i*5, c, V)
    cube(T, o, x+0.4, x+0.6, y+0.12, y+0.22, 58, 66, light(c, 0.2), V)
    finish(cv, T, V)


def robot(cv, o, x, y, V):
    """Robot met een antenne en een scherm op zijn buik."""
    L = _L(cv); m = hx('#B8C0CC'); k = hx('#2E2A3A')
    for a in (0.32, 0.56):
        cube(L, o, x+a, x+a+0.12, y+0.42, y+0.58, 0, 14, m, V)
    cube(L, o, x+0.28, x+0.72, y+0.34, y+0.66, 14, 38, m, V)
    cube(L, o, x+0.36, x+0.64, y+0.66, y+0.67, 20, 30, k, V)
    cube(L, o, x+0.4, x+0.5, y+0.67, y+0.68, 24, 27, hx('#4AC07A'), V)
    cube(L, o, x+0.34, x+0.66, y+0.38, y+0.62, 38, 54, m, V)
    for a in (0.4, 0.54):
        cube(L, o, x+a, x+a+0.06, y+0.62, y+0.63, 46, 50, hx('#8ADCF0'), V)
    cube(L, o, x+0.49, x+0.51, y+0.49, y+0.51, 54, 62, k, V)
    cube(L, o, x+0.47, x+0.53, y+0.47, y+0.53, 62, 65, hx('#E04040'), V)
    finish(cv, L, V); A = _L(cv)
    for a in (0.2, 0.72):
        cube(A, o, x+a, x+a+0.08, y+0.46, y+0.54, 18, 36, m, V)
    finish(cv, A, V)


def ufo(cv, o, x, y, V):
    """Ufo op een standaard; aan gaan de lampjes en de lichtbundel aan."""
    L = _L(cv); m = hx('#B8C0CC'); k = hx('#2E2A3A')
    cube(L, o, x+0.38, x+0.62, y+0.38, y+0.62, 0, 3, k, V)
    cube(L, o, x+0.48, x+0.52, y+0.48, y+0.52, 3, 40, k, V)
    cube(L, o, x+0.14, x+0.86, y+0.14, y+0.86, 40, 45, m, V)
    cube(L, o, x+0.24, x+0.76, y+0.24, y+0.76, 45, 49, m, V)
    cube(L, o, x+0.34, x+0.66, y+0.34, y+0.66, 49, 58, hx('#8ADCF0'), V)
    for (a, b) in ((0.14, 0.46), (0.46, 0.84), (0.84, 0.46), (0.46, 0.14)):
        cube(L, o, x+a, x+a+0.02 if a > 0.8 else x+a+0.08, y+b, y+b+0.08, 42, 44, hx('#FFD84A'), V)
    finish(cv, L, V)


def meteorite(cv, o, x, y, V):
    """Meteoriet: een brok steen met gloeiende kristallen."""
    L = _L(cv); s = hx('#6A6478')
    cube(L, o, x+0.18, x+0.82, y+0.2, y+0.8, 0, 12, s, V)
    cube(L, o, x+0.26, x+0.7, y+0.28, y+0.7, 12, 22, shade(s, 0.08), V)
    cube(L, o, x+0.36, x+0.6, y+0.36, y+0.6, 22, 28, s, V)
    for (a, b, h, t) in ((0.3, 0.3, 12, 14), (0.6, 0.5, 22, 12), (0.42, 0.64, 12, 10), (0.66, 0.26, 12, 9)):
        cube(L, o, x+a, x+a+0.08, y+b, y+b+0.08, h, h+t, hx('#C06AF0'), V)
    finish(cv, L, V)


def space_suit(cv, o, x, y, V):
    """Ruimtepak op een standaard, met een helm met gouden vizier."""
    L = _L(cv); c = WHITE; k = hx('#2E2A3A')
    cube(L, o, x+0.3, x+0.7, y+0.3, y+0.7, 0, 3, k, V)
    for a in (0.34, 0.54):
        cube(L, o, x+a, x+a+0.12, y+0.42, y+0.58, 3, 26, c, V)
        cube(L, o, x+a, x+a+0.12, y+0.42, y+0.58, 3, 7, V['metal'], V)
    cube(L, o, x+0.3, x+0.7, y+0.36, y+0.64, 26, 52, c, V)
    cube(L, o, x+0.32, x+0.68, y+0.26, y+0.36, 30, 50, V['metal'], V)
    cube(L, o, x+0.4, x+0.6, y+0.64, y+0.65, 38, 46, V['roze'], V)
    for a in (0.2, 0.7):
        cube(L, o, x+a, x+a+0.1, y+0.42, y+0.58, 28, 50, c, V)
    cube(L, o, x+0.34, x+0.66, y+0.36, y+0.64, 52, 70, c, V)
    cube(L, o, x+0.38, x+0.62, y+0.64, y+0.65, 56, 66, hx('#E8B040'), V)
    finish(cv, L, V)


# ---- spaarpad en seizoen: niet te koop, alleen te verdienen
ICE = hx('#BFE6F4')
FUR = hx('#F2EEE4')


def snow_globe(cv, o, x, y, V):
    """Sneeuwbol: een huisje met sneeuw onder glas, op een houten voet. Aan
    dwarrelt de sneeuw (spul.rs)."""
    L = _L(cv); w = V['wood']
    cube(L, o, x+0.22, x+0.78, y+0.22, y+0.78, 0, 8, w, V)
    cube(L, o, x+0.2, x+0.8, y+0.2, y+0.8, 8, 10, shade(w, 0.12), V)
    cube(L, o, x+0.26, x+0.74, y+0.26, y+0.74, 10, 30, ICE, V)
    cube(L, o, x+0.32, x+0.68, y+0.32, y+0.68, 30, 36, ICE, V)
    cube(L, o, x+0.26, x+0.74, y+0.74, y+0.75, 10, 13, SNOW, V)
    cube(L, o, x+0.42, x+0.58, y+0.74, y+0.75, 13, 21, hx('#F6EBD8'), V)
    cube(L, o, x+0.4, x+0.6, y+0.74, y+0.75, 21, 25, V['terra'], V)
    cube(L, o, x+0.47, x+0.53, y+0.75, y+0.76, 13, 18, w, V)
    finish(cv, L, V)


def polar_bear(cv, o, x, y, V):
    """IJsbeer met een rode sjaal, rechtop gezeten. Aan zwaait hij met een
    poot omhoog (spul.rs)."""
    L = _L(cv); f = FUR
    cube(L, o, x+0.26, x+0.74, y+0.3, y+0.74, 0, 22, f, V)
    for a in (0.28, 0.58):
        cube(L, o, x+a, x+a+0.14, y+0.72, y+0.84, 0, 6, f, V)
    cube(L, o, x+0.3, x+0.7, y+0.42, y+0.8, 21, 24, V['terra'], V)
    cube(L, o, x+0.33, x+0.67, y+0.44, y+0.78, 24, 38, f, V)
    for a in (0.33, 0.59):
        cube(L, o, x+a, x+a+0.08, y+0.5, y+0.58, 38, 42, f, V)
    cube(L, o, x+0.42, x+0.58, y+0.78, y+0.88, 26, 32, shade(f, 0.06), V)
    cube(L, o, x+0.47, x+0.53, y+0.88, y+0.89, 29, 32, INK, V)
    for a in (0.39, 0.57):
        cube(L, o, x+a, x+a+0.04, y+0.78, y+0.79, 33, 35, INK, V)
    cube(L, o, x+0.28, x+0.34, y+0.52, y+0.66, 9, 19, f, V)
    finish(cv, L, V); A = _L(cv)
    cube(A, o, x+0.7, x+0.78, y+0.52, y+0.64, 9, 19, f, V)
    finish(cv, A, V)


def star_lantern(cv, o, x, y, V):
    """Sterrenlantaarn: een lantaarn op een paal met een gouden ster erop."""
    L = _L(cv); m = V['metal']; g = V['gold']
    cube(L, o, x+0.36, x+0.64, y+0.36, y+0.64, 0, 4, m, V)
    cube(L, o, x+0.47, x+0.53, y+0.47, y+0.53, 4, 44, m, V)
    cube(L, o, x+0.36, x+0.64, y+0.36, y+0.64, 44, 46, m, V)
    cube(L, o, x+0.39, x+0.61, y+0.39, y+0.61, 46, 60, hx('#FFE9A8'), V)
    cube(L, o, x+0.36, x+0.64, y+0.36, y+0.64, 60, 63, m, V)
    cube(L, o, x+0.42, x+0.58, y+0.42, y+0.58, 63, 65, m, V)
    finish(cv, L, V); S = _L(cv)
    cube(S, o, x+0.46, x+0.54, y+0.48, y+0.52, 65, 77, g, V)
    cube(S, o, x+0.4, x+0.6, y+0.48, y+0.52, 70, 73, g, V)
    finish(cv, S, V)


def snowflake_rug(cv, o, x, y, V):
    """Sneeuwvlokkleed, 2 bij 2: een blauw kleed met een witte vlok."""
    L = _L(cv); c = hx('#5A8AD0'); s = SNOW
    cube(L, o, x+0.1, x+1.9, y+0.1, y+1.9, 0, 1.5, c, V)
    for (a0, a1, b0, b1) in ((0.16, 1.84, 0.16, 0.22), (0.16, 1.84, 1.78, 1.84),
                             (0.16, 0.22, 0.22, 1.78), (1.78, 1.84, 0.22, 1.78)):
        cube(L, o, x+a0, x+a1, y+b0, y+b1, 1.5, 2, s, V)
    cube(L, o, x+0.45, x+1.55, y+0.95, y+1.05, 1.5, 2, s, V)
    cube(L, o, x+0.95, x+1.05, y+0.45, y+1.55, 1.5, 2, s, V)
    for i in range(5):
        d = 0.56+i*0.18
        cube(L, o, x+d, x+d+0.08, y+d, y+d+0.08, 1.5, 2, s, V)
        cube(L, o, x+d, x+d+0.08, y+2.0-d-0.08, y+2.0-d, 1.5, 2, s, V)
    for (a, b) in ((0.45, 1.0), (1.55, 1.0), (1.0, 0.45), (1.0, 1.55)):
        cube(L, o, x+a-0.08, x+a+0.08, y+b-0.08, y+b+0.08, 1.5, 2, s, V)
    finish(cv, L, V)


def trophy(cv, o, x, y, V):
    """Pleinbeker: een gouden beker op een sokkel, voor wie het hele
    Spaarpad aflegt."""
    L = _L(cv); g = V['gold']; w = shade(V['wood'], 0.2)
    cube(L, o, x+0.28, x+0.72, y+0.28, y+0.72, 0, 8, w, V)
    cube(L, o, x+0.34, x+0.66, y+0.34, y+0.66, 8, 12, g, V)
    cube(L, o, x+0.45, x+0.55, y+0.45, y+0.55, 12, 20, g, V)
    cube(L, o, x+0.36, x+0.64, y+0.36, y+0.64, 20, 24, g, V)
    cube(L, o, x+0.32, x+0.68, y+0.32, y+0.68, 24, 38, g, V)
    cube(L, o, x+0.3, x+0.7, y+0.3, y+0.7, 38, 40, light(g, 0.2), V)
    for a in (0.24, 0.68):
        cube(L, o, x+a, x+a+0.08, y+0.46, y+0.54, 26, 36, g, V)
    cube(L, o, x+0.45, x+0.55, y+0.68, y+0.69, 28, 34, WHITE, V)
    cube(L, o, x+0.42, x+0.58, y+0.72, y+0.73, 2, 6, hx('#F6EBD8'), V)
    finish(cv, L, V)
