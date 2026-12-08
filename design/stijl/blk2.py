"""Blokjes v2: same clean flat-block style, but with switches for furniture design,
figure build, faces, floors, walls, light direction and palette."""
import math, random
from eng import Layer, Canvas, P, sub, hx, mix, shade, light, INK, WHITE
S=1/32

def tones(c,V):
    t,l,r=light(c,V['lt']),c,shade(c,V['dk'])
    if V.get('flip'): l,r=shade(c,V['dk']),mix(c,light(c,V['lt']),0.35)
    return t,l,r

def cube(L,o,x0,x1,y0,y1,h0,h1,c,V):
    t,l,r=tones(c,V); tf=lambda col:(lambda *a:col)
    if h1>h0:
        L.face(P(o,x0,y1,h0),sub(P(o,x1,y1,h0),P(o,x0,y1,h0)),(0,-(h1-h0)),tf(l))
        L.face(P(o,x1,y1,h0),sub(P(o,x1,y0,h0),P(o,x1,y1,h0)),(0,-(h1-h0)),tf(r))
    L.face(P(o,x0,y0,h1),sub(P(o,x1,y0,h1),P(o,x0,y0,h1)),sub(P(o,x0,y1,h1),P(o,x0,y0,h1)),tf(t))
    if V.get('bevel') and h1-h0>=4:
        L.line(P(o,x0,y1,h1),P(o,x1,y1,h1),shade(l,0.12)); L.line(P(o,x1,y1,h1),P(o,x1,y0,h1),shade(r,0.1))

def finish(cv,L,V,kind='obj'):
    ol=V['ol'] if kind=='obj' else V.get('olav',V['ol'])
    if ol=='ink': L.outline('black',col=V.get('ink',INK))
    elif ol=='self': L.outline('self',amount=0.6)
    cv.put(L)

def shadow(cv,cx,cy,rx,ry,V):
    L=Layer(cv.w,cv.h)
    for y in range(int(cy-ry),int(cy+ry)+1):
        for x in range(int(cx-rx),int(cx+rx)+1):
            if ((x+0.5-cx)/rx)**2+((y+0.5-cy)/ry)**2<=1: L.px(x,y,V.get('shadowc',hx('#3B2F5C')),V.get('shadowa',60))
    cv.put(L)

# ---------------- room ----------------
def room(cv,o,V,nx=5,ny=4,wh=92):
    L=Layer(cv.w,cv.h); f1,f2=V['floor']; fs=V.get('floorstyle','check'); d=V.get('div',1)
    a=P(o,0,0)
    def ff(u,v,U,Vv,px,py):
        X=u*nx; Y=v*ny
        if fs=='planks': return f1 if (int(Y*4)+int(X+ (0.5 if int(Y*4)%2 else 0)))%2 else f2
        if fs=='plain': return f1
        if fs=='grout':
            fx,fy=(X*d)%1,(Y*d)%1
            if fx<0.06 or fy<0.06: return f2
            return f1
        return f1 if (int(X*d)+int(Y*d))%2 else f2
    L.face(a,sub(P(o,nx,0),a),sub(P(o,0,ny),a),ff)
    A=P(o,0,ny); B=P(o,nx,ny); C=P(o,nx,0); base=V.get('slab',f1)
    L.poly([A,B,(B[0],B[1]+8),(A[0],A[1]+8)],shade(base,0.25)); L.poly([B,C,(C[0],C[1]+8),(B[0],B[1]+8)],shade(base,0.42))
    cv.put(L)
    W=Layer(cv.w,cv.h); ws=V.get('wallstyle','plain')
    l0=P(o,0,ny); t0=P(o,0,0); r0=P(o,nx,0)
    def wf(dk):
        def f(u,v,U,Vv,px,py):
            dd=lambda c: shade(c,dk) if dk else c
            wl=V['wall']; pl=V.get('plinth',shade(wl,0.35))
            if Vv<8: return dd(pl)
            if Vv>wh-5: return dd(V.get('cap',light(wl,0.35)))
            if ws=='twotone':
                if Vv<40: return dd(V['wall2']) if Vv<38 else dd(V.get('rail',shade(V['wall2'],0.25)))
            if ws=='stripes':
                return dd(V['wall2']) if int(U/8)%2 else dd(wl)
            if ws=='panels' and 14<=Vv<38 and (U%40)>4 and (U%40)<36: return dd(shade(wl,0.07))
            return dd(wl)
        return f
    W.face(l0,sub(t0,l0),(0,-wh),wf(0.18 if V.get('flip') else 0)); W.face(t0,sub(r0,t0),(0,-wh),wf(0 if V.get('flip') else 0.12))
    cv.put(W)

