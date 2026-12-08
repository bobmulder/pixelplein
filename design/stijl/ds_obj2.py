"""Ronde 2: extra objecten in de stijl Grote koppen."""
from ds_eng import *
from ds_eng import cube, finish, legs
from eng import Layer, P, hx, shade, light, mix, INK, WHITE
CER=hx('#F4F2EE')

def _L(cv): return Layer(cv.w,cv.h)

# ---- badkamer
def toilet(cv,o,x,y,V):
    L=_L(cv)
    cube(L,o,x+0.3,x+0.7,y+0.08,y+0.3,16,40,CER,V)                     # tank
    cube(L,o,x+0.36,x+0.64,y+0.3,y+0.66,0,13,CER,V)                    # foot
    cube(L,o,x+0.28,x+0.72,y+0.28,y+0.86,13,17,CER,V)                  # bowl
    cube(L,o,x+0.3,x+0.7,y+0.3,y+0.84,17,18,V['hemel'] if 'hemel' in V else hx('#8ADCF0'),V)  # seat
    cube(L,o,x+0.44,x+0.56,y+0.14,y+0.22,40,42,V['metal'],V)
    finish(cv,L,V)

def sink(cv,o,x,y,V):
    L=_L(cv); w=V['wood']
    cube(L,o,x+0.15,x+0.85,y+0.1,y+0.75,0,22,w,V)
    cube(L,o,x+0.2,x+0.8,y+0.75,y+0.77,3,20,shade(w,0.08),V); cube(L,o,x+0.44,x+0.56,y+0.77,y+0.8,12,14,V['gold'],V)
    cube(L,o,x+0.12,x+0.88,y+0.08,y+0.8,22,26,CER,V)
    cube(L,o,x+0.12,x+0.88,y+0.04,y+0.1,26,58,V['metal'],V)            # mirror frame
    finish(cv,L,V); I=_L(cv)
    cube(I,o,x+0.3,x+0.7,y+0.3,y+0.65,25,26,hx('#C8D8E8'),V)
    cube(I,o,x+0.47,x+0.53,y+0.12,y+0.2,26,32,V['metal'],V); cube(I,o,x+0.47,x+0.53,y+0.2,y+0.3,30,32,V['metal'],V)
    cube(I,o,x+0.16,x+0.84,y+0.1,y+0.11,29,55,hx('#BFE4F2'),V)
    cube(I,o,x+0.72,x+0.82,y+0.5,y+0.6,26,31,V['roze'],V)
    finish(cv,I,V)

def shower(cv,o,x,y,V):
    L=_L(cv); m=V['metal']
    cube(L,o,x+0.06,x+0.94,y+0.06,y+0.94,0,3,CER,V)
    cube(L,o,x+0.06,x+0.94,y+0.06,y+0.12,3,70,hx('#C8D8E8'),V)         # back tiles
    cube(L,o,x+0.06,x+0.12,y+0.06,y+0.94,3,70,hx('#B8CADC'),V)
    cube(L,o,x+0.46,x+0.54,y+0.12,y+0.18,40,62,m,V); cube(L,o,x+0.4,x+0.6,y+0.18,y+0.4,60,62,m,V)
    cube(L,o,x+0.12,x+0.94,y+0.9,y+0.94,3,66,hx('#BFE4F2'),V)          # glass door
    cube(L,o,x+0.12,x+0.94,y+0.88,y+0.95,64,66,m,V)
    finish(cv,L,V)

# ---- keuken
def stove(cv,o,x,y,V):
    L=_L(cv); c=CER; m=V['metal']
    cube(L,o,x+0.1,x+0.9,y+0.1,y+0.88,0,26,c,V)
    cube(L,o,x+0.16,x+0.84,y+0.88,y+0.9,4,18,hx('#2E2A3A'),V); cube(L,o,x+0.22,x+0.78,y+0.9,y+0.91,7,15,hx('#F0A030'),V)
    cube(L,o,x+0.16,x+0.84,y+0.88,y+0.92,20,21,m,V)
    for i in range(3): cube(L,o,x+0.25+i*0.2,x+0.33+i*0.2,y+0.88,y+0.92,23,25,m,V)
    cube(L,o,x+0.08,x+0.92,y+0.08,y+0.9,26,28,m,V)
    finish(cv,L,V); I=_L(cv)
    for a,b in ((0.18,0.18),(0.52,0.18),(0.18,0.52),(0.52,0.52)): cube(I,o,x+a,x+a+0.28,y+b,y+b+0.28,28,28.5,hx('#5A5470'),V)
    cube(I,o,x+0.2,x+0.46,y+0.2,y+0.46,28.5,34,V['terra'],V); cube(I,o,x+0.46,x+0.62,y+0.3,y+0.36,32,33,shade(V['terra'],0.2),V)
    finish(cv,I,V)

