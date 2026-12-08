"""Design system Pixelplein: 'Grote koppen' figures with 'Veel detail' furniture.
Builds on blk2 (flat three-tone blocks, ink outline)."""
from blk2 import *
from blk2 import cube, finish, shadow, legs, S
from eng import Layer, Canvas, P, sub, hx, mix, shade, light, INK, WHITE
from PIL import Image, ImageOps

SKIN=[hx(c) for c in ['#FCE0C4','#F2C29A','#D89A68','#B07448','#83522F','#5A3722']]
PROP=dict(leg=9,tor=12,head=19,tw=6.5,lw=4,aw=3,arm=9,es=3.5,hwid=10,nose=True)

R2=2**0.5

def flat_must(j,i,jn,inn):
    """Whether box j (the jn-th made) has to be drawn before box i (the inn-th) in a flat
    view. Boxes are (lat0,lat1,dep0,dep1,h0,h1,c) in pixels; dep grows towards the viewer."""
    E=1e-3
    if j[5]<=i[4]+E: return True          # wholly below
    if i[5]<=j[4]+E: return False
    if j[3]<=i[2]+E: return True          # wholly behind
    if i[3]<=j[2]+E: return False
    if j[1]<=i[0]+E or i[1]<=j[0]+E: return False   # side by side: they do not overlap
    if abs(j[3]-i[3])<=0.5: return jn<inn            # one on the other: in the order made
    return j[3]<i[3]                      # stuck into each other: the front further back first

def flat_order(bs):
    left=list(enumerate(bs)); out=[]
    while left:
        n=next((i for i in range(len(left)) if not any(j!=i and flat_must(left[j][1],left[i][1],left[j][0],left[i][0]) for j in range(len(left)))),0)
        out.append(left.pop(n)[1])
    return out

def flat_point(o,lat,dep,up,k=1.0):
    """Flat views: the figure turned 45 degrees, so one side faces the viewer.
    lat and dep in pixels of the figure; a pixel sideways is sqrt(2) wide on screen."""
    return (round(o[0]+lat*k*R2), round(o[1]+dep*k*R2/2-up))

def flat_cube(L,o,b,V,k):
    a0,a1,d0,d1,h0,h1,c=b; t,l,r=tones(c,V); tf=lambda col:(lambda *a:col)
    F=lambda a,d,h: flat_point(o,a,d,h,k)
    if h1>h0: L.face(F(a0,d1,h0),sub(F(a1,d1,h0),F(a0,d1,h0)),(0,-(F(a0,d1,h0)[1]-F(a0,d1,h1)[1])),tf(l))
    L.face(F(a0,d0,h1),sub(F(a1,d0,h1),F(a0,d0,h1)),sub(F(a0,d1,h1),F(a0,d0,h1)),tf(t))

