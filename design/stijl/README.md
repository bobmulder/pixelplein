# Stijl "Grote koppen"

Scripts die de plaatjes van het design system maken: figuren, spul en voorbeeldkamers.

- `eng.py`: tekenlagen, isometrische projectie (`P`) en kleurhulpen (`light`, `shade`).
- `blk2.py`: het blok met drie tinten (`cube`), kamers, ramen en de basismeubels.
- `ds_eng.py`: figuren in de stijl "Grote koppen" en de catalogus van extra objecten.
- `ds_render.py`: het palet en alle vellen. Uitvoer gaat naar `ds/`.

Draaien vanuit deze map, met Pillow geïnstalleerd:

```
python3 ds_render.py
```

Ronde 2 (badkamer, keuken, kantoor, café, feest, buiten en decoratie):

```
python3 ds_render2.py
```

- `ds_obj2.py`: de 26 objecten van ronde 2.
- `ds_render2.py`: hun vellen en het buitenplein.

Logo (woordmerk, liggend, staand en app-icoon), uitvoer naar `logo/`:

```
python3 logo.py
```
