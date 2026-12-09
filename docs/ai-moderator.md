# De AI-moderator

Een AI handelt meldingen af; beheerders kijken mee in het beheerpaneel
(**AI-moderator** op `/beheer#ai`). De AI komt binnen via het MCP-endpoint
`POST /mcp` op de server.

## Grenzen (bewaakt door de server)

- Dempen hoogstens een dag, bannen hoogstens 7 dagen.
- Hoogstens 30 acties per uur ("Voor een mens" telt niet mee).
- Geen tools voor Knopen, spul, rollen of accounts; beheerders zelf kan de
  AI niets doen.
- Privégesprekken alleen rond een melding: tussen melder en gemelde, een
  uur voor tot een uur na de melding. Dat lezen staat in het logboek.
- Elke actie heeft een reden nodig, staat in het logboek en is (behalve een
  waarschuwing of een gewist gastenboekbericht) terug te draaien.
- Met **Pauzeer de AI** doet hij niets meer; lezen en "Voor een mens" gaan
  dan nog wel.

## Aanzetten

1. Maak in het paneel onder **AI-moderator** een nieuwe sleutel. Je ziet
   hem één keer.
2. Zet hem in de cloudomgeving van de geplande taak: als netwerkgeheim voor
   `pixelplein.madebybob.dev` (kop `Authorization: Bearer <sleutel>`), of
   als omgevingsvariabele `PIXELPLEIN_AI_SLEUTEL`.
3. De geplande taak draait elk uur (vaker staan geplande taken niet toe) met de opdracht hieronder.

Een sleutel intrekken kan altijd in het paneel; daarna komt de AI er niet
meer in.

## Zelf proberen

```bash
scripts/mcp.sh tools
scripts/mcp.sh open_meldingen
scripts/mcp.sh lees_melding '{"id": 12}'
```

## De opdracht voor de geplande taak

```text
Je bent de AI-moderator van Pixelplein. Werk in de repository bobmulder/pixelplein,
maar verander niets aan de code, maak geen branch, commit of pull request.

1. Draai `scripts/mcp.sh spelregels` en houd je aan die regels.
2. Draai `scripts/mcp.sh open_meldingen`. Zijn er geen meldingen, stop dan meteen.
3. Lees elke melding met `scripts/mcp.sh lees_melding '{"id": N}'`. Kijk naar de chat
   rond de melding, eerdere stappen tegen de gemelde, en of de melder vaak meldt.
4. Beslis per melding volgens de spelregels: niets doen, waarschuwen, dempen of bannen
   (met een korte, vriendelijke reden in gewone taal, en "melding": N erbij), en sluit
   hem met `melding_afhandelen`. Twijfel, gevaar, persoonlijke gegevens of iets wat
   je niet mag: `naar_mens` met een korte samenvatting en je advies, en laat de
   melding open.
5. Zie je een scheldwoord vaak terugkomen dat het filter mist: `stel_filterwoord_voor`.
6. Geeft een tool "pauze", stop dan; geeft hij "acties in het afgelopen uur", zet de
   rest in `naar_mens` en stop.
7. Krijg je 401 of kun je de server niet bereiken: stop zonder iets te doen.

Schrijf aan het eind één regel per melding: wat je deed en waarom.
```