def tall_cabinet(cv,o,x,y,V):
    L=_L(cv); c=V['cabinet']
    cube(L,o,x+0.1,x+0.9,y+0.1,y+0.8,0,70,c,V)
    cube(L,o,x+0.14,x+0.86,y+0.8,y+0.82,3,40,shade(c,0.06),V); cube(L,o,x+0.14,x+0.86,y+0.8,y+0.82,42,67,shade(c,0.06),V)
    cube(L,o,x+0.72,x+0.78,y+0.82,y+0.85,28,38,V['metal'],V); cube(L,o,x+0.72,x+0.78,y+0.82,y+0.85,44,52,V['metal'],V)
    finish(cv,L,V); I=_L(cv)
    cube(I,o,x+0.2,x+0.5,y+0.25,y+0.6,70,78,hx('#E8D8A8'),V); cube(I,o,x+0.55,x+0.8,y+0.3,y+0.55,70,76,V['geel'],V)
    finish(cv,I,V)

# ---- kantoor
def filing(cv,o,x,y,V):
    L=_L(cv); c=hx('#9AA4B4')
    cube(L,o,x+0.2,x+0.8,y+0.12,y+0.8,0,46,c,V)
    for i in range(3):
        h=3+i*14; cube(L,o,x+0.24,x+0.76,y+0.8,y+0.82,h,h+12,shade(c,0.06),V); cube(L,o,x+0.42,x+0.58,y+0.82,y+0.85,h+8,h+10,V['metal'],V)
    finish(cv,L,V); I=_L(cv)
    cube(I,o,x+0.3,x+0.62,y+0.25,y+0.6,46,48,WHITE,V); cube(I,o,x+0.32,x+0.64,y+0.27,y+0.62,48,50,hx('#F6F2EA'),V)
    finish(cv,I,V)

def water_cooler(cv,o,x,y,V):
    L=_L(cv); c=CER
    cube(L,o,x+0.28,x+0.72,y+0.28,y+0.72,0,34,c,V)
    cube(L,o,x+0.32,x+0.68,y+0.72,y+0.74,18,28,hx('#C8D8E8'),V)
    cube(L,o,x+0.36,x+0.44,y+0.74,y+0.78,24,26,V['terra'],V); cube(L,o,x+0.54,x+0.62,y+0.74,y+0.78,24,26,hx('#3A8AE0'),V)
    cube(L,o,x+0.33,x+0.67,y+0.33,y+0.67,34,56,hx('#8ED0F5'),V); cube(L,o,x+0.43,x+0.57,y+0.43,y+0.57,56,58,hx('#3A8AE0'),V)
    finish(cv,L,V)

def printer(cv,o,x,y,V):
    L=_L(cv); w=V['wood']
    cube(L,o,x+0.15,x+0.85,y+0.15,y+0.85,0,20,w,V)
    cube(L,o,x+0.2,x+0.8,y+0.85,y+0.87,3,17,shade(w,0.08),V)
    finish(cv,L,V); I=_L(cv); c=hx('#E8E4DA')
    cube(I,o,x+0.2,x+0.8,y+0.22,y+0.78,20,32,c,V); cube(I,o,x+0.26,x+0.74,y+0.6,y+0.86,24,25,WHITE,V)
    cube(I,o,x+0.25,x+0.75,y+0.25,y+0.45,32,33,hx('#3A3550'),V); cube(I,o,x+0.62,x+0.7,y+0.55,y+0.63,32,33,V['groen'],V)
    finish(cv,I,V)