def window(cv,o,V,x0=2.45,x1=3.75,v0=36,v1=82):
    L=Layer(cv.w,cv.h); fr=V.get('frame',hx('#FFFFFF')); sky1,sky2=V.get('sky',(hx('#7CC4F0'),hx('#A8DAF7')))
    a=P(o,x0,0,v0); b=P(o,x1,0,v0); lw=math.hypot(*sub(b,a)); hh=v1-v0
    def f(u,v,U,Vv,px,py):
        if U<3 or U>lw-3 or Vv<3 or Vv>hh-3 or abs(U-lw/2)<1.5: return fr
        if V.get('panes4') and abs(Vv-hh/2)<1.5: return fr
        return sky2 if Vv>hh*0.55 else sky1
    L.face(a,sub(b,a),(0,-hh),f)
    cube(L,o,x0-0.05,x1+0.05,0,0.12,v0-3,v0,fr,V)
    if V.get('curtain'):
        for xx in (x0-0.28,x1-0.02): cube(L,o,xx,xx+0.3,0.02,0.1,v0-8,v1+6,V['curtain'],V)
    if V.get('blind'): cube(L,o,x0-0.02,x1+0.02,0.02,0.08,v1-10,v1+2,V['blind'],V)
    finish(cv,L,V)

def picture(cv,o,V,y0=1.3,y1=2.5,v0=44,v1=70):
    L=Layer(cv.w,cv.h); fc=V.get('pframe',hx('#5A3E2B')); art=V.get('art','land')
    a=P(o,0,y0,v0); b=P(o,0,y1,v0); lw=math.hypot(*sub(b,a)); hh=v1-v0
    def f(u,v,U,Vv,px,py):
        if U<3 or U>lw-3 or Vv<3 or Vv>hh-3: return fc
        if art=='blocks':
            cols=V['books']; return cols[(int(U/9)+int(Vv/7)*2)%len(cols)] if (int(U/9)+int(Vv/7))%3 else hx('#FFFFFF')
        if art=='sun':
            r=((U-lw/2)**2+(Vv-hh*0.3)**2)**0.5
            return V['accent'] if r<9 else (V['fabric'] if r<12 else V.get('artbg',hx('#FFF1D6')))
        if Vv<hh*0.45: return hx('#4FA85A') if U<lw*0.55 else hx('#3F8A4A')
        return hx('#FFD34A') if (U-lw*0.72)**2+(Vv-hh*0.72)**2<12 else hx('#8ED0F5')
    L.face(a,sub(b,a),(0,-hh),f); finish(cv,L,V)

# ---------------- furniture ----------------
def legs(L,o,pts,t,h,c,V):
    for fx,fy in pts: cube(L,o,fx,fx+t,fy,fy+t,0,h,c,V)

