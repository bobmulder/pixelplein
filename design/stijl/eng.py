"""Pixel engine for Pixelplein detail studies: layers, auto outlines, cel-shaded volumes, textured iso faces."""
from PIL import Image
import math, colorsys, random

def hx(s): s=s.lstrip('#'); return tuple(int(s[i:i+2],16) for i in (0,2,4))
def mix(a,b,t): return tuple(round(a[i]+(b[i]-a[i])*t) for i in range(3))
def _tw(h,t,a): d=(t-h+0.5)%1.0-0.5; return (h+d*a)%1.0
def shade(c,t):
    h,l,s=colorsys.rgb_to_hls(*[v/255 for v in c])
    tg=colorsys.hls_to_rgb(_tw(h,0.72,0.35),0.14,min(max(s,0.25),0.55))
    return mix(c,tuple(round(v*255) for v in tg),t)
def light(c,t):
    h,l,s=colorsys.rgb_to_hls(*[v/255 for v in c])
    h=_tw(h,0.13,t*0.35); l=l+(0.97-l)*t; s=s*(1-t*0.15)
    return tuple(round(v*255) for v in colorsys.hls_to_rgb(h,l,s))
def ramp(c,n=5,spread=0.45):
    """n tones dark->light, base in the middle."""
    m=n//2; out=[]
    for i in range(n):
        k=(i-m)/max(m,1)
        out.append(shade(c,-k*spread*1.1) if k<0 else light(c,k*spread))
    return out
INK=hx('#2B2340'); WHITE=(255,255,255)
BAYER=[[0,8,2,10],[12,4,14,6],[3,11,1,9],[15,7,13,5]]

class Layer:
    def __init__(s,w,h): s.w,s.h=w,h; s.im=Image.new('RGBA',(w,h),(0,0,0,0)); s.p=s.im.load()
    def px(s,x,y,c,a=255):
        x,y=int(round(x)),int(round(y))
        if 0<=x<s.w and 0<=y<s.h: s.p[x,y]=c+(a,)
    def get(s,x,y):
        if 0<=x<s.w and 0<=y<s.h: return s.p[x,y]
        return (0,0,0,0)
    def rect(s,x,y,w,h,c):
        for yy in range(int(y),int(y+h)):
            for xx in range(int(x),int(x+w)): s.px(xx,yy,c)
    def hline(s,x0,x1,y,c):
        for x in range(int(min(x0,x1)),int(max(x0,x1))+1): s.px(x,y,c)
    def line(s,a,b,c):
        x0,y0=a; x1,y1=b; n=int(max(abs(x1-x0),abs(y1-y0)))+1
        for i in range(n+1):
            t=i/max(n,1); s.px(x0+(x1-x0)*t,y0+(y1-y0)*t,c)
    def poly(s,pts,c):
        ys=[p[1] for p in pts]
        for y in range(int(math.floor(min(ys))),int(math.ceil(max(ys)))+1):
            yc=y+0.5; xs=[]
            for i in range(len(pts)):
                (x0,y0),(x1,y1)=pts[i],pts[(i+1)%len(pts)]
                if (y0<=yc<y1) or (y1<=yc<y0): xs.append(x0+(yc-y0)*(x1-x0)/(y1-y0))
            xs.sort()
            for i in range(0,len(xs)-1,2):
                for x in range(int(math.ceil(xs[i]-0.5)),int(math.ceil(xs[i+1]-0.5))): s.px(x,y,c)
    def ell(s,cx,cy,rx,ry,c):
        for y in range(int(cy-ry-1),int(cy+ry+2)):
            for x in range(int(cx-rx-1),int(cx+rx+2)):
                if ((x+0.5-cx)/rx)**2+((y+0.5-cy)/ry)**2<=1: s.px(x,y,c)
    def ball(s,cx,cy,rx,ry,rmp,lx=-0.6,ly=-0.7,dither=True,bands=None,clip=None,spec=True):
        """cel-shaded ellipsoid; rmp dark->light."""
        n=len(rmp); L=(lx,ly,0.55); ln=math.sqrt(sum(v*v for v in L)); L=[v/ln for v in L]
        for y in range(int(cy-ry-1),int(cy+ry+2)):
            for x in range(int(cx-rx-1),int(cx+rx+2)):
                dx=(x+0.5-cx)/rx; dy=(y+0.5-cy)/ry; d=dx*dx+dy*dy
                if d>1: continue
                if clip and not clip(x,y): continue
                nz=math.sqrt(1-d); dot=max(0,dx*L[0]+dy*L[1]+nz*L[2])
                v=dot*(n-1)
                if dither: v+= (BAYER[y%4][x%4]/16-0.5)*0.9
                i=max(0,min(n-1,int(round(v))))
                s.px(x,y,rmp[i])
        if spec: s.rect(round(cx-rx*0.45),round(cy-ry*0.55),2 if rx>4 else 1,1 if ry<6 else 2,light(rmp[-1],0.6))
    def cyl(s,x0,x1,y0,y1,rmp,dither=True):
        """vertical cylinder band shading left-lit."""
        n=len(rmp); w=x1-x0
        for x in range(int(x0),int(x1)):
            u=(x+0.5-x0)/w*2-1; nz=math.sqrt(max(0,1-u*u)); dot=max(0,-u*0.6+nz*0.8)
            for y in range(int(y0),int(y1)):
                v=dot*(n-1)
                if dither: v+=(BAYER[y%4][x%4]/16-0.5)*0.8
                s.px(x,y,rmp[max(0,min(n-1,int(round(v))))])
    def face(s,o,a,b,fn):
        det=a[0]*b[1]-a[1]*b[0]
        if abs(det)<1e-6: return
        xs=[o[0],o[0]+a[0],o[0]+b[0],o[0]+a[0]+b[0]]; ys=[o[1],o[1]+a[1],o[1]+b[1],o[1]+a[1]+b[1]]
        la=math.hypot(*a); lb=math.hypot(*b)
        for y in range(int(math.floor(min(ys))),int(math.ceil(max(ys)))+1):
            for x in range(int(math.floor(min(xs))),int(math.ceil(max(xs)))+1):
                px,py=x+0.5-o[0],y+0.5-o[1]
                u=(px*b[1]-py*b[0])/det; v=(a[0]*py-a[1]*px)/det
                if -0.001<=u<1.001 and -0.001<=v<1.001:
                    c=fn(u,v,u*la,v*lb,x,y)
                    if c is not None: s.px(x,y,c)
    def outline(s,mode='self',col=INK,amount=0.6,skip_bottom=False):
        src=s.im.copy(); sp=src.load(); out=[]
        for y in range(s.h):
            for x in range(s.w):
                if sp[x,y][3]: continue
                nb=None
                for dx,dy in ((1,0),(-1,0),(0,1),(0,-1)):
                    xx,yy=x+dx,y+dy
                    if 0<=xx<s.w and 0<=yy<s.h and sp[xx,yy][3]: nb=sp[xx,yy]; break
                if nb: out.append((x,y,nb))
        for x,y,nb in out:
            c=col if mode=='black' else shade(nb[:3],amount)
            s.p[x,y]=c+(255,)
    def inner_lines(s,col_fn):
        """darken pixels where neighbour colour differs strongly (object part separation)."""
        pass