def whiteboard(cv,o,x,y,V):
    L=_L(cv); m=V['metal']
    for a in (0.12,1.8): cube(L,o,x+a,x+a+0.08,y+0.4,y+0.48,0,52,m,V); cube(L,o,x+a-0.06,x+a+0.14,y+0.2,y+0.7,0,2,m,V)
    cube(L,o,x+0.08,x+1.92,y+0.4,y+0.46,22,58,m,V)
    finish(cv,L,V); I=_L(cv)
    cube(I,o,x+0.12,x+1.88,y+0.46,y+0.47,24,56,WHITE,V)
    # simple blocky drawings in marker
    for (a,b,h,c) in ((0.3,0.6,48,hx('#3A8AE0')),(0.3,0.9,42,hx('#3A8AE0')),(1.1,1.6,48,V['terra']),(1.2,1.5,36,hx('#3FA85A'))):
        p=P(o,x+a,y+0.47,h); q=P(o,x+b,y+0.47,h); I.line(p,q,c)
    cube(I,o,x+0.3,x+0.8,y+0.46,y+0.52,22,23,m,V)
    finish(cv,I,V)

# ---- café en feest
def bar(cv,o,x,y,V):
    L=_L(cv); w=V['wood']
    cube(L,o,x+0.04,x+1.96,y+0.3,y+0.9,0,30,w,V)
    for i in range(4): cube(L,o,x+0.1+i*0.46,x+0.5+i*0.46,y+0.9,y+0.92,4,26,shade(w,0.07),V)
    cube(L,o,x+0.04,x+1.96,y+0.9,y+0.93,2,4,V['gold'],V)
    cube(L,o,x+0.02,x+1.98,y+0.26,y+0.96,30,33,hx('#5A3424'),V)
    finish(cv,L,V); I=_L(cv); m=V['metal']
    for a in (0.4,0.6): cube(I,o,x+a,x+a+0.06,y+0.4,y+0.46,33,46,m,V); cube(I,o,x+a,x+a+0.06,y+0.46,y+0.56,44,46,m,V); cube(I,o,x+a-0.01,x+a+0.07,y+0.39,y+0.47,46,49,V['terra'],V)
    cube(I,o,x+1.1,x+1.22,y+0.6,y+0.72,33,41,hx('#F0C040'),V); cube(I,o,x+1.1,x+1.22,y+0.6,y+0.72,41,43,WHITE,V)
    cube(I,o,x+1.5,x+1.62,y+0.55,y+0.67,33,40,V['roze'],V)
    finish(cv,I,V)

def coffee_machine(cv,o,x,y,V):
    L=_L(cv); w=V['wood']
    cube(L,o,x+0.12,x+0.88,y+0.12,y+0.88,0,26,w,V); cube(L,o,x+0.16,x+0.84,y+0.88,y+0.9,3,23,shade(w,0.07),V)
    finish(cv,L,V); I=_L(cv); r=hx('#C8443A'); m=V['metal']
    cube(I,o,x+0.2,x+0.8,y+0.2,y+0.65,26,52,r,V)
    cube(I,o,x+0.2,x+0.8,y+0.65,y+0.8,26,28,m,V); cube(I,o,x+0.25,x+0.75,y+0.65,y+0.8,44,52,r,V)
    cube(I,o,x+0.42,x+0.56,y+0.66,y+0.78,40,44,m,V)
    cube(I,o,x+0.42,x+0.56,y+0.66,y+0.78,28,33,WHITE,V)
    cube(I,o,x+0.3,x+0.4,y+0.8,y+0.83,46,49,V['geel'],V); cube(I,o,x+0.6,x+0.7,y+0.8,y+0.83,46,49,V['groen'],V)
    finish(cv,I,V)

def jukebox(cv,o,x,y,V):
    L=_L(cv); c=V['violet']
    cube(L,o,x+0.12,x+0.88,y+0.2,y+0.8,0,56,c,V)
    cube(L,o,x+0.12,x+0.88,y+0.2,y+0.8,56,60,V['gold'],V)
    cube(L,o,x+0.18,x+0.82,y+0.8,y+0.82,32,52,hx('#2E2A3A'),V)
    for i,cc in enumerate((V['roze'],V['geel'],V['hemel'],V['groen'])): cube(L,o,x+0.22+i*0.15,x+0.32+i*0.15,y+0.82,y+0.83,36,48,cc,V)
    cube(L,o,x+0.18,x+0.82,y+0.8,y+0.84,8,26,shade(c,0.1),V)
    for i in range(4): cube(L,o,x+0.22+i*0.15,x+0.3+i*0.15,y+0.84,y+0.86,12,22,V['gold'],V)
    finish(cv,L,V)

