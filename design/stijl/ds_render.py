import os, json
from ds_eng import *
from ds_eng import figure as fig2
import blk2
blk2.figure=fig2
H=hx
PAL={ # naam: basiskleur. De drie tinten volgen uit de tintregel.
 'inkt':'#2B2340','room':'#F6EBD8','plint':'#6A5A7A','vloer-licht':'#C8D8E8','vloer-donker':'#B8CADC',
 'hout':'#B07A50','metaal':'#3A3550','goud':'#E0B040','wit':'#F6F2EA',
 'blauw':'#3A6AB0','terra':'#D85A40','oranje':'#F0A030','roze':'#FF6A8A','hemel':'#8ADCF0',
 'geel':'#FFD84A','violet':'#8A6AF0','groen':'#4AC07A','blad':'#3FA85A','denim':'#4A4A8A','kastgroen':'#7AA89A'}
C={k:H(v) for k,v in PAL.items()}
V=dict(lt=0.28,dk=0.34,ol='ink',detail=True,prop=dict(PROP),panes4=True,
  floor=(C['vloer-licht'],C['vloer-donker']),div=2,wall=C['room'],wallstyle='panels',plinth=C['plint'],
  fabric=C['blauw'],fabric2=C['terra'],wood=C['hout'],accent=C['oranje'],metal=C['metaal'],gold=C['goud'],
  pot=C['terra'],leaf=C['blad'],shade=H('#FFF4D0'),rug=(C['terra'],C['room']),rugpat='diamond',curtain=C['blauw'],
  books=[C['roze'],C['hemel'],C['geel'],C['violet'],C['groen']],pframe=H('#5A3E2B'),
  cabinet=C['kastgroen'],counter=C['wit'],bg=H('#FFF8EC'),cellbg=H('#FFF9EE'))
os.makedirs('ds',exist_ok=True)
sizes={}
def look(**k):
    d=dict(skin=SKIN[1],top=C['hemel'],bottom=C['denim'],hair='kort',haircol=H('#5A3A28'),sole=C['wit']); d.update(k); return d
CAST=[look(top=C['wit'],jacket=C['blauw'],collar=WHITE),
      look(skin=SKIN[3],top=C['roze'],hair='knot',haircol=H('#24202E'),sleeve=C['wit'],pocket=True,belt=True),
      look(skin=SKIN[0],top=C['geel'],bottom=C['violet'],hair='staart',haircol=H('#F0B840'),skirt=C['violet'],collar=WHITE),
      look(skin=SKIN[4],top=C['groen'],hat='pet',hatc=C['blauw'],stripe=WHITE,pocket=True),
      look(skin=SKIN[2],top=WHITE,hair='hoog',haircol=H('#7A2E22'),jacket=C['violet'],tie=C['terra'],collar=WHITE,glasses=True)]
# --- figuren
sizes['cast']=lineup(V,CAST,'ds/cast.png')
sizes['huid']=lineup(V,[look(skin=s,top=C['hemel']) for s in SKIN],'ds/huid.png')
hairs=[('kort','#5A3A28'),('pony','#24202E'),('zij','#C8553D'),('lang','#F0B840'),('knot','#3A2A20'),('staart','#B05A30'),('hoog','#24202E'),('afro','#2E2018'),('krul','#8A5A30')]
sizes['haar']=lineup(V,[look(hair=h,haircol=H(c),skin=SKIN[i%6],top=V['books'][i%5]) for i,(h,c) in enumerate(hairs)],'ds/haar.png',step=50,scale=3)
hats=[dict(hat='pet',hatc=C['blauw']),dict(hat='muts',hatc=C['roze']),dict(hat='rand',hatc=H('#EAD8A8'),band=C['terra']),dict(hat='hoge',hatc=H('#2E2A3A')),dict(hat='band',hatc=C['geel']),dict(hat='koptel',hatc=C['metaal'])]
sizes['hoed']=lineup(V,[look(top=V['books'][i%5],skin=SKIN[(i+2)%6],**h) for i,h in enumerate(hats)],'ds/hoed.png',h=128)
outfits=[dict(top=C['hemel']),dict(top=C['wit'],jacket=C['blauw'],collar=WHITE),dict(top=WHITE,jacket=H('#2E3A5A'),tie=C['terra'],collar=WHITE,bottom=H('#2E3A5A')),
         dict(top=C['geel'],skirt=C['violet'],bottom=C['violet']),dict(top=C['groen'],stripe=WHITE,pocket=True),dict(top=C['roze'],sleeve=C['wit'],belt=True),
         dict(top=C['terra'],short=True,buttons=WHITE),dict(top=C['violet'],scarf=C['geel'])]
sizes['kleding']=lineup(V,[look(skin=SKIN[i%6],hair=['kort','knot','zij','staart','pony','hoog','afro','lang'][i],haircol=H(['#5A3A28','#24202E','#C8553D','#F0B840','#3A2A20','#B05A30','#2E2018','#8A5A30'][i]),**o) for i,o in enumerate(outfits)],'ds/kleding.png',step=50,scale=3)
exprs=['gewoon','blij','verbaasd','knipoog','verdrietig','boos','slaperig']
sizes['gezicht']=lineup(V,[look(expr=e,skin=SKIN[[1,0,3,2,4,1,5][i]],top=V['books'][i%5]) for i,e in enumerate(exprs)],'ds/gezicht.png',scale=4,step=46)
base=CAST[1]
# acht kijkrichtingen, met de klok mee vanaf zuid (naar de kijker toe): Z, ZW, W, NW, N, NO, O, ZO
dirs=[dict(base,view='voor'),dict(base),dict(base,view='zij'),dict(base,back=True),
      dict(base,view='voor',back=True),dict(base,back=True),dict(base,view='zij'),dict(base)]