class Canvas(Layer):
    def __init__(s,w,h,bg): super().__init__(w,h); s.im.paste(bg+(255,),(0,0,w,h)); s.p=s.im.load()
    def put(s,layer): s.im.alpha_composite(layer.im); s.p=s.im.load()
    def save(s,path,scale): s.im.resize((s.w*scale,s.h*scale),Image.NEAREST).save(path)

HW,HH=32,16
def P(o,x,y,up=0): return (round(o[0]+(x-y)*HW), round(o[1]+(x+y)*HH-up))
def sub(a,b): return (a[0]-b[0],a[1]-b[1])

def tex_plain(c): return lambda u,v,U,V,x,y: c
def tex_wood(c,dark,vertical=False,seed=1):
    def f(u,v,U,V,x,y):
        t=U if vertical else V
        w=math.sin((U if not vertical else V)*0.18+seed)*1.4
        if int(t+w+seed*3)%5==0: return dark
        return c
    return f
def tex_fabric(c,c2):
    return lambda u,v,U,V,x,y: c2 if (x+y)%2==0 and (x//2+y//2)%2==0 else c
def tex_dither(c1,c2,amt):
    return lambda u,v,U,V,x,y: c2 if BAYER[y%4][x%4]/16<amt else c1

def box(L,o,x0,x1,y0,y1,h0,h1,top,left,right,rim=None,rimR=None):
    """top/left/right: colour or texture fn."""
    tf=lambda t: t if callable(t) else tex_plain(t)
    if h1>h0:
        L.face(P(o,x0,y1,h0),sub(P(o,x1,y1,h0),P(o,x0,y1,h0)),(0,-(h1-h0)),tf(left))
        L.face(P(o,x1,y1,h0),sub(P(o,x1,y0,h0),P(o,x1,y1,h0)),(0,-(h1-h0)),tf(right))
    L.face(P(o,x0,y0,h1),sub(P(o,x1,y0,h1),P(o,x0,y0,h1)),sub(P(o,x0,y1,h1),P(o,x0,y0,h1)),tf(top))
    if rim:
        L.line(P(o,x0,y1,h1),P(o,x1,y1,h1),rim)
    if rimR and h1>h0:
        L.line(P(o,x1,y1,h1),P(o,x1,y0,h1),rimR)

def cbox(L,o,x0,x1,y0,y1,h0,h1,c,tex=None,rim=True,spread=0.4):
    r=ramp(c,5,spread)
    top=tex(r[3],r[2]) if tex else r[3]
    left=tex(r[2],r[1]) if tex else r[2]
    right=tex(r[1],r[0]) if tex else r[1]
    box(L,o,x0,x1,y0,y1,h0,h1,top,left,right,rim=r[4] if rim else None)

def dshadow(L,cx,cy,rx,ry,c=hx('#3B2F5C'),a=110):
    for y in range(int(cy-ry),int(cy+ry)+1):
        for x in range(int(cx-rx),int(cx+rx)+1):
            if ((x+0.5-cx)/rx)**2+((y+0.5-cy)/ry)**2<=1 and (x+y)%2==0: L.px(x,y,c,a)