def dj_table(cv,o,x,y,V):
    L=_L(cv); c=hx('#2E2A3A')
    cube(L,o,x+0.06,x+1.94,y+0.2,y+0.85,0,26,c,V)
    cube(L,o,x+0.1,x+1.9,y+0.85,y+0.87,4,22,shade(c,-0.0),V)
    for i,cc in enumerate((V['roze'],V['hemel'],V['geel'],V['groen'],V['violet'])): cube(L,o,x+0.25+i*0.32,x+0.45+i*0.32,y+0.87,y+0.88,8,18,cc,V)
    finish(cv,L,V); I=_L(cv)
    for a in (0.2,1.2):
        cube(I,o,x+a,x+a+0.6,y+0.3,y+0.78,26,28,hx('#3A3550'),V); cube(I,o,x+a+0.08,x+a+0.5,y+0.38,y+0.7,28,29,INK,V); cube(I,o,x+a+0.25,x+a+0.33,y+0.5,y+0.58,29,29.5,V['roze'],V)
    cube(I,o,x+0.86,x+1.14,y+0.35,y+0.75,26,28,V['metal'],V)
    for i in range(3): cube(I,o,x+0.9+i*0.08,x+0.94+i*0.08,y+0.45,y+0.65,28,29,V['geel'],V)
    finish(cv,I,V)

def speaker(cv,o,x,y,V):
    L=_L(cv); c=hx('#2E2A3A')
    cube(L,o,x+0.22,x+0.78,y+0.25,y+0.75,0,48,c,V)
    cube(L,o,x+0.28,x+0.72,y+0.75,y+0.77,8,26,hx('#4A4560'),V); cube(L,o,x+0.38,x+0.62,y+0.77,y+0.78,13,21,INK,V)
    cube(L,o,x+0.34,x+0.66,y+0.75,y+0.77,32,42,hx('#4A4560'),V); cube(L,o,x+0.44,x+0.56,y+0.77,y+0.78,35,39,INK,V)
    cube(L,o,x+0.22,x+0.78,y+0.75,y+0.77,44,46,V['hemel'],V)
    finish(cv,L,V)

# ---- buiten
def park_bench(cv,o,x,y,V):
    L=_L(cv); w=V['wood']; m=V['metal']
    for a in (0.15,1.75): cube(L,o,x+a,x+a+0.1,y+0.3,y+0.8,0,14,m,V); cube(L,o,x+a,x+a+0.1,y+0.25,y+0.35,14,32,m,V)
    for i in range(3): cube(L,o,x+0.08,x+1.92,y+0.38+i*0.15,y+0.5+i*0.15,14,16,w,V)
    for h in (20,26): cube(L,o,x+0.08,x+1.92,y+0.24,y+0.3,h,h+4,w,V)
    finish(cv,L,V)

def street_lamp(cv,o,x,y,V):
    G=Layer(cv.w,cv.h); p=P(o,x+0.5,y+0.5)
    for yy in range(-12,13):
        for xx in range(-26,27):
            if (xx/26)**2+(yy/12)**2<=1: G.px(p[0]+xx,p[1]+yy,hx('#FFE9A8'),80)
    cv.put(G)
    L=_L(cv); m=hx('#2E4A44')
    cube(L,o,x+0.34,x+0.66,y+0.34,y+0.66,0,6,m,V); cube(L,o,x+0.45,x+0.55,y+0.45,y+0.55,6,78,m,V)
    cube(L,o,x+0.32,x+0.68,y+0.32,y+0.68,78,80,m,V)
    cube(L,o,x+0.36,x+0.64,y+0.36,y+0.64,80,92,hx('#FFE9A8'),V)
    cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,92,95,m,V); cube(L,o,x+0.44,x+0.56,y+0.44,y+0.56,95,99,m,V)
    finish(cv,L,V)