def sofa(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); f=V['fabric']; w=V['wood']; acc=V['accent']; st=V.get('furn','std')
    if st=='chunk':
        cube(L,o,x+0.05,x+1.95,y+0.12,y+0.92,0,13,shade(f,0.05),V)
        cube(L,o,x+0.05,x+1.95,y+0.12,y+0.42,13,30,shade(f,0.12),V)
        for ax in (x+0.05,x+1.65): cube(L,o,ax,ax+0.3,y+0.12,y+0.92,13,22,f,V)
        cube(L,o,x+0.35,x+1.65,y+0.42,y+0.92,13,16,f,V)
    elif st=='slim':
        legs(L,o,[(x+0.15,y+0.2),(x+1.8,y+0.2),(x+0.15,y+0.8),(x+1.8,y+0.8)],0.05,8,w,V)
        cube(L,o,x+0.1,x+1.9,y+0.15,y+0.9,8,13,shade(f,0.08),V)
        cube(L,o,x+0.1,x+1.9,y+0.15,y+0.3,13,26,shade(f,0.1),V)
        for i in range(3):
            c0=x+0.14+i*0.58; cube(L,o,c0,c0+0.56,y+0.3,y+0.88,13,16,f,V)
        cube(L,o,x+0.1,x+0.2,y+0.15,y+0.9,13,19,shade(f,0.05),V); cube(L,o,x+1.8,x+1.9,y+0.15,y+0.9,13,19,shade(f,0.05),V)
    elif st=='retro':
        legs(L,o,[(x+0.2,y+0.25),(x+1.72,y+0.25),(x+0.2,y+0.78),(x+1.72,y+0.78)],0.08,5,w,V)
        cube(L,o,x+0.12,x+1.88,y+0.15,y+0.92,5,12,shade(f,0.1),V)
        for i in range(3):
            c0=x+0.14+i*0.58
            cube(L,o,c0,c0+0.56,y+0.12,y+0.34,12,34,shade(f,0.04*i),V)
            cube(L,o,c0,c0+0.56,y+0.34,y+0.9,12,18,f,V)
        cube(L,o,x+0.12,x+1.88,y+0.12,y+0.34,34,36,shade(f,0.15),V)
    elif st=='lux':
        legs(L,o,[(x+0.12,y+0.2),(x+1.82,y+0.2),(x+0.12,y+0.82),(x+1.82,y+0.82)],0.06,4,V.get('gold',hx('#E0B040')),V)
        cube(L,o,x+0.06,x+1.94,y+0.12,y+0.92,4,13,shade(f,0.08),V)
        cube(L,o,x+0.06,x+1.94,y+0.12,y+0.34,13,32,shade(f,0.12),V)
        for i in range(4):
            c0=x+0.3+i*0.35; cube(L,o,c0,c0+0.3,y+0.3,y+0.36,16,29,f,V)
        cube(L,o,x+0.28,x+1.72,y+0.34,y+0.9,13,17,f,V)
        for ax in (x+0.06,x+1.72): cube(L,o,ax,ax+0.22,y+0.12,y+0.92,13,24,shade(f,0.04),V)
        cube(L,o,x+0.06,x+1.94,y+0.9,y+0.93,6,8,V.get('gold',hx('#E0B040')),V)
    else:
        legs(L,o,[(x+0.12,y+0.2),(x+1.8,y+0.2),(x+0.12,y+0.78),(x+1.8,y+0.78)],0.08,4,w,V)
        cube(L,o,x+0.08,x+1.92,y+0.15,y+0.9,4,12,shade(f,0.08),V)
        cube(L,o,x+0.08,x+1.92,y+0.12,y+0.36,12,30,shade(f,0.12),V)
        for i in range(2): c0=x+0.34+i*0.66; cube(L,o,c0,c0+0.62,y+0.34,y+0.46,14,28,f,V)
        for i in range(2): c0=x+0.32+i*0.69; cube(L,o,c0,c0+0.66,y+0.42,y+0.88,12,16,f,V)
        for ax in (x+0.08,x+1.68): cube(L,o,ax,ax+0.24,y+0.15,y+0.9,12,21,shade(f,0.05),V)
        if V.get('detail'): cube(L,o,x+0.08,x+1.92,y+0.89,y+0.91,8,10,V['accent'],V)
    cube(L,o,x+0.4,x+0.62,y+0.48,y+0.58,16,25,acc,V)
    if V.get('detail'): cube(L,o,x+1.3,x+1.52,y+0.5,y+0.6,16,24,V['books'][0],V)
    finish(cv,L,V)