sizes['richting']=lineup(V,dirs,'ds/richting.png',mirror=(3,6,7),step=54,scale=3)
walk=[dict(base,step=1),dict(base,step=-1),dict(base,view='voor',step=1),dict(base,view='voor',step=-1),dict(base,view='zij',step=1),dict(base,view='zij',step=-1)]
sizes['lopen']=lineup(V,walk,'ds/lopen.png',step=54)
# --- spul
cat=[('bank',sofa,2,1),('fauteuil',armchair,1,1),('stoel',chair,1,1),('eettafel',table,2,2),('salontafel',coffee_table,2,1),
     ('boekenkast',shelf,2,1),('dressoir',dresser,2,1),('tv-meubel',tv_stand,2,1),('bed',bed,1.5,2.5),('nachtkastje',nightstand,1,1),
     ('bureau',desk,2,1),('keukenblok',kitchen,2,1),('koelkast',fridge,1,1),('barkruk',stool,1,1),('cafétafel',cafe_table,1,1),
     ('vloerlamp',lamp,1,1),('bijzettafel met lamp',table_lamp_side,1,1),('platenspeler',record_player,1,1),('piano',piano,2,1),('aquarium',aquarium,2,1),
     ('bad',bathtub,2,1),('kapstok',coat_rack,1,1),('prullenbak',bin_,1,1),('radiator',radiator,2,1),('arcadekast',arcade,1,1),
     ('plant',plant,1,1),('grote plant',plant_big,1,1),('cactus',plant_cactus,1,1),('palm',plant_palm,1,1)]
items=[]
for i,(n,f,w,d) in enumerate(cat):
    fn=f'ds/obj-{i:02d}.png'; sz=cell(V,f,w,d,fn,W=200,H=168); items.append((n,fn,w,d,sz))
json.dump(dict(sizes=sizes,items=[(n,fn,w,d) for n,fn,w,d,_ in items],pal=PAL),open('ds/meta.json','w'),ensure_ascii=False)
# --- tinten
tones={k:['#%02X%02X%02X'%t for t in blk2.tones(c,V)] for k,c in C.items()}
json.dump(tones,open('ds/tones.json','w'))
# --- kamers
def scene(V,path,wallkw,items,figs,rugxy=None):
    W,Hh=340,272; VV=dict(V); VV.update(wallkw); cv=Canvas(W,Hh,VV['bg']); o=(160,104)
    room(cv,o,VV); window(cv,o,VV); picture(cv,o,VV)
    if rugxy: rug(cv,o,*rugxy,VV)
    L=[(x+y+0.01*i,(lambda f=f,x=x,y=y:f(cv,o,x,y,VV))) for i,(f,x,y) in enumerate(items)]
    for (x,y,lk) in figs: p=P(o,x,y); L.append((x+y+0.4,(lambda p=p,lk=lk:fig2(cv,p[0],p[1],VV,lk))))
    for _,f in sorted(L,key=lambda t:t[0]): f()
    cv.save(path,3)
scene(V,'ds/kamer-woon.png',{},[(shelf,0.1,0),(sofa,2.15,0.05),(lamp,4.25,0.9),(plant_big,0.05,2.85),(coffee_table,1.6,1.9),(armchair,3.6,2.4),(radiator,0.0,1.2)] if False else
      [(shelf,0.1,0),(sofa,2.15,0.05),(lamp,4.25,0.9),(plant_big,0.05,2.85),(coffee_table,1.6,1.9),(armchair,3.7,2.5)],
      [(0.9,1.5,CAST[0]),(3.0,3.4,dict(CAST[2],expr='blij')),(4.4,1.6,dict(CAST[3],step=1))],rugxy=(1.2,1.5,2.4,1.6))
scene(V,'ds/kamer-slaap.png',dict(wall=H('#E8E0F4'),plinth=C['violet'],floor=(H('#E9CFA6'),H('#DDBF92')),floorstyle='planks',slab=H('#C9A77A'),wallstyle='twotone',wall2=H('#D8CCF0'),rail=C['wit'],curtain=C['roze'],fabric=C['violet']),
      [(bed,0.15,0.1),(nightstand,1.7,0.05),(dresser,2.6,0.05),(desk,3.0,2.1),(plant_cactus,4.2,0.9),(bin_,4.3,3.2)],
      [(1.0,3.2,dict(CAST[4],expr='slaperig')),(2.4,1.7,dict(CAST[1],expr='knipoog'))],rugxy=(1.6,1.4,1.4,1.2))
scene(V,'ds/kamer-cafe.png',dict(wall=H('#F4E6C8'),plinth=C['kastgroen'],floor=(C['wit'],H('#D8D0C4')),div=2,floorstyle='check',slab=H('#B8B0A4'),wallstyle='plain',curtain=None,blind=C['terra'],fabric=C['terra']),
      [(kitchen,0.1,0.0),(fridge,2.15,0.0),(record_player,3.2,0.05),(arcade,4.1,0.05),(cafe_table,1.4,2.0),(stool,0.9,2.1),(stool,2.4,2.2),(cafe_table,3.3,2.6),(stool,3.4,1.7),(plant_palm,0.1,3.0)],
      [(0.95,1.05,dict(CAST[0],expr='blij',hat=None)),(2.6,3.2,dict(CAST[2],expr='verbaasd')),(4.3,2.9,CAST[3])])
print('ok')