def tree(cv,o,x,y,V):
    L=_L(cv); lf=V['leaf']
    cube(L,o,x+0.42,x+0.58,y+0.42,y+0.58,0,40,hx('#7A5232'),V)
    for (a,b,h,s,k) in [(0.5,0.5,34,0.42,0),(0.32,0.6,48,0.3,2),(0.64,0.36,50,0.3,1),(0.5,0.5,60,0.36,1),(0.42,0.42,74,0.26,0),(0.6,0.62,66,0.24,2)]:
        c=[lf,light(lf,0.12),shade(lf,0.1)][k]; cube(L,o,x+a-s,x+a+s,y+b-s,y+b+s,h,h+14,c,V)
    cube(L,o,x+0.62,x+0.7,y+0.75,y+0.83,52,56,V['terra'],V); cube(L,o,x+0.25,x+0.33,y+0.6,y+0.68,64,68,V['terra'],V)
    finish(cv,L,V)

def bush(cv,o,x,y,V):
    L=_L(cv); lf=V['leaf']
    for (a,b,h,s,k) in [(0.5,0.5,0,0.4,0),(0.35,0.6,10,0.26,1),(0.62,0.4,12,0.26,2),(0.5,0.5,18,0.24,1)]:
        c=[lf,light(lf,0.12),shade(lf,0.1)][k]; cube(L,o,x+a-s,x+a+s,y+b-s,y+b+s,h,h+12,c,V)
    for (a,b,h) in ((0.3,0.85,14),(0.7,0.82,20),(0.5,0.75,28)): cube(L,o,x+a,x+a+0.07,y+b,y+b+0.07,h,h+3,V['roze'],V)
    finish(cv,L,V)

def fence(cv,o,x,y,V):
    L=_L(cv); c=WHITE
    for i in range(6): a=x+0.08+i*0.34; cube(L,o,a,a+0.12,y+0.45,y+0.57,0,24,c,V); cube(L,o,a+0.02,a+0.1,y+0.47,y+0.55,24,27,c,V)
    for h in (6,16): cube(L,o,x+0.04,x+1.96,y+0.57,y+0.61,h,h+3,c,V)
    finish(cv,L,V)

def fountain(cv,o,x,y,V):
    L=_L(cv); s=hx('#C8C0B0'); wa=hx('#6AC8E8')
    cube(L,o,x+0.1,x+1.9,y+0.1,y+1.9,0,12,s,V)
    cube(L,o,x+0.25,x+1.75,y+0.25,y+1.75,11,12,wa,V)
    cube(L,o,x+0.85,x+1.15,y+0.85,y+1.15,12,30,s,V)
    cube(L,o,x+0.6,x+1.4,y+0.6,y+1.4,30,34,s,V); cube(L,o,x+0.7,x+1.3,y+0.7,y+1.3,33,34,wa,V)
    cube(L,o,x+0.94,x+1.06,y+0.94,y+1.06,34,46,light(wa,0.3),V); cube(L,o,x+0.9,x+1.1,y+0.9,y+1.1,46,48,light(wa,0.4),V)
    finish(cv,L,V)

def picnic(cv,o,x,y,V):
    L=_L(cv); w=V['wood']
    for a in (0.2,1.65): cube(L,o,x+a,x+a+0.15,y+0.25,y+1.75,0,4,shade(w,0.1),V)
    for b in (0.15,1.6): cube(L,o,x+0.1,x+1.9,y+b,y+b+0.25,10,13,w,V); [cube(L,o,x+a,x+a+0.1,y+b+0.08,y+b+0.18,0,10,shade(w,0.1),V) for a in (0.25,1.65)]
    for a in (0.3,1.6): cube(L,o,x+a,x+a+0.1,y+0.85,y+1.15,0,22,shade(w,0.1),V)
    cube(L,o,x+0.1,x+1.9,y+0.5,y+1.5,22,25,w,V)
    finish(cv,L,V); I=_L(cv)
    cube(I,o,x+0.3,x+1.1,y+0.6,y+1.2,25,26,V['terra'],V); cube(I,o,x+0.5,x+0.7,y+0.7,y+0.9,26,32,hx('#C8A060'),V)
    cube(I,o,x+1.3,x+1.6,y+0.8,y+1.1,26,30,V['geel'],V)
    finish(cv,I,V)

def parasol(cv,o,x,y,V):
    L=_L(cv); c=V['terra']
    cube(L,o,x+0.35,x+0.65,y+0.35,y+0.65,0,4,hx('#C8C0B0'),V); cube(L,o,x+0.47,x+0.53,y+0.47,y+0.53,4,62,WHITE,V)
    cube(L,o,x-0.15,x+1.15,y-0.15,y+1.15,58,62,c,V)
    cube(L,o,x+0.1,x+0.9,y+0.1,y+0.9,62,65,WHITE,V); cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,65,68,c,V)
    finish(cv,L,V)