def chair(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']; st=V.get('furn','std'); f=V['fabric']
    if st=='chunk':
        cube(L,o,x+0.15,x+0.85,y+0.15,y+0.85,0,16,w,V); cube(L,o,x+0.22,x+0.8,y+0.3,y+0.8,16,18,f,V)
        cube(L,o,x+0.15,x+0.85,y+0.15,y+0.3,16,36,w,V)
    elif st=='slim':
        legs(L,o,[(x+0.22,y+0.22),(x+0.74,y+0.22),(x+0.22,y+0.74),(x+0.74,y+0.74)],0.05,15,w,V)
        cube(L,o,x+0.18,x+0.82,y+0.18,y+0.82,15,17,w,V)
        cube(L,o,x+0.18,x+0.82,y+0.18,y+0.24,26,36,w,V)
        for sx in (0.18,0.77): cube(L,o,x+sx,x+sx+0.05,y+0.18,y+0.23,17,36,w,V)
    elif st=='lux':
        g=V.get('gold',hx('#E0B040'))
        legs(L,o,[(x+0.2,y+0.2),(x+0.74,y+0.2),(x+0.2,y+0.74),(x+0.74,y+0.74)],0.06,12,g,V)
        cube(L,o,x+0.14,x+0.86,y+0.14,y+0.86,12,18,f,V)
        cube(L,o,x+0.14,x+0.86,y+0.14,y+0.3,18,44,shade(f,0.08),V)
    elif st=='retro':
        cube(L,o,x+0.42,x+0.58,y+0.42,y+0.58,0,12,V.get('metal',hx('#3A3550')),V); cube(L,o,x+0.28,x+0.72,y+0.28,y+0.72,0,2,V.get('metal',hx('#3A3550')),V)
        cube(L,o,x+0.14,x+0.86,y+0.14,y+0.86,12,17,f,V)
        cube(L,o,x+0.14,x+0.86,y+0.14,y+0.3,17,34,f,V)
        for sx in (0.14,0.7): cube(L,o,x+sx,x+sx+0.16,y+0.3,y+0.86,17,23,shade(f,0.06),V)
    else:
        legs(L,o,[(x+0.2,y+0.2),(x+0.72,y+0.2),(x+0.2,y+0.72),(x+0.72,y+0.72)],0.08,14,w,V)
        cube(L,o,x+0.16,x+0.84,y+0.16,y+0.84,14,17,w,V); cube(L,o,x+0.24,x+0.78,y+0.26,y+0.8,17,19,f,V)
        for sx in (0.16,0.76): cube(L,o,x+sx,x+sx+0.08,y+0.16,y+0.24,17,40,w,V)
        cube(L,o,x+0.16,x+0.84,y+0.16,y+0.24,32,40,w,V); cube(L,o,x+0.16,x+0.84,y+0.16,y+0.24,22,25,w,V)
    finish(cv,L,V)

def table(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']; st=V.get('furn','std'); top=25
    if st=='chunk':
        for fx,fy in ((x+0.12,y+0.12),(x+1.6,y+0.12),(x+0.12,y+1.6),(x+1.6,y+1.6)): cube(L,o,fx,fx+0.28,fy,fy+0.28,0,19,shade(w,0.05),V)
        cube(L,o,x+0.04,x+1.96,y+0.04,y+1.96,19,top,w,V)
    elif st=='slim':
        legs(L,o,[(x+0.2,y+0.2),(x+1.74,y+0.2),(x+0.2,y+1.74),(x+1.74,y+1.74)],0.06,23,w,V)
        cube(L,o,x+0.08,x+1.92,y+0.08,y+1.92,23,top,V.get('tabletop',w),V)
    elif st=='lux':
        g=V.get('gold',hx('#E0B040'))
        cube(L,o,x+0.6,x+1.4,y+0.6,y+1.4,0,3,g,V); cube(L,o,x+0.88,x+1.12,y+0.88,y+1.12,3,22,g,V)
        cube(L,o,x+0.1,x+1.9,y+0.1,y+1.9,22,top,V.get('tabletop',w),V)
    elif st=='retro':
        top=18
        cube(L,o,x+0.2,x+1.8,y+0.2,y+1.8,0,3,shade(w,0.15),V); cube(L,o,x+0.3,x+1.7,y+0.3,y+1.7,3,14,shade(w,0.08),V)
        cube(L,o,x+0.05,x+1.95,y+0.05,y+1.95,14,top,w,V)
    else:
        legs(L,o,[(x+0.15,y+0.15),(x+1.72,y+0.15),(x+0.15,y+1.72),(x+1.72,y+1.72)],0.13,21,shade(w,0.05),V)
        cube(L,o,x+0.1,x+1.9,y+0.1,y+1.9,18,21,shade(w,0.1),V)
        if V.get('detail'): cube(L,o,x+0.6,x+1.4,y+1.9,y+1.92,18,21,V['accent'],V)
        cube(L,o,x+0.04,x+1.96,y+0.04,y+1.96,21,top,w,V)
    finish(cv,L,V)
    I=Layer(cv.w,cv.h); t=top
    cube(I,o,x+0.5,x+0.68,y+1.1,y+1.28,t,t+7,V['accent'],V); cube(I,o,x+0.68,x+0.73,y+1.16,y+1.22,t+2,t+5,V['accent'],V)
    b=V['books']; cube(I,o,x+1.05,x+1.5,y+0.45,y+0.8,t,t+3,b[0],V); cube(I,o,x+1.1,x+1.45,y+0.5,y+0.75,t+3,t+6,b[1],V)
    cube(I,o,x+1.25,x+1.4,y+1.3,y+1.45,t,t+9,V.get('vase',hx('#7CC4F0')),V); cube(I,o,x+1.27,x+1.38,y+1.32,y+1.43,t+13,t+17,hx('#F27AA0'),V); cube(I,o,x+1.31,x+1.34,y+1.36,y+1.39,t+9,t+13,hx('#3F8A4A'),V)
    if V.get('detail'):
        cube(I,o,x+0.35,x+0.6,y+0.35,y+0.6,t,t+1,WHITE,V); cube(I,o,x+0.42,x+0.53,y+0.42,y+0.53,t+1,t+3,V['fabric'],V)
    finish(cv,I,V)

def plant(cv,o,x,y,V,size=1.0,kind=None):
    L=Layer(cv.w,cv.h); lf=V['leaf']; kind=kind or V.get('plant','bush')
    cube(L,o,x+0.28,x+0.72,y+0.28,y+0.72,0,14,V['pot'],V); cube(L,o,x+0.24,x+0.76,y+0.24,y+0.76,14,18,light(V['pot'],0.15),V)
    if kind=='cactus':
        cube(L,o,x+0.4,x+0.6,y+0.4,y+0.6,18,48*size,lf,V); cube(L,o,x+0.25,x+0.4,y+0.45,y+0.57,28,32,lf,V); cube(L,o,x+0.25,x+0.36,y+0.45,y+0.57,32,40,lf,V)
        cube(L,o,x+0.6,x+0.74,y+0.43,y+0.55,34,38,lf,V); cube(L,o,x+0.64,x+0.74,y+0.43,y+0.55,38,44,lf,V)
    elif kind=='palm':
        cube(L,o,x+0.46,x+0.54,y+0.46,y+0.54,18,40*size,hx('#7A5232'),V)
        h=40*size
        for dx,dy in ((-0.35,0),(0.35,0),(0,-0.35),(0,0.35)):
            cube(L,o,x+0.5+min(0,dx)-0.06,x+0.5+max(0,dx)+0.06,y+0.5+min(0,dy)-0.06,y+0.5+max(0,dy)+0.06,h-2,h+2,lf,V)
        for dx,dy in ((-0.4,0),(0.4,0),(0,-0.4),(0,0.4)):
            cube(L,o,x+0.5+dx-0.08,x+0.5+dx+0.08,y+0.5+dy-0.08,y+0.5+dy+0.08,h-8,h-2,shade(lf,0.08),V)
        cube(L,o,x+0.4,x+0.6,y+0.4,y+0.6,h,h+6,light(lf,0.1),V)
    else:
        cube(L,o,x+0.46,x+0.54,y+0.46,y+0.54,18,26,hx('#6B4430'),V)
        for (dx,dy,h,k) in [(0.5,0.5,24,0),(0.32,0.55,32,1),(0.62,0.38,33,2),(0.5,0.5,42,1),(0.4,0.36,50,0),(0.6,0.6,46,2)]:
            c=[lf,light(lf,0.15),shade(lf,0.1)][k]; h=24+(h-24)*size
            cube(L,o,x+dx-0.15,x+dx+0.15,y+dy-0.15,y+dy+0.15,h,h+9,c,V)
    finish(cv,L,V)

def lamp(cv,o,x,y,V):
    G=Layer(cv.w,cv.h); p=P(o,x+0.5,y+0.5)
    for yy in range(-11,12):
        for xx in range(-24,25):
            if (xx/24)**2+(yy/11)**2<=1: G.px(p[0]+xx,p[1]+yy,V.get('glow',hx('#FFE9A8')),V.get('glowa',90))
    cv.put(G)
    L=Layer(cv.w,cv.h); m=V.get('metal',hx('#3A3550')); st=V.get('furn','std')
    cube(L,o,x+0.32,x+0.68,y+0.32,y+0.68,0,3,m,V); cube(L,o,x+0.46,x+0.54,y+0.46,y+0.54,3,44,m,V)
    if st=='retro': cube(L,o,x+0.2,x+0.8,y+0.2,y+0.8,44,52,V['shade'],V); cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,52,60,V['shade'],V)
    elif st=='slim': cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,46,58,V['shade'],V)
    elif st=='lux': cube(L,o,x+0.2,x+0.8,y+0.2,y+0.8,46,62,V['shade'],V); cube(L,o,x+0.2,x+0.8,y+0.2,y+0.8,46,48,V.get('gold',hx('#E0B040')),V)
    else: cube(L,o,x+0.24,x+0.76,y+0.24,y+0.76,44,60,V['shade'],V)
    finish(cv,L,V)

