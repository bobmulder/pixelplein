"""Logo van Pixelplein in de stijl "Grote koppen".

Draaien vanuit deze map, met Pillow geïnstalleerd:

    python3 logo.py

Uitvoer gaat naar logo/: het woordmerk, het logo met figuur en het app-icoon.
"""
import os
from PIL import Image
from ds_eng import *
from ds_eng import figure as fig2
import blk2
blk2.figure = fig2
from blk2 import cube, finish, shadow
from eng import Layer, Canvas, hx, light, shade, INK, WHITE

H = hx
PAL = {
 'inkt':'#2B2340','room':'#F6EBD8','plint':'#6A5A7A','hout':'#B07A50','metaal':'#3A3550','goud':'#E0B040',
 'wit':'#F6F2EA','blauw':'#3A6AB0','terra':'#D85A40','oranje':'#F0A030','roze':'#FF6A8A','hemel':'#8ADCF0',
 'geel':'#FFD84A','violet':'#8A6AF0','groen':'#4AC07A','blad':'#3FA85A','denim':'#4A4A8A','kastgroen':'#7AA89A',
 'munt':'#BFE3CC','munt-donker':'#AFD6BE'}
C = {k: H(v) for k, v in PAL.items()}
V = dict(lt=0.28, dk=0.34, ol='ink', detail=True, prop=dict(PROP), bg=H('#FFF8EC'))
BG = H('#FBF2E4')

# Eigen pixelletters. Rij 8 is de basislijn, rijen 9 en 10 zijn voor de staart van de p.
GLYPH = {
 'P': ["#####.", "######", "##..##", "##..##", "######", "#####.", "##....", "##....", "##...."],
 'i': ["##", "##", "..", "##", "##", "##", "##", "##", "##"],
 'x': ["......", "......", "......", "##..##", "##..##", ".####.", ".####.", "##..##", "##..##"],
 'e': ["......", "......", "......", ".####.", "##..##", "######", "##....", "##....", ".#####"],
 'l': ["##", "##", "##", "##", "##", "##", "##", "##", "##"],
 'p': ["......", "......", "......", "#####.", "##..##", "##..##", "##..##", "#####.", "##....", "##....", "##...."],
 'n': ["......", "......", "......", "#####.", "######", "##..##", "##..##", "##..##", "##..##"],
}
WORD = 'Pixelplein'
LETTERKLEUR = ['terra', 'oranje', 'geel', 'groen', 'hemel', 'blauw', 'violet', 'roze', 'terra', 'oranje']


def cells(word):
    """Alle gevulde cellen (x, y, letterindex) en de breedte in cellen."""
    out, x = [], 0
    for i, ch in enumerate(word):
        g = GLYPH[ch]; w = len(g[0])
        for y, row in enumerate(g):
            for dx, c in enumerate(row):
                if c == '#': out.append((x + dx, y, i))
        x += w + 1
    return out, x - 1


def wordmark(cv, ox, oy, B=3, depth=2, colors=None, mono=None):
    """Blokletters: elke cel is een blokje met een lichte bovenkant en een donkere zijkant."""
    cs, _ = cells(WORD)
    L = Layer(cv.w, cv.h)
    col = lambda i: mono if mono else C[(colors or LETTERKLEUR)[i]]
    # eerst de dikte (naar rechtsonder), dan de voorkant
    for d in range(depth, 0, -1):
        for x, y, i in cs:
            L.rect(ox + x * B + d, oy + y * B + d, B, B, shade(col(i), 0.42))
    for x, y, i in cs:
        c = col(i)
        L.rect(ox + x * B, oy + y * B, B, B, c)
    # lichtrandje links en boven per letter
    filled = {(x, y) for x, y, _ in cs}
    for x, y, i in cs:
        lt = light(col(i), 0.35)
        if (x, y - 1) not in filled: L.hline(ox + x * B, ox + x * B + B - 1, oy + y * B, lt)
        if (x - 1, y) not in filled:
            for yy in range(B): L.px(ox + x * B, oy + y * B + yy, lt)
    L.outline('black', col=INK)
    cv.put(L)


