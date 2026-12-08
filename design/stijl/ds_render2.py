import json
from ds_render import V, C, H, CAST, look, fig2, room, window, picture, rug, Canvas, P
from ds_obj2 import *
V=dict(V); V.update({k:C[k] for k in ('roze','hemel','geel','violet','groen','terra')})
GRAS=dict(V,floor=(H('#9AD07A'),H('#8CC46C')),cellbg=H('#F3F8E8'))
cat=[('wc',toilet,1,1,V),('wastafel',sink,1,1,V),('douche',shower,1,1,V),('fornuis',stove,1,1,V),('hoge kast',tall_cabinet,1,1,V),
     ('archiefkast',filing,1,1,V),('waterkoeler',water_cooler,1,1,V),('printer',printer,1,1,V),('whiteboard',whiteboard,2,1,V),
     ('bar',bar,2,1,V),('koffiemachine',coffee_machine,1,1,V),('jukebox',jukebox,1,1,V),('dj-tafel',dj_table,2,1,V),('speaker',speaker,1,1,V),
     ('parkbank',park_bench,2,1,GRAS),('lantaarn',street_lamp,1,1,GRAS),('boom',tree,1,1,GRAS),('struik',bush,1,1,GRAS),('hek',fence,2,1,GRAS),
     ('fontein',fountain,2,2,GRAS),('picknicktafel',picnic,2,2,GRAS),('parasol',parasol,1,1,GRAS),
     ('schildersezel',easel,1,1,V),('wereldbol',globe,1,1,V),('dozen',boxes,1,1,V),('kerstboom',xmas_tree,1,1,V)]
items=[]
for i,(n,f,w,d,VV) in enumerate(cat):
    fn=f'ds/obj2-{i:02d}.png'; cell(VV,f,w,d,fn,W=200,H=168); items.append((n,fn,w,d))
json.dump(items,open('ds/meta2.json','w'),ensure_ascii=False)
# buitenplein: grass, no walls
W,Hh=360,272; cv=Canvas(W,Hh,H('#F3F8E8')); o=(170,92)
from eng import Layer
Fl=Layer(W,Hh)
for i in range(5):
    for j in range(5):
        a=P(o,i,j); path=(i==2 or j==2)
        Fl.poly([a,P(o,i+1,j),P(o,i+1,j+1),P(o,i,j+1)],(H('#E8D8B0') if (i+j)%2 else H('#E0CFA4')) if path else GRAS['floor'][(i+j)%2])
A=P(o,0,5); B=P(o,5,5); Cc=P(o,5,0)
from eng import shade as sh
Fl.poly([A,B,(B[0],B[1]+8),(A[0],A[1]+8)],sh(H('#9AD07A'),0.3)); Fl.poly([B,Cc,(Cc[0],Cc[1]+8),(B[0],B[1]+8)],sh(H('#9AD07A'),0.45))
cv.put(Fl)
objs=[(tree,0.1,0.1),(tree,3.4,0.0),(fence,0.0,3.9),(bush,1.0,0.1),(street_lamp,1.9,1.0),(fountain,3.0,3.0),(park_bench,0.2,1.3),(picnic,3.1,1.0),(bush,0.1,3.0)]
L=[(x+y+0.01*i,(lambda f=f,x=x,y=y:f(cv,o,x,y,GRAS))) for i,(f,x,y) in enumerate(objs)]
for (x,y,lk) in [(2.5,2.4,dict(CAST[1],expr='blij')),(1.2,2.6,dict(CAST[3],step=1)),(2.5,4.3,dict(CAST[2],expr='knipoog'))]:
    p=P(o,x,y); L.append((x+y+0.4,(lambda p=p,lk=lk:fig2(cv,p[0],p[1],GRAS,lk))))
for _,f in sorted(L,key=lambda t:t[0]): f()
cv.save('ds/buiten.png',3)
print('ok')