def figure(cv,fx,fy,V,look):
    """look['view']: 'schuin' (default, facing the lower left), 'voor' (facing the
    viewer; with back: facing away) or 'zij' (in profile, facing left)."""
    o=(fx,fy); L=Layer(cv.w,cv.h); A=V['prop']; k=A.get('k',1.0)
    back=look.get('back',False); st=look.get('step',0)
    view=look.get('view','schuin'); flat=view!='schuin'; zij=view=='zij'; voor=view=='voor'
    if zij: back=False
    shadow(cv,fx,fy,13*k,5*k,V)
    q=lambda v: v*S*k
    # y helper: in back view the front of the body (+y) is turned away
    Y=lambda a,b: (q(-b),q(-a)) if back else (q(a),q(b))
    bx=[]
    def cb(x0,x1,ya,yb,h0,h1,c):
        if not flat: y0,y1=Y(ya,yb); cube(L,o,q(x0),q(x1),y0,y1,h0,h1,c,V); return
        x0,x1=min(x0,x1),max(x0,x1); ya,yb=min(ya,yb),max(ya,yb); h0,h1=min(h0,h1),max(h0,h1)
        if back: ya,yb=-yb,-ya
        bx.append((x0,x1,ya,yb,h0/k,h1/k,c) if voor else (-yb,-ya,x0,x1,h0/k,h1/k,c))
    def draw_flat():
        for b in flat_order(bx): flat_cube(L,o,(b[0],b[1],b[2],b[3],b[4]*k,b[5]*k,b[6]),V,k)
    leg=A['leg']*k; tor=A['tor']*k; hd=A['head']*k; lw=A.get('lw',4); aw=A.get('aw',3); tw=A.get('tw',7); hw=A.get('hwid',hd/2/k); hy=hd/2/k
    sh=look.get('shoes',hx('#3A3550')); pa=look['bottom']; tp=look['top']; sk=look['skin']
    for sx in (-1,1):
        x0=-0.5-lw if sx<0 else 0.5; dy=st*sx*2.5
        cb(x0,x0+lw,-3+dy,3+dy,3*k,leg,pa)
        cb(x0,x0+lw,-3+dy,4.5+dy,0,3*k,sh)
        if look.get('sole'): cb(x0,x0+lw,-3+dy,4.5+dy,0,1*k,look['sole'])
    if look.get('skirt'): cb(-tw-0.5,tw+0.5,-4.5,4.5,leg-4*k,leg+3*k,look['skirt'])
    cb(-tw,tw,-4,4,leg,leg+tor,tp)
    if look.get('jacket'):
        j=look['jacket']; cb(-tw-0.3,-1.2,-4.3,4.3,leg,leg+tor,j); cb(1.2,tw+0.3,-4.3,4.3,leg,leg+tor,j)
        if back: cb(-tw-0.3,tw+0.3,-4.3,4.3,leg,leg+tor,j)
    if look.get('belt'): cb(-tw,tw,-4.1,4.1,leg,leg+1.5*k,shade(pa,0.25))
    if look.get('stripe'): cb(-tw,tw,-4.05,4.05,leg+tor*0.4,leg+tor*0.6,look['stripe'])
    if not back:
        if look.get('collar'): cb(-3,3,3.6,4.4,leg+tor-2*k,leg+tor,look['collar'])
        if look.get('tie'): cb(-1,1,4.0,4.6,leg+tor*0.3,leg+tor-1.5*k,look['tie'])
        if look.get('pocket'): cb(2,5,4.0,4.4,leg+tor*0.45,leg+tor*0.7,shade(tp,0.15))
        if look.get('buttons'):
            for hh in (0.3,0.6): cb(-0.5,0.5,4.0,4.3,leg+tor*hh,leg+tor*hh+1,look['buttons'])
    if look.get('bag'): cb(-tw-1,-tw+1.5,-3,3,leg+1,leg+6,look['bag']) if back else None
    if look.get('scarf'): cb(-tw,tw,-4.3,4.3,leg+tor-3*k,leg+tor,look['scarf'])
    for sx in (-1,1):
        x0=-tw-aw if sx<0 else tw; slv=look.get('sleeve',look.get('jacket',tp)); al=A.get('arm',10); dy=-st*sx*2
        cb(x0,x0+aw,-2+dy,2+dy,leg+tor-al*k,leg+tor,slv)
        if look.get('short'): cb(x0,x0+aw,-2+dy,2+dy,leg+tor-al*k,leg+tor-4*k,sk)
        cb(x0,x0+aw,-2+dy,2+dy,leg+tor-(al+3)*k,leg+tor-al*k,sk)
    h0=leg+tor
    cb(-hw,hw,-hy,hy,h0,h0+hd,sk)
    hr=look.get('hair'); hc=look.get('haircol',sk)
    if hr is not None:
        if back: cb(-hw-0.5,hw+0.5,-hy-0.5 if flat else -hy+1,hy+0.5,h0+hd*0.3,h0+hd-1.5*k,hc)       # back of head is all hair
        else: cb(-hw-0.5,hw+0.5,-hy-0.5,hy-4,h0+hd*0.35,h0+hd-1.5*k,hc)
        cb(-hw-0.5,hw+0.5,-hy-0.5,hy+0.5,h0+hd-1.5*k,h0+hd+2*k,hc)
        if voor and not back:   # seen from the front: hair down the sides of the face
            for a in (-hw-0.5,hw-1.5): cb(a,a+2,-hy-0.5,hy+0.5,h0+hd*0.5,h0+hd-1.5*k,hc)
        if hr=='pony' and not back: cb(-hw-0.5,hw+0.5,hy-3,hy+0.6,h0+hd-5*k,h0+hd+2*k,hc)
        if hr=='zij' and not back: cb(-hw-0.5,hw+0.5,hy-4,hy+0.6,h0+hd-4*k,h0+hd+2*k,hc); cb(hw-3,hw+0.5,-hy,hy-4 if zij else hy+0.6,h0+hd*0.45,h0+hd,hc)
        if hr=='lang': cb(-hw-1,-hw+2,-hy-0.5,hy+0.6,h0+hd*0.05,h0+hd-1.5*k,hc); cb(hw-2,hw+1,-hy-0.5,hy-4 if zij else hy+0.6,h0+hd*0.05,h0+hd-1.5*k,hc) if back or flat else None
        if hr=='lang': cb(-hw-0.5,hw+0.5,-hy-0.5,hy+0.5,h0+hd-1.5*k,h0+hd+2*k,hc)
        if hr=='knot': cb(-3,3,-4,2,h0+hd+2*k,h0+hd+7*k,hc)
        if hr=='hoog': cb(-hw-0.5,hw+0.5,-hy-0.5,hy+0.5,h0+hd-1.5*k,h0+hd+6*k,hc)
        if hr=='afro': cb(-hw-2.5,hw+2.5,-hy-2.5,hy-4 if zij else hy-2,h0+hd*0.3,h0+hd+6*k,hc); cb(-hw-2.5,hw+2.5,-hy-2.5,hy+1,h0+hd-1*k,h0+hd+6*k,hc)
        if hr=='staart': cb(-2,2,-hy-4,-hy-0.5,h0+hd*0.15,h0+hd*0.75,hc)
        if hr=='krul': 
            for i,(a,b) in enumerate([(-hw-1,-hw+4),(-2,3),(hw-4,hw+1)]): cb(a,b,-hy-1,hy+1,h0+hd+1*k,h0+hd+4*k+(i%2)*2*k,hc)
    ht=look.get('hat'); c=look.get('hatc')
    if ht=='pet':
        cb(-hw-0.5,hw+0.5,-hy-0.5,hy+0.5,h0+hd-1*k,h0+hd+4*k,c); cb(-hw,hw,hy,hy+5,h0+hd-1*k,h0+hd,shade(c,0.1))
    if ht=='muts':
        cb(-hw-0.6,hw+0.6,-hy-0.6,hy+0.6,h0+hd-3*k,h0+hd-0.5*k,look.get('band',WHITE)); cb(-hw-0.3,hw+0.3,-hy-0.3,hy+0.3,h0+hd-0.5*k,h0+hd+5*k,c); cb(-2,2,-2,2,h0+hd+5*k,h0+hd+9*k,look.get('band',WHITE))
    if ht=='rand':
        cb(-hw-4,hw+4,-hy-4,hy+4,h0+hd,h0+hd+2*k,c); cb(-hw+0.2,hw-0.2,-hy+0.2,hy-0.2,h0+hd+2*k,h0+hd+3.5*k,look.get('band',shade(c,0.3))); cb(-hw+0.5,hw-0.5,-hy+0.5,hy-0.5,h0+hd+3.5*k,h0+hd+7*k,c)
    if ht=='hoge':
        cb(-hw-2,hw+2,-hy-2,hy+2,h0+hd,h0+hd+1.5*k,c); cb(-hw+1,hw-1,-hy+1,hy-1,h0+hd+1.5*k,h0+hd+10*k,c)
    if ht=='band': cb(-hw-0.6,hw+0.6,-hy-0.6,hy+0.6,h0+hd*0.72,h0+hd*0.85,c)
    if ht=='koptel':
        cb(-hw-1,-hw+0.5,-2,2,h0+hd*0.45,h0+hd*0.75,c); cb(hw-0.5,hw+1,-2,2,h0+hd*0.45,h0+hd*0.75,c); cb(-hw-1,hw+1,-1,1,h0+hd+2*k,h0+hd+3.5*k,c)
    if flat:
        if zij and not back: cb(-1,1,hy,hy+1.5,h0+hd*0.36,h0+hd*0.46,sk)    # the nose sticks out
        if voor and not back and look.get('beard'): cb(-hw,hw,hy,hy+0.6,h0,h0+hd*0.2,hc)
        draw_flat()
    if back:
        finish(cv,L,V,'av'); return
    ex=look.get('expr','gewoon')
    if zij:
        side_face(L,o,look,sk,hc if hr is not None else sk,ex,hy,hw,h0,hd,k); finish(cv,L,V,'av'); return
    # face
    fy0=q(hy); es=A.get('es',3.5)
    FP=(lambda x,h: flat_point(o,x,hy,h,k)) if voor else (lambda x,h: P(o,q(x),fy0,h))
    e=FP(-es-0.5,h0+hd*0.55); e2=FP(es-0.5,h0+hd*0.55)
    def eye(p,kind):
        if kind=='open': L.rect(p[0]-2,p[1]-3,4,4,WHITE); L.rect(p[0]-1,p[1]-2,2,3,INK); L.px(p[0]-1,p[1]-2,WHITE)
        elif kind=='dicht': L.rect(p[0]-2,p[1]-1,4,1,INK)
        elif kind=='blij': L.rect(p[0]-1,p[1]-2,2,1,INK); L.px(p[0]-2,p[1]-1,INK); L.px(p[0]+1,p[1]-1,INK)
        elif kind=='groot': L.rect(p[0]-2,p[1]-4,4,5,WHITE); L.rect(p[0]-1,p[1]-3,2,4,INK); L.px(p[0]-1,p[1]-3,WHITE)
    ek={'gewoon':('open','open'),'blij':('blij','blij'),'verbaasd':('groot','groot'),'knipoog':('open','blij'),'slaperig':('dicht','dicht'),'boos':('open','open'),'verdrietig':('open','open')}[ex]
    eye(e,ek[0]); eye(e2,ek[1])
    if look.get('glasses'):
        for p in (e,e2): L.rect(p[0]-3,p[1]-4,6,1,INK); L.rect(p[0]-3,p[1]+1,6,1,INK); L.rect(p[0]-3,p[1]-4,1,6,INK); L.rect(p[0]+2,p[1]-4,1,6,INK)
        L.line((e[0]+3,e[1]-2),(e2[0]-3,e2[1]-2),INK)
    bc=shade(look.get('haircol',sk),0.3)
    for i,p in enumerate((e,e2)):
        if ex=='boos': (L.px(p[0]-2,p[1]-6,bc),L.rect(p[0]-1,p[1]-5,2,1,bc),L.px(p[0]+1,p[1]-4,bc)) if i==0 else (L.px(p[0]+1,p[1]-6,bc),L.rect(p[0]-1,p[1]-5,2,1,bc),L.px(p[0]-2,p[1]-4,bc))
        elif ex=='verdrietig': (L.px(p[0]+1,p[1]-6,bc),L.rect(p[0]-1,p[1]-5,2,1,bc),L.px(p[0]-2,p[1]-4,bc)) if i==0 else (L.px(p[0]-2,p[1]-6,bc),L.rect(p[0]-1,p[1]-5,2,1,bc),L.px(p[0]+1,p[1]-4,bc))
        elif ex=='verbaasd': L.rect(p[0]-2,p[1]-7,4,1,bc)
        else: L.rect(p[0]-2,p[1]-5,4,1,bc)
    n=FP(-0.5,h0+hd*0.4); L.rect(n[0],n[1]-1,1,2,shade(sk,0.22))
    m=FP(-0.5,h0+hd*0.24); mc=shade(sk,0.5)
    if ex in ('blij','knipoog'): L.rect(m[0]-2,m[1]-1,5,2,hx('#7A2A3A')); L.rect(m[0]-1,m[1]-1,3,1,WHITE)
    elif ex=='verbaasd': L.rect(m[0]-1,m[1]-2,2,3,hx('#7A2A3A'))
    elif ex=='verdrietig': L.px(m[0]-2,m[1],mc); L.rect(m[0]-1,m[1]-1,3,1,mc); L.px(m[0]+2,m[1],mc)
    elif ex=='boos': L.rect(m[0]-2,m[1],5,1,mc)
    elif ex=='slaperig': L.rect(m[0],m[1],2,1,mc)
    else: L.px(m[0]-2,m[1]-1,mc); L.rect(m[0]-1,m[1],3,1,mc); L.px(m[0]+2,m[1]-1,mc)
    if look.get('blush',True) and ex!='boos':
        for p in (e,e2): L.rect(p[0]-3,p[1]+2,2,1,mix(sk,hx('#F07A7A'),0.45))
    if look.get('beard') and not flat:
        cb(-hw,hw,hy,hy+0.6,h0,h0+hd*0.2,hc)
    finish(cv,L,V,'av')

