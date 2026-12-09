"""Schrijft uit/index.html: de vergelijkingspagina van de tien vormen."""
import json, os, html
D = os.path.dirname(os.path.abspath(__file__))
m = json.load(open(os.path.join(D, 'uit', 'vormen.json')))
kaarten = []
for i, v in enumerate(m):
    nr = 'Nu' if v['key'] == 'nu' else str(i)
    kaarten.append(f'''<article class="kaart{' ref' if v['key']=='nu' else ''}" id="{v['key']}">
  <header><span class="nr">{nr}</span><h2>{html.escape(v['naam'])}</h2></header>
  <p>{html.escape(v['uitleg'])}</p>
  <div class="vel rij"><img src="{v['key']}-richtingen.png" alt="{html.escape(v['naam'])} van vijf kanten" loading="lazy"></div>
  <div class="onder">
    <div class="vel kamer"><img src="{v['key']}-kamer.png" alt="{html.escape(v['naam'])} naast een stoel en een fauteuil" loading="lazy"></div>
    {'' if v['key']=='nu' else f"""<div class="mening" data-k="{v['key']}" data-n="{nr}. {html.escape(v['naam'])}">
      <div class="knoppen"><button data-s="ja">Mooi</button><button data-s="misschien">Misschien</button><button data-s="nee">Nee</button></div>
      <textarea rows="3" placeholder="Wat vind je ervan? (mag leeg)"></textarea>
    </div>"""}
  </div>
</article>''')
tpl = open(os.path.join(D, 'pagina.html')).read()
open(os.path.join(D, 'uit', 'index.html'), 'w').write(tpl.replace('<!--KAARTEN-->', '\n'.join(kaarten)))
print('ok')