# ---- decoratie
def easel(cv,o,x,y,V):
    L=_L(cv); w=V['wood']
    for a in (0.25,0.7): cube(L,o,x+a,x+a+0.06,y+0.55,y+0.61,0,56,w,V)
    cube(L,o,x+0.47,x+0.53,y+0.3,y+0.36,0,50,w,V)
    cube(L,o,x+0.2,x+0.8,y+0.6,y+0.68,20,22,w,V)
    cube(L,o,x+0.18,x+0.82,y+0.6,y+0.64,22,50,WHITE,V)
    finish(cv,L,V); I=_L(cv)
    for (a,b,h0,h1,c) in ((0.24,0.5,36,46,hx('#8ED0F5')),(0.24,0.78,24,34,V['groen']),(0.55,0.7,38,44,V['geel'])): cube(I,o,x+a,x+b,y+0.64,y+0.645,h0,h1,c,V)
    cube(I,o,x+0.6,x+0.9,y+0.7,y+0.9,0,2,V['roze'],V)
    finish(cv,I,V)

def globe(cv,o,x,y,V):
    L=_L(cv); w=V['wood']
    cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,0,3,w,V); cube(L,o,x+0.46,x+0.54,y+0.46,y+0.54,3,22,w,V)
    cube(L,o,x+0.28,x+0.72,y+0.28,y+0.72,22,40,hx('#3A8AE0'),V)
    cube(L,o,x+0.3,x+0.52,y+0.71,y+0.73,28,36,V['groen'],V); cube(L,o,x+0.71,x+0.73,y+0.35,y+0.55,26,32,V['groen'],V); cube(L,o,x+0.4,x+0.62,y+0.4,y+0.6,40,40.5,V['groen'],V)
    cube(L,o,x+0.44,x+0.56,y+0.44,y+0.56,40,44,V['gold'],V)
    finish(cv,L,V)

def boxes(cv,o,x,y,V):
    L=_L(cv); c=hx('#C8A060')
    cube(L,o,x+0.1,x+0.62,y+0.15,y+0.65,0,18,c,V); cube(L,o,x+0.1,x+0.62,y+0.36,y+0.44,18,18.5,hx('#E8D8A8'),V)
    cube(L,o,x+0.5,x+0.9,y+0.5,y+0.9,0,14,shade(c,0.05),V)
    cube(L,o,x+0.18,x+0.56,y+0.22,y+0.6,18,32,light(c,0.08),V); cube(L,o,x+0.18,x+0.56,y+0.38,y+0.44,32,32.5,hx('#E8D8A8'),V)
    cube(L,o,x+0.3,x+0.42,y+0.6,y+0.61,22,27,V['terra'],V)
    finish(cv,L,V)

def xmas_tree(cv,o,x,y,V):
    L=_L(cv); lf=hx('#2E8A4A')
    cube(L,o,x+0.32,x+0.68,y+0.32,y+0.68,0,10,V['terra'],V); cube(L,o,x+0.45,x+0.55,y+0.45,y+0.55,10,16,hx('#7A5232'),V)
    for i,(s,h) in enumerate(((0.42,16),(0.33,30),(0.24,44),(0.14,56))): cube(L,o,x+0.5-s,x+0.5+s,y+0.5-s,y+0.5+s,h,h+14,[lf,light(lf,0.08)][i%2],V)
    for (a,b,h,c) in ((0.2,0.92,22,V['roze']),(0.8,0.7,26,V['geel']),(0.4,0.84,36,V['hemel']),(0.75,0.5,40,V['roze']),(0.55,0.75,50,V['geel'])):
        cube(L,o,x+a,x+a+0.06,y+b-0.06,y+b,h,h+3,c,V)
    cube(L,o,x+0.44,x+0.56,y+0.44,y+0.56,70,76,V['gold'],V)
    finish(cv,L,V); I=_L(cv)
    cube(I,o,x+0.7,x+1.0,y+0.75,y+1.0,0,8,V['roze'],V); cube(I,o,x+0.82,x+0.88,y+0.75,y+1.0,8,8.5,V['geel'],V)
    finish(cv,I,V)