def word_size(B=3, depth=2):
    _, w = cells(WORD)
    return w * B + depth + 2, 11 * B + depth + 2


def plein(cv, c, n=4, t=0.4, h=5):
    """Een stukje plein van n bij n tegels (t breed) in twee tinten munt, met c als midden."""
    L = Layer(cv.w, cv.h)
    m = n * t / 2; o = (c[0], c[1] - round((m + m) * 16))
    cube(L, o, 0, n * t, 0, n * t, 0, h, C['munt'], V)
    for gx in range(n):
        for gy in range(n):
            if (gx + gy) % 2: cube(L, o, gx * t, (gx + 1) * t, gy * t, (gy + 1) * t, h, h, C['munt-donker'], V)
    finish(cv, L, V)


HELD = dict(skin=SKIN[1], top=C['terra'], bottom=C['denim'], hair='kort', haircol=H('#5A3A28'), sole=C['wit'],
            collar=WHITE)
BUUR = dict(skin=SKIN[3], top=C['geel'], bottom=C['violet'], hair='knot', haircol=H('#24202E'), sole=C['wit'],
            hat='pet', hatc=C['blauw'])


def save(cv, path, scale): cv.save(path, scale); print(path, cv.w * scale, cv.h * scale)


os.makedirs('logo', exist_ok=True)

# 1. Woordmerk los
ww, wh = word_size()
cv = Canvas(ww + 16, wh + 16, BG); wordmark(cv, 8, 8); save(cv, 'logo/woordmerk.png', 4)
cv = Canvas(ww + 16, wh + 16, C['inkt']); wordmark(cv, 8, 8); save(cv, 'logo/woordmerk-donker.png', 4)
# Doorzichtig en op ware grootte, voor het laadscherm (de browser vergroot het scherp).
cv = Canvas(ww + 2, wh + 2, (0, 0, 0)); cv.im = Image.new('RGBA', (cv.w, cv.h), (0, 0, 0, 0)); cv.p = cv.im.load()
wordmark(cv, 1, 1); cv.im.save('logo/woordmerk-1x.png'); print('logo/woordmerk-1x.png', cv.im.size)

# 2. Liggend: twee figuren op een stukje plein, woordmerk ernaast
W, Hh = ww + 136, 120
cv = Canvas(W, Hh, BG)
plein(cv, (66, 84))
fig2(cv, 54, 84, V, HELD)
fig2(cv, 80, 88, V, BUUR)
wordmark(cv, 124, (Hh - wh) // 2 + 2)
save(cv, 'logo/logo-liggend.png', 4)

# 3. Staand: plein met figuur, woordmerk eronder
W, Hh = ww + 24, 164
cv = Canvas(W, Hh, BG)
cx = W // 2
plein(cv, (cx, 84))
fig2(cv, cx - 13, 84, V, HELD)
fig2(cv, cx + 13, 88, V, BUUR)
wordmark(cv, 12, 116)
save(cv, 'logo/logo-staand.png', 4)

# 4. App-icoon: één figuur op een tegel
S_ = 96
cv = Canvas(S_, S_, C['terra'])
plein(cv, (48, 70), n=4, t=0.32)
fig2(cv, 48, 72, V, HELD)
ic = cv.im.resize((S_ * 4, S_ * 4), Image.NEAREST)
mask = Image.new('L', ic.size, 0)
from PIL import ImageDraw
ImageDraw.Draw(mask).rounded_rectangle((0, 0, ic.size[0] - 1, ic.size[1] - 1), radius=72, fill=255)
out = Image.new('RGBA', ic.size, (0, 0, 0, 0)); out.paste(ic, (0, 0), mask)
out.save('logo/app-icoon.png'); print('logo/app-icoon.png', out.size)