def shelf(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']; x0,x1,y0,y1=x+0.05,x+1.95,y+0.08,y+0.55; st=V.get('furn','std')
    H=72 if st!='retro' else 52
    rows=[0,23,46,69] if H==72 else [0,24,49]
    if st=='slim': x1=x+1.6
    cube(L,o,x0,x1,y0,y0+0.06,0,H,shade(w,0.25),V)
    th=0.07 if st!='chunk' else 0.14
    cube(L,o,x0,x0+th,y0,y1,0,H,w,V)
    for hgt in rows: cube(L,o,x0,x1,y0,y1,hgt,hgt+(3 if st!='chunk' else 5),w,V)
    rnd=random.Random(4); first=1 if V.get('detail') else 0
    if first:
        for i in range(3):
            a=x0+th+0.02+i*(x1-x0-2*th)/3; b=a+(x1-x0-2*th)/3-0.03
            cube(L,o,a,b,y1-0.03,y1,3,22,shade(w,0.06),V); cube(L,o,(a+b)/2-0.05,(a+b)/2+0.05,y1,y1+0.03,12,14,V.get('gold',hx('#E0B040')),V)
    for row in range(first,len(rows)-1):
        base=rows[row]+3; t=x0+th+0.03
        while t<x1-th-0.12:
            bw=rnd.choice([0.07,0.09,0.11,0.13]); bh=rnd.randint(12,18)
            if rnd.random()<0.1: t+=0.12; continue
            c=rnd.choice(V['books'])
            if rnd.random()<0.15 and t<x1-0.4:
                cube(L,o,t,t+0.35,y0+0.12,y1-0.06,base,base+4,c,V); t+=0.38; continue
            cube(L,o,t,t+bw,y0+0.12,y1-0.06,base,base+bh,c,V); t+=bw+0.015
    cube(L,o,x1-th,x1,y0,y1,0,H,w,V)
    if st=='retro':
        cube(L,o,x0+0.3,x0+0.6,y0+0.15,y0+0.45,H,H+14,V['accent'],V)
    finish(cv,L,V)

def rug(cv,o,x,y,w,l,V):
    L=Layer(cv.w,cv.h); c1,c2=V['rug']; pat=V.get('rugpat','stripes'); a=P(o,x,y)
    def f(u,v,U,Vv,px,py):
        if min(u,v,1-u,1-v)<0.1: return c2
        if pat=='plain': return c1
        if pat=='diamond': return c2 if (abs(u-0.5)+abs(v-0.5))%0.25<0.07 else c1
        if pat=='check': return c2 if (int(u*6)+int(v*6))%2 else c1
        return c2 if int(u*8)%3==1 else c1
    L.face(a,sub(P(o,x+w,y),a),sub(P(o,x,y+l),a),f); cv.put(L)

def extra_tv(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']
    cube(L,o,x,x+0.5,y,y+1.4,0,16,w,V)
    cube(L,o,x+0.12,x+0.38,y+0.3,y+1.1,16,38,V.get('metal',hx('#3A3550')),V)
    finish(cv,L,V)

# ---------------- figure ----------------
def figure(cv,fx,fy,V,look):
    o=(fx,fy); L=Layer(cv.w,cv.h); A=V['prop']; k=A.get('k',1.0)
    shadow(cv,fx,fy,13*k,5*k,V)
    q=lambda v: v*S*k
    leg=A['leg']*k; tor=A['tor']*k; hd=A['head']*k; lw=A.get('lw',4); aw=A.get('aw',3); tw=A.get('tw',7); hwid=A.get('hwid',hd/2/k)
    sh=look.get('shoes',hx('#3A3550')); pa=look['bottom']; tp=look['top']; sk=look['skin']
    gap=A.get('gap',1)
    for sx in (-1,1):
        x0=q(-gap-lw) if sx<0 else q(gap); x1=x0+q(lw)
        cube(L,o,x0,x1,q(-3),q(3),3*k,leg,pa,V)
        cube(L,o,x0,x1,q(-3),q(4.5),0,3*k,sh,V)
        if look.get('sole'): cube(L,o,x0,x1,q(-3),q(4.5),0,1*k,look['sole'],V)
    if look.get('skirt'): cube(L,o,q(-tw),q(tw),q(-4.5),q(4.5),leg-7*k,leg+2*k,look['skirt'],V)
    cube(L,o,q(-tw),q(tw),q(-4),q(4),leg,leg+tor,tp,V)
    if look.get('jacket'):
        j=look['jacket']; cube(L,o,q(-tw-0.3),q(-1),q(-4.3),q(4.3),leg,leg+tor,j,V); cube(L,o,q(1),q(tw+0.3),q(-4.3),q(4.3),leg,leg+tor,j,V)
    if look.get('belt'): cube(L,o,q(-tw),q(tw),q(-4.1),q(4.1),leg,leg+2*k,shade(pa,0.25),V)
    if look.get('stripe'): cube(L,o,q(-tw),q(tw),q(-4.05),q(4.05),leg+tor*0.45,leg+tor*0.6,look['stripe'],V)
    if look.get('collar'): cube(L,o,q(-3),q(3),q(3.6),q(4.4),leg+tor-3*k,leg+tor,look['collar'],V)
    if look.get('tie'): cube(L,o,q(-1),q(1),q(4.0),q(4.6),leg+tor*0.35,leg+tor-2*k,look['tie'],V)
    if look.get('pocket'): cube(L,o,q(2),q(5),q(4.0),q(4.4),leg+tor*0.5,leg+tor*0.75,shade(tp,0.15),V)
    if look.get('scarf'): cube(L,o,q(-tw),q(tw),q(-4.3),q(4.3),leg+tor-3*k,leg+tor,look['scarf'],V); cube(L,o,q(1),q(4),q(4.1),q(4.6),leg+tor-10*k,leg+tor-2*k,look['scarf'],V)
    for sx in (-1,1):
        x0=q(-tw-aw) if sx<0 else q(tw); x1=x0+q(aw); slv=look.get('sleeve',look.get('jacket',tp))
        al=A.get('arm',12)
        cube(L,o,x0,x1,q(-2),q(2),leg+tor-al*k,leg+tor,slv,V)
        if look.get('short'): cube(L,o,x0,x1,q(-2),q(2),leg+tor-al*k,leg+tor-5*k,sk,V)
        cube(L,o,x0,x1,q(-2),q(2),leg+tor-(al+3)*k,leg+tor-al*k,sk,V)
    h0=leg+tor
    if A.get('neck'): cube(L,o,q(-2),q(2),q(-2),q(2),h0,h0+A['neck']*k,sk,V); h0+=A['neck']*k
    hw=hwid
    cube(L,o,q(-hw),q(hw),q(-hd/2/k),q(hd/2/k),h0,h0+hd,sk,V)
    hy=hd/2/k
    hr=look.get('hair')
    if hr is not None:
        hc=look['haircol']
        cube(L,o,q(-hw-0.5),q(hw+0.5),q(-hy-0.5),q(hy-3),h0+hd*0.35,h0+hd+2*k,hc,V)
        cube(L,o,q(-hw-0.5),q(hw+0.5),q(-hy-0.5),q(hy+0.5),h0+hd-1*k,h0+hd+2*k,hc,V)
        if hr=='pony': cube(L,o,q(-hw-0.5),q(hw+0.5),q(hy-3),q(hy+0.6),h0+hd-4*k,h0+hd+2*k,hc,V)
        if hr=='lang': cube(L,o,q(-hw-1),q(-hw+2),q(-hy-0.5),q(hy+0.6),h0+hd*0.1,h0+hd+2*k,hc,V)
        if hr=='knot': cube(L,o,q(-3),q(3),q(-4),q(2),h0+hd+2*k,h0+hd+7*k,hc,V)
        if hr=='hoog': cube(L,o,q(-hw-0.5),q(hw+0.5),q(-hy-0.5),q(hy+0.5),h0+hd+2*k,h0+hd+6*k,hc,V)
        if hr=='afro': cube(L,o,q(-hw-2.5),q(hw+2.5),q(-hy-2.5),q(hy-1),h0+hd*0.3,h0+hd+6*k,hc,V); cube(L,o,q(-hw-2.5),q(hw+2.5),q(-hy-2.5),q(hy+1),h0+hd-1*k,h0+hd+6*k,hc,V)
        if hr=='staart': cube(L,o,q(-2),q(2),q(-hy-4),q(-hy-0.5),h0+hd*0.2,h0+hd*0.8,hc,V)
        if hr=='zij': cube(L,o,q(-hw-0.5),q(hw+0.5),q(hy-4),q(hy+0.6),h0+hd-3*k,h0+hd+2*k,hc,V); cube(L,o,q(hw-3),q(hw+0.5),q(-hy),q(hy+0.6),h0+hd*0.4,h0+hd,hc,V)
    if look.get('hat')=='pet':
        c=look['hatc']; cube(L,o,q(-hw-0.5),q(hw+0.5),q(-hy-0.5),q(hy+0.5),h0+hd-1*k,h0+hd+4*k,c,V); cube(L,o,q(-hw),q(hw),q(hy),q(hy+5),h0+hd-1*k,h0+hd,shade(c,0.1),V)
    if look.get('hat')=='muts':
        c=look['hatc']; cube(L,o,q(-hw-0.5),q(hw+0.5),q(-hy-0.5),q(hy+0.5),h0+hd-3*k,h0+hd+5*k,c,V); cube(L,o,q(-2),q(2),q(-2),q(2),h0+hd+5*k,h0+hd+9*k,WHITE,V)
    if look.get('hat')=='rand':
        c=look['hatc']; cube(L,o,q(-hw-4),q(hw+4),q(-hy-4),q(hy+4),h0+hd,h0+hd+2*k,c,V); cube(L,o,q(-hw+0.5),q(hw-0.5),q(-hy+0.5),q(hy-0.5),h0+hd+2*k,h0+hd+7*k,c,V); cube(L,o,q(-hw+0.5),q(hw-0.5),q(-hy+0.5),q(hy-0.5),h0+hd+2*k,h0+hd+3*k,look.get('band',shade(c,0.3)),V)
    if look.get('hat')=='hoge':
        c=look['hatc']; cube(L,o,q(-hw-2),q(hw+2),q(-hy-2),q(hy+2),h0+hd,h0+hd+1.5*k,c,V); cube(L,o,q(-hw+1),q(hw-1),q(-hy+1),q(hy-1),h0+hd+1.5*k,h0+hd+10*k,c,V)
    fy0=q(hy); ey=V.get('eye','2x3'); es=A.get('es',2.5)
    e=P(o,q(-es-0.5),fy0,h0+hd*0.55); e2=P(o,q(es-0.5),fy0,h0+hd*0.55)
    for p in (e,e2):
        if ey=='2x3': L.rect(p[0]-1,p[1]-2,2,3,INK); L.px(p[0]-1,p[1]-2,WHITE)
        elif ey=='1x2': L.rect(p[0],p[1]-1,1,2,INK)
        elif ey=='3x3': L.rect(p[0]-1,p[1]-2,3,3,WHITE); L.rect(p[0],p[1]-1,2,2,INK)
        elif ey=='4x4': L.rect(p[0]-2,p[1]-3,4,4,WHITE); L.rect(p[0]-1,p[1]-2,2,3,INK); L.px(p[0]-1,p[1]-2,WHITE)
        elif ey=='dot': L.rect(p[0],p[1]-1,2,2,INK)
    if ey=='visor':
        L.line((e[0]-2,e[1]-1),(e2[0]+2,e2[1]-1),look.get('visorc',hx('#3FE0E0'))); L.line((e[0]-2,e[1]),(e2[0]+2,e2[1]),look.get('visorc',hx('#3FE0E0')))
    if look.get('glasses'):
        for p in (e,e2): L.rect(p[0]-2,p[1]-3,5,1,INK); L.rect(p[0]-2,p[1]+1,5,1,INK); L.px(p[0]-2,p[1]-2,INK); L.px(p[0]-2,p[1],INK); L.px(p[0]+2,p[1]-2,INK); L.px(p[0]+2,p[1],INK)
        L.line((e[0]+3,e[1]-2),(e2[0]-2,e2[1]-2),INK)
    if A.get('nose'):
        n=P(o,q(-0.5),fy0,h0+hd*0.42); L.rect(n[0],n[1]-1,1,2,shade(sk,0.25))
    if V.get('brows'):
        for p in (e,e2): L.rect(p[0]-1,p[1]-4,3,1,shade(look.get('haircol',sk),0.3))
    mo=V.get('mouth','line')
    m=P(o,q(-0.5),fy0,h0+hd*0.28)
    if mo=='line': L.rect(m[0]-1,m[1],3,1,shade(sk,0.5))
    elif mo=='smile': L.px(m[0]-2,m[1]-1,shade(sk,0.5)); L.rect(m[0]-1,m[1],3,1,shade(sk,0.5)); L.px(m[0]+2,m[1]-1,shade(sk,0.5))
    elif mo=='open': L.rect(m[0]-1,m[1]-1,3,2,hx('#7A2A3A'))
    if V.get('blush'):
        for p in (e,e2): L.rect(p[0]-2,p[1]+2,2,1,mix(sk,hx('#F07A7A'),0.5))
    finish(cv,L,V,'av')

# ---------------- scenes ----------------
def scene(V,path):
    W,H=340,272; cv=Canvas(W,H,V.get('bg',hx('#FBF3E4'))); o=(160,104)
    room(cv,o,V); window(cv,o,V); picture(cv,o,V); rug(cv,o,1.2,1.6,2.0,1.6,V)
    items=[(0.6,lambda:shelf(cv,o,0.1,0,V)),(3.2,lambda:sofa(cv,o,2.15,0.05,V)),(5.2,lambda:lamp(cv,o,4.25,0.9,V)),
           (3.4,lambda:plant(cv,o,0.05,2.85,V)),(5.6,lambda:table(cv,o,1.5,1.7,V)),(6.6,lambda:chair(cv,o,3.5,2.6,V))]
    for (ex,ey,kind,sz) in V.get('plants_extra',[]):
        items.append((ex+ey+0.5,lambda ex=ex,ey=ey,kind=kind,sz=sz:plant(cv,o,ex,ey,V,sz,kind)))
    if V.get('tv'): items.append((4.4,lambda:extra_tv(cv,o,4.35,1.75,V)))
    for i,(x,y) in enumerate([(0.9,1.4),(4.3,2.9),(2.3,3.6)]):
        p=P(o,x,y); items.append((x+y,lambda p=p,lk=V['looks'][i]:figure(cv,p[0],p[1],V,lk)))
    for _,f in sorted(items,key=lambda t:t[0]): f()
    cv.save(path,3)

def lineup(V,path):
    W,H=250,100; cv=Canvas(W,H,V.get('bg',hx('#FBF3E4')))
    for i,lk in enumerate(V['looks']): figure(cv,27+i*49,H-10,V,lk)
    cv.save(path,4)