def side_face(L,o,look,sk,hc,ex,hy,hw,h0,hd,k):
    """The face in profile, facing left: one eye just behind the front of the head,
    the mouth at the front edge, the cheek behind the eye."""
    e=flat_point(o,-(hy-2),hw,h0+hd*0.55,k)
    kind={'gewoon':'open','blij':'blij','verbaasd':'groot','knipoog':'open','slaperig':'dicht','boos':'open','verdrietig':'open'}[ex]
    if kind=='open': L.rect(e[0]-2,e[1]-3,4,4,WHITE); L.rect(e[0]-2,e[1]-2,2,3,INK); L.px(e[0]-2,e[1]-2,WHITE)
    elif kind=='dicht': L.rect(e[0]-2,e[1]-1,4,1,INK)
    elif kind=='blij': L.rect(e[0]-1,e[1]-2,2,1,INK); L.px(e[0]-2,e[1]-1,INK); L.px(e[0]+1,e[1]-1,INK)
    elif kind=='groot': L.rect(e[0]-2,e[1]-4,4,5,WHITE); L.rect(e[0]-2,e[1]-3,2,4,INK); L.px(e[0]-2,e[1]-3,WHITE)
    if look.get('glasses'):
        L.rect(e[0]-3,e[1]-4,6,1,INK); L.rect(e[0]-3,e[1]+1,6,1,INK); L.rect(e[0]-3,e[1]-4,1,6,INK); L.rect(e[0]+2,e[1]-4,1,6,INK)
        L.line((e[0]+3,e[1]-3),(e[0]+7,e[1]-3),INK)
    bc=shade(hc,0.3)
    if ex=='boos': L.rect(e[0]-2,e[1]-5,2,1,bc); L.rect(e[0],e[1]-6,2,1,bc)
    elif ex=='verdrietig': L.rect(e[0]-2,e[1]-6,2,1,bc); L.rect(e[0],e[1]-5,2,1,bc)
    elif ex=='verbaasd': L.rect(e[0]-2,e[1]-7,4,1,bc)
    else: L.rect(e[0]-2,e[1]-5,4,1,bc)
    m=flat_point(o,-(hy-1),hw,h0+hd*0.24,k); mc=shade(sk,0.5); mo=hx('#7A2A3A')
    if ex in ('blij','knipoog'): L.rect(m[0]-1,m[1]-1,3,2,mo); L.rect(m[0]-1,m[1]-1,2,1,WHITE)
    elif ex=='verbaasd': L.rect(m[0]-1,m[1]-2,2,3,mo)
    elif ex=='verdrietig': L.px(m[0]-1,m[1]-1,mc); L.rect(m[0],m[1],2,1,mc)
    elif ex=='boos': L.rect(m[0]-1,m[1],3,1,mc)
    elif ex=='slaperig': L.px(m[0],m[1],mc)
    else: L.px(m[0]-1,m[1],mc); L.px(m[0],m[1],mc); L.px(m[0]+1,m[1]-1,mc)
    if look.get('blush',True) and ex!='boos': L.rect(e[0]+2,e[1]+2,2,1,mix(sk,hx('#F07A7A'),0.45))

def lineup(V,looks,path,scale=4,step=52,h=118,pad=30,bg=None,mirror=()):
    W=pad*2+step*(len(looks)-1); cv=Canvas(W,h,bg or V.get('bg'))
    for i,lk in enumerate(looks):
        if i in mirror:
            tmp=Canvas(step+20,h,(0,0,0)); tmp.im=Image.new('RGBA',(step+20,h),(0,0,0,0)); tmp.p=tmp.im.load()
            figure(tmp,(step+20)//2,h-12,V,lk); fl=ImageOps.mirror(tmp.im); cv.im.alpha_composite(fl,(pad+i*step-(step+20)//2,0)); cv.p=cv.im.load()
        else: figure(cv,pad+i*step,h-12,V,lk)
    cv.save(path,scale); return cv.w*scale,cv.h*scale

# ---------------- extra objects (same furniture language as 'Veel detail') ----------------
def armchair(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); f=V['fabric2']; w=V['wood']
    legs(L,o,[(x+0.14,y+0.18),(x+0.78,y+0.18),(x+0.14,y+0.8),(x+0.78,y+0.8)],0.08,4,w,V)
    cube(L,o,x+0.1,x+0.9,y+0.12,y+0.92,4,12,shade(f,0.08),V)
    cube(L,o,x+0.1,x+0.9,y+0.12,y+0.34,12,32,shade(f,0.12),V)
    cube(L,o,x+0.26,x+0.74,y+0.34,y+0.9,12,16,f,V)
    for ax in (x+0.1,x+0.74): cube(L,o,ax,ax+0.16,y+0.12,y+0.92,12,21,shade(f,0.05),V)
    cube(L,o,x+0.1,x+0.9,y+0.91,y+0.93,7,9,V['accent'],V)
    finish(cv,L,V)

def coffee_table(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']
    legs(L,o,[(x+0.12,y+0.15),(x+1.78,y+0.15),(x+0.12,y+0.75),(x+1.78,y+0.75)],0.1,10,shade(w,0.05),V)
    cube(L,o,x+0.12,x+1.88,y+0.15,y+0.85,4,6,shade(w,0.1),V)
    cube(L,o,x+0.06,x+1.94,y+0.08,y+0.92,10,14,w,V)
    cube(L,o,x+0.3,x+0.8,y+0.3,y+0.7,6,8,V['books'][1],V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+1.2,x+1.6,y+0.3,y+0.65,14,16,V['books'][0],V); cube(I,o,x+0.4,x+0.56,y+0.4,y+0.56,14,19,V['accent'],V)
    finish(cv,I,V)

def bed(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']; f=V['fabric']
    legs(L,o,[(x+0.06,y+0.06),(x+1.36,y+0.06),(x+0.06,y+2.36),(x+1.36,y+2.36)],0.1,6,w,V)
    cube(L,o,x+0.04,x+1.46,y+0.04,y+0.14,0,34,w,V)                       # headboard
    cube(L,o,x+0.06,x+1.44,y+0.14,y+2.44,6,12,shade(w,0.1),V)
    cube(L,o,x+0.1,x+1.4,y+0.16,y+2.4,12,17,WHITE,V)                     # mattress
    for px0 in (x+0.18,x+0.78): cube(L,o,px0,px0+0.54,y+0.2,y+0.6,17,22,hx('#F6F2EA'),V)
    cube(L,o,x+0.08,x+1.42,y+0.75,y+2.42,14,20,f,V)                      # duvet
    cube(L,o,x+0.08,x+1.42,y+0.75,y+0.9,20,21,light(f,0.25),V)
    cube(L,o,x+0.04,x+1.46,y+2.36,y+2.46,0,18,w,V)                       # footboard
    finish(cv,L,V)

def nightstand(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']
    cube(L,o,x+0.18,x+0.82,y+0.2,y+0.8,0,18,w,V)
    cube(L,o,x+0.22,x+0.78,y+0.8,y+0.82,9,16,shade(w,0.08),V); cube(L,o,x+0.44,x+0.56,y+0.82,y+0.84,12,13,V['gold'],V)
    cube(L,o,x+0.22,x+0.78,y+0.8,y+0.82,2,8,shade(w,0.08),V); cube(L,o,x+0.44,x+0.56,y+0.82,y+0.84,4,5,V['gold'],V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.42,x+0.58,y+0.42,y+0.58,18,20,V['metal'],V); cube(I,o,x+0.47,x+0.53,y+0.47,y+0.53,20,28,V['metal'],V)
    cube(I,o,x+0.34,x+0.66,y+0.34,y+0.66,28,36,V['shade'],V)
    finish(cv,I,V)

def dresser(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']
    legs(L,o,[(x+0.1,y+0.2),(x+1.82,y+0.2),(x+0.1,y+0.72),(x+1.82,y+0.72)],0.08,4,shade(w,0.1),V)
    cube(L,o,x+0.06,x+1.94,y+0.12,y+0.8,4,26,w,V)
    for i in range(3):
        a=x+0.12+i*0.6
        cube(L,o,a,a+0.56,y+0.8,y+0.82,7,23,shade(w,0.08),V); cube(L,o,a+0.22,a+0.34,y+0.82,y+0.85,15,17,V['gold'],V)
    cube(L,o,x+0.04,x+1.96,y+0.1,y+0.82,26,28,shade(w,0.05),V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.3,x+0.5,y+0.35,y+0.55,28,40,V['accent'],V); cube(I,o,x+0.35,x+0.45,y+0.4,y+0.5,40,44,V['accent'],V)
    cube(I,o,x+1.2,x+1.7,y+0.2,y+0.32,28,48,V['pframe'],V); cube(I,o,x+1.26,x+1.64,y+0.32,y+0.33,31,45,hx('#8ED0F5'),V)
    finish(cv,I,V)

def desk(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']; m=V['metal']
    cube(L,o,x+0.06,x+0.5,y+0.12,y+0.88,0,22,w,V)                        # drawer block
    for hh in (3,10,16): cube(L,o,x+0.1,x+0.46,y+0.88,y+0.9,hh,hh+5,shade(w,0.08),V); cube(L,o,x+0.24,x+0.32,y+0.9,y+0.92,hh+2,hh+3,V['gold'],V)
    legs(L,o,[(x+1.84,y+0.15),(x+1.84,y+0.78)],0.08,22,m,V)
    cube(L,o,x+0.04,x+1.96,y+0.08,y+0.92,22,25,w,V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.9,x+1.2,y+0.25,y+0.45,25,26,m,V); cube(I,o,x+1.0,x+1.1,y+0.3,y+0.4,26,32,m,V)
    cube(I,o,x+0.6,x+1.5,y+0.26,y+0.34,32,50,m,V); cube(I,o,x+0.64,x+1.46,y+0.34,y+0.35,34,48,hx('#5AB0F0'),V)
    cube(I,o,x+0.7,x+1.3,y+0.55,y+0.75,25,26,hx('#E8E4DA'),V); cube(I,o,x+1.45,x+1.6,y+0.6,y+0.72,25,26,hx('#E8E4DA'),V)
    cube(I,o,x+1.7,x+1.84,y+0.3,y+0.44,25,31,V['accent'],V)
    finish(cv,I,V)

def kitchen(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); c=V['cabinet']; top=V['counter']
    cube(L,o,x+0.04,x+1.96,y+0.08,y+0.88,0,3,shade(c,0.3),V)
    cube(L,o,x+0.04,x+1.96,y+0.06,y+0.86,3,26,c,V)
    for i in range(3):
        a=x+0.1+i*0.62; cube(L,o,a,a+0.56,y+0.86,y+0.88,5,23,shade(c,0.06),V); cube(L,o,a+0.44,a+0.5,y+0.88,y+0.9,15,21,V['metal'],V)
    cube(L,o,x+0.02,x+1.98,y+0.04,y+0.9,26,29,top,V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.25,x+0.8,y+0.25,y+0.7,28,29,shade(top,0.3),V)                                  # sink
    cube(I,o,x+0.45,x+0.55,y+0.12,y+0.2,29,38,V['metal'],V); cube(I,o,x+0.47,x+0.53,y+0.2,y+0.34,36,38,V['metal'],V)
    cube(I,o,x+1.1,x+1.85,y+0.2,y+0.8,29,30,hx('#3A3550'),V)
    for (a,b) in ((1.18,0.28),(1.5,0.28),(1.18,0.55),(1.5,0.55)): cube(I,o,x+a,x+a+0.25,y+b,y+b+0.2,30,30.5,hx('#5A5470'),V)
    cube(I,o,x+1.5,x+1.76,y+0.55,y+0.76,30,36,V['fabric'],V); cube(I,o,x+1.76,x+1.9,y+0.62,y+0.68,34,35,V['metal'],V)
    finish(cv,I,V)

def fridge(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); c=hx('#F4F2EE')
    cube(L,o,x+0.12,x+0.88,y+0.12,y+0.86,0,64,c,V)
    cube(L,o,x+0.14,x+0.86,y+0.86,y+0.88,2,38,shade(c,0.05),V); cube(L,o,x+0.14,x+0.86,y+0.86,y+0.88,40,62,shade(c,0.05),V)
    cube(L,o,x+0.74,x+0.8,y+0.88,y+0.91,24,36,V['metal'],V); cube(L,o,x+0.74,x+0.8,y+0.88,y+0.91,42,52,V['metal'],V)
    for (a,h,cc) in ((0.25,50,V['accent']),(0.45,54,V['fabric']),(0.3,28,V['books'][2])): cube(L,o,x+a,x+a+0.1,y+0.88,y+0.9,h,h+4,cc,V)
    finish(cv,L,V)

def tv_stand(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']; m=V['metal']
    legs(L,o,[(x+0.1,y+0.25),(x+1.82,y+0.25),(x+0.1,y+0.7),(x+1.82,y+0.7)],0.08,4,shade(w,0.1),V)
    cube(L,o,x+0.06,x+1.94,y+0.2,y+0.8,4,16,w,V)
    cube(L,o,x+0.12,x+0.94,y+0.8,y+0.82,6,14,shade(w,0.12),V); cube(L,o,x+1.06,x+1.88,y+0.8,y+0.82,6,14,shade(w,0.08),V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.8,x+1.2,y+0.35,y+0.55,16,17,m,V); cube(I,o,x+0.95,x+1.05,y+0.42,y+0.5,17,21,m,V)
    cube(I,o,x+0.25,x+1.75,y+0.4,y+0.48,21,46,m,V); cube(I,o,x+0.29,x+1.71,y+0.48,y+0.49,23,44,hx('#2E3A5A'),V)
    cube(I,o,x+0.35,x+0.7,y+0.48,y+0.495,36,42,hx('#4A6A9A'),V)
    finish(cv,I,V)

def coat_rack(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']
    cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,0,3,w,V); cube(L,o,x+0.46,x+0.54,y+0.46,y+0.54,3,62,w,V)
    cube(L,o,x+0.2,x+0.8,y+0.46,y+0.54,56,58,w,V); cube(L,o,x+0.46,x+0.54,y+0.2,y+0.8,56,58,w,V)
    cube(L,o,x+0.54,x+0.72,y+0.4,y+0.62,30,56,V['fabric'],V)
    cube(L,o,x+0.3,x+0.5,y+0.54,y+0.72,40,54,V['accent'],V)
    cube(L,o,x+0.36,x+0.64,y+0.36,y+0.64,62,66,V['books'][3],V); cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,62,63,V['books'][3],V)
    finish(cv,L,V)

def bin_(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); c=V['accent']
    cube(L,o,x+0.32,x+0.68,y+0.32,y+0.68,0,16,c,V); cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,16,18,shade(c,0.1),V)
    cube(L,o,x+0.44,x+0.56,y+0.46,y+0.54,18,20,shade(c,0.2),V)
    finish(cv,L,V)

def stool(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); m=V['metal']
    cube(L,o,x+0.3,x+0.7,y+0.3,y+0.7,0,2,m,V); cube(L,o,x+0.46,x+0.54,y+0.46,y+0.54,2,26,m,V)
    cube(L,o,x+0.36,x+0.64,y+0.36,y+0.64,10,11,m,V)
    cube(L,o,x+0.26,x+0.74,y+0.26,y+0.74,26,30,V['fabric'],V)
    finish(cv,L,V)

def bathtub(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); c=hx('#F4F2EE')
    legs(L,o,[(x+0.12,y+0.18),(x+1.78,y+0.18),(x+0.12,y+0.72),(x+1.78,y+0.72)],0.1,4,V['gold'],V)
    cube(L,o,x+0.06,x+1.94,y+0.1,y+0.88,4,20,c,V)
    cube(L,o,x+0.14,x+1.86,y+0.18,y+0.8,19,20,hx('#8ED0F5'),V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+1.76,x+1.84,y+0.45,y+0.53,20,30,V['gold'],V); cube(I,o,x+1.62,x+1.84,y+0.45,y+0.53,28,30,V['gold'],V)
    cube(I,o,x+0.4,x+0.6,y+0.4,y+0.56,20,24,hx('#FFD84A'),V); cube(I,o,x+0.55,x+0.63,y+0.44,y+0.52,22,23,hx('#F08A2A'),V)
    finish(cv,I,V)

def aquarium(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']; m=V['metal']
    cube(L,o,x+0.08,x+1.92,y+0.2,y+0.8,0,18,w,V)
    cube(L,o,x+0.14,x+0.96,y+0.8,y+0.82,2,16,shade(w,0.08),V); cube(L,o,x+1.04,x+1.86,y+0.8,y+0.82,2,16,shade(w,0.08),V)
    G=lambda u,v,U,Vv,px,py: None
    cube(L,o,x+0.08,x+1.92,y+0.2,y+0.8,18,20,m,V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    water=hx('#6AC8E8')
    cube(I,o,x+0.12,x+1.88,y+0.24,y+0.76,20,44,water,V)
    cube(I,o,x+0.12,x+1.88,y+0.24,y+0.76,20,23,hx('#E8D8A8'),V)
    # fish and weed are drawn on the front glass so they read as inside
    f1=P(o,x+0.7,y+0.76,34); I.rect(f1[0],f1[1],4,2,hx('#F08A2A')); I.px(f1[0]-1,f1[1]-1,hx('#F08A2A')); I.px(f1[0]-1,f1[1]+2,hx('#F08A2A')); I.px(f1[0]+3,f1[1],INK)
    f2=P(o,x+1.4,y+0.76,29); I.rect(f2[0],f2[1],3,2,hx('#FFD84A')); I.px(f2[0]+3,f2[1],hx('#FFD84A'))
    for wx in (0.35,1.65):
        p=P(o,x+wx,y+0.76,23); I.rect(p[0],p[1]-10,1,10,hx('#3FA85A')); I.rect(p[0]+1,p[1]-6,1,6,hx('#2E8A4A'))
    cube(I,o,x+0.1,x+1.9,y+0.22,y+0.78,44,47,m,V)
    finish(cv,I,V)

def piano(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); c=hx('#2E2A3A')
    cube(L,o,x+0.06,x+1.94,y+0.1,y+0.5,0,44,c,V)
    cube(L,o,x+0.14,x+0.24,y+0.5,y+0.86,0,22,c,V); cube(L,o,x+1.76,x+1.86,y+0.5,y+0.86,0,22,c,V)
    cube(L,o,x+0.1,x+1.9,y+0.5,y+0.78,22,25,c,V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.24,x+1.76,y+0.52,y+0.74,25,26,WHITE,V)
    for i in range(13):
        if i%7 in (2,6): continue
        a=x+0.3+i*0.11; cube(I,o,a,a+0.05,y+0.52,y+0.62,26,27,INK,V)
    cube(I,o,x+0.7,x+1.3,y+0.5,y+0.52,30,40,hx('#F6F2EA'),V)
    cube(I,o,x+1.5,x+1.62,y+0.22,y+0.34,44,52,V['accent'],V)
    finish(cv,I,V)

def record_player(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']
    legs(L,o,[(x+0.15,y+0.15),(x+0.77,y+0.15),(x+0.15,y+0.77),(x+0.77,y+0.77)],0.08,16,w,V)
    cube(L,o,x+0.12,x+0.88,y+0.12,y+0.88,16,22,w,V)
    for i,cc in enumerate(V['books'][:4]): cube(L,o,x+0.2+i*0.06,x+0.24+i*0.06,y+0.2,y+0.8,4,15,cc,V)
    cube(L,o,x+0.12,x+0.88,y+0.12,y+0.88,2,4,shade(w,0.1),V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.18,x+0.82,y+0.18,y+0.82,22,26,hx('#3A3550'),V)
    cube(I,o,x+0.24,x+0.66,y+0.24,y+0.66,26,27,INK,V); cube(I,o,x+0.4,x+0.5,y+0.4,y+0.5,27,27.5,V['accent'],V)
    cube(I,o,x+0.7,x+0.76,y+0.3,y+0.6,27,29,V['metal'],V)
    finish(cv,I,V)

def arcade(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); c=V['fabric2']
    cube(L,o,x+0.14,x+0.86,y+0.14,y+0.8,0,62,c,V)
    cube(L,o,x+0.16,x+0.84,y+0.8,y+0.82,4,30,shade(c,0.08),V)
    cube(L,o,x+0.14,x+0.86,y+0.6,y+0.95,30,36,shade(c,0.15),V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.2,x+0.8,y+0.8,y+0.82,40,58,hx('#2E2A3A'),V)
    cube(I,o,x+0.25,x+0.75,y+0.82,y+0.83,42,56,hx('#3A8AE0'),V)
    p=P(o,x+0.45,y+0.83,50); I.rect(p[0],p[1],3,3,hx('#FFD84A')); p=P(o,x+0.62,y+0.83,46); I.rect(p[0],p[1],4,2,hx('#F07A9A'))
    cube(I,o,x+0.3,x+0.38,y+0.72,y+0.8,36,41,INK,V); cube(I,o,x+0.28,x+0.4,y+0.7,y+0.82,41,43,V['accent'],V)
    cube(I,o,x+0.55,x+0.63,y+0.76,y+0.84,36,37.5,V['fabric'],V); cube(I,o,x+0.68,x+0.76,y+0.76,y+0.84,36,37.5,V['books'][1],V)
    cube(I,o,x+0.14,x+0.86,y+0.14,y+0.86,62,64,V['accent'],V)
    finish(cv,I,V)

def table_lamp_side(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); w=V['wood']
    cube(L,o,x+0.25,x+0.75,y+0.25,y+0.75,0,20,w,V); cube(L,o,x+0.22,x+0.78,y+0.22,y+0.78,20,22,shade(w,0.05),V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.42,x+0.58,y+0.42,y+0.58,22,24,V['accent'],V); cube(I,o,x+0.47,x+0.53,y+0.47,y+0.53,24,32,V['accent'],V)
    cube(I,o,x+0.34,x+0.66,y+0.34,y+0.66,32,40,V['shade'],V)
    finish(cv,I,V)

def cafe_table(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); m=V['metal']
    cube(L,o,x+0.32,x+0.68,y+0.32,y+0.68,0,2,m,V); cube(L,o,x+0.46,x+0.54,y+0.46,y+0.54,2,22,m,V)
    cube(L,o,x+0.12,x+0.88,y+0.12,y+0.88,22,25,V.get('tabletop',hx('#F4F2EE')),V)
    finish(cv,L,V); I=Layer(cv.w,cv.h)
    cube(I,o,x+0.3,x+0.46,y+0.5,y+0.66,25,30,WHITE,V); cube(I,o,x+0.33,x+0.43,y+0.53,y+0.63,30,30.5,hx('#6A3A20'),V)
    cube(I,o,x+0.55,x+0.78,y+0.3,y+0.5,25,26,WHITE,V); cube(I,o,x+0.6,x+0.72,y+0.34,y+0.46,26,28,hx('#E8A050'),V)
    finish(cv,I,V)

def radiator(cv,o,x,y,V):
    L=Layer(cv.w,cv.h); c=hx('#F4F2EE')
    for i in range(7): a=x+0.15+i*0.2; cube(L,o,a,a+0.14,y+0.05,y+0.2,4,26,c,V)
    cube(L,o,x+0.15,x+1.49,y+0.08,y+0.17,4,6,shade(c,0.1),V)
    finish(cv,L,V)

def plant_big(cv,o,x,y,V): plant(cv,o,x,y,V,1.25,'bush')
def plant_cactus(cv,o,x,y,V): plant(cv,o,x,y,V,1.0,'cactus')
def plant_palm(cv,o,x,y,V): plant(cv,o,x,y,V,1.2,'palm')

def cell(V,fn,w,d,path,scale=3,W=None,H=None,floor=True):
    W=W or int(64*max(w,d)+90); H=H or 150
    cv=Canvas(W,H,V.get('cellbg',hx('#FFF9EE')))
    o=(W//2-(w-d)*16, H-16-(w+d)*16)
    if floor:
        Fl=Layer(W,H)
        for i in range(int(math.ceil(w))):
            for j in range(int(math.ceil(d))):
                a=P(o,i,j); Fl.poly([a,P(o,i+1,j),P(o,i+1,j+1),P(o,i,j+1)],V['floor'][(i+j)%2])
        cv.put(Fl)
    fn(cv,o,0,0,V); cv.save(path,scale); return W*scale,H*scale
