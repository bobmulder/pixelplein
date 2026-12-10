# Pixelplein — featurelijst

*Bijgewerkt 9 december 2026 · gecontroleerd tegen `main` op commit `19b5212`*

Wat je kunt testen, wat in aanbouw is en wat gewenst is, staat ook op de [overzichtspagina](https://claude.ai/artifact/C4a7VYvW59DFqw68AmPjum), die bij elke merge wordt bijgewerkt. Alle meubels, kleding en huisdieren met hun plaatjes, plus een bord voor nieuwe ontwerpen, staan in de [Pixelplein-catalogus](https://claude.ai/artifact/MRkzg6DUbBFQ6PJgaxiceV).

Dit is de lijst van wat Pixelplein kan en wat het nog niet kan. Het ontwerp en de mijlpalen M0 t/m M16 staan in [ONTWERP.md](ONTWERP.md); die zijn allemaal gebouwd. Deze lijst kijkt verder: wat ontbreekt er nog aan wat er staat, en welke nieuwe features passen bij het spel.

**Bijhouden:** werk deze lijst bij in dezelfde PR die een feature bouwt. Zet het vakje op ✅, noem de mijlpaal of PR en verplaats de regel zo nodig naar *Gebouwd*. Een nieuw idee komt onderaan de juiste groep in *Ideeën* met een maat en de afhankelijkheden. Nieuwe ideeën houden zich aan de originaliteitsregels uit ONTWERP.md 1.1: eigen namen, eigen beelden, geen termen of spul uit bestaande spellen.

| Teken | Betekenis |
|---|---|
| ✅ | Gebouwd en gemerged op `main` |
| 🟡 | Deels gebouwd, of gebouwd in een open PR |
| ⬜ | Nog niet gebouwd |

Maat van een idee: **S** is een middag, **M** is een mijlpaal van gewone grootte, **L** is groter dan één mijlpaal of raakt de hele stack.

---

## 1. Gebouwd

### Wereld en lopen

| | Feature | Waar |
|---|---|---|
| ✅ | Isometrisch rooster (2:1, tegel 64×32) met hoogteverschillen | M1, `crates/world` |
| ✅ | Klik op een tegel en de avatar zoekt zelf een route (A*, acht richtingen, geen hoeken afsnijden, één hoogtestap omhoog) | M1 |
| ✅ | Plekken uit een tekstraster, met controle op één deur en bereikbaarheid | M1 |
| ✅ | Server met 500 ms-tick per plek, één actor per actieve plek, lege plek stopt na een minuut | M3 |
| ✅ | Browserclient (Bevy naar WebAssembly) en native client, offline-modus zonder server | M4, M5 |
| ✅ | Camera slepen en zoomen, avatars bewegen vloeiend tussen tegels | M4, M5 |
| ✅ | Gelijke loopsnelheid in alle richtingen: een schuine stap is √2 keer zo lang over de vloer en duurt dus ook langer (0,7 s tegen 0,5 s recht). De server loopt in vijfden van een tick, de client tekent elke stap in dezelfde tijd. Was een bug: schuin liep 1,41 keer zo snel | `crates/world/src/room.rs`, `crates/client/src/avatar.rs` |
| ✅ | Verbindingsstatus en zelf opnieuw verbinden (1, 2, 4 … tot 10 s) | M5 |
| ✅ | Bediening op telefoon en tablet: tikken om te lopen en op knoppen, slepen om te schuiven, knijpen om te zoomen; het toetsenbord van de telefoon opent met een tik op de chatbalk, of in een open formulier (inloggen, Plattegrond, Vrienden, chat) met een tik in dat formulier. Op een smal scherm staan de status en de chatbalk onderin, past de plek op het scherm en passen de panelen; de chatbalk wijkt voor **Uiterlijk** en de rugzak | PR #35, `crates/client/src/touch.rs`, `toetsenbord.rs`, `mobiel.rs` |
| ✅ | **Scrollen in panelen op de telefoon**: een paneel dat niet op het scherm past (zoals de Markt), wordt zo hoog als er plek is (boven de werkbalk) en scrolt; met een vinger sleep je de inhoud omhoog en omlaag, en na loslaten glijdt hij even door. Een tik blijft een klik, slepen klikt niet. Ook de Vriendenlade en de rugzak scrollen met de vinger; het muiswiel scrolt elk scrollend vak. Op het tekenvel en het whiteboard blijft slepen tekenen | `crates/client/src/scrollen.rs` |
| ✅ | Geluid: tweeëntwintig korte synthgeluiden die in de code worden gemaakt (chat, roepen, fluisteren, deur, bel, bericht, kopen, spul neerzetten en oppakken, lamp, dobbelsteen, Kleurvlak, fout, en in het zwembad boing, plons, kaartje en applaus); knop met de luidspreker rechtsboven zet het aan of uit, de keuze wordt onthouden | PR #28, `crates/client/src/geluid.rs` |

### Praten en avatars

| | Feature | Waar |
|---|---|---|
| ✅ | Chat in ballonnen boven de avatar, roepen met `!` | M3, M5 |
| ✅ | **Chatwolkjes** in de stijl van de UI-kit: een blokje in de kleur van de spreker met een inktrand, harde schaduw (hoekig, of rond met de knop voor hoeken) en een pixelstaartje naar de spreker. Elke soort heeft een eigen wolkje: **praten**, **roepen** (`!`, voller van kleur, groter, met een rood !-blokje), **fluisteren** (wit, dunne grijze rand, zonder schaduw, "Mira » Noor"), **denken** met `/denk tekst` (lila, twee denkbolletjes in plaats van een staartje) en **omroepen** met `/omroep tekst`, alleen voor beheerders (donker met geel, een ster; de server weigert het van anderen). Een nieuw wolkje duwt de oudere omhoog, en elke drie seconden schuiven alle wolkjes een stapje omhoog (ook als niemand iets zegt) tot ze bovenaan uit beeld zijn; ze vervagen niet meer (PR #121). Lange regels lopen door op een volgende regel, een wolkje blijft binnen het scherm en het staartje wijst dan toch naar de spreker. De wolkjes zijn UI, dus de letters blijven even groot bij inzoomen en leesbaar op een telefoon. Protocol 27 | PR #111, `crates/client/src/chat.rs` |
| ✅ | Fluisteren met `@naam tekst` in de chatbalk of de knop **Fluister** in **Mensen**; de naam blijft staan voor de volgende regel, en de ballon zegt tegen wie | M3, PR #21 |
| ✅ | Naamlabels boven avatars | M5 |
| ✅ | Avatar aanpassen: huid, kleur, patroon, hoofddeksel, ogen; anderen zien het meteen | M6 |
| ✅ | Gebaren: zwaaien, dansen, zitten | M6 |
| ✅ | **Acties en gezichten**: knop **Acties** (de ster) in de werkbalk linksonder, naast **Uiterlijk** met twaalf acties: zwaaien, dansen, zitten, springen, klappen, wijzen, lachen, knipogen, verbaasd, verdrietig, boos en slapen. Ook in de chat: `/zwaai`, `/dans`, `/zit`, `/spring`, `/klap`, `/wijs`, `/lach`, `/knipoog`, `/verbaasd`, `/huil`, `/boos`, `/slaap` (Engels mag ook, zoals `/wave`). De gezichten zijn de zeven uit de stijlgids; bij lachen, verbaasd, verdrietig, boos, dansen en slapen staat een tekentje naast het hoofd (HA, !, traan, rood teken, noot, zzz). Wie twee minuten niets doet, valt in slaap en wordt wakker van lopen, praten of een actie; slapen kan ook zittend. Zwaaien en dansen zijn nu ook schuin van voren en achteren te zien (de arm viel weg achter het grote hoofd) | PR #71 |
| ✅ | **Suggesties voor chatcommando's**: wie in de chatbalk `/` typt, ziet erboven een lijstje met de acties die passen (`/zwa` geeft `/zwaai`, ook via de Engelse woorden zoals `/wa`). Pijltjes kiezen, Tab vult in, Enter doet de gekozen actie meteen; een klik of tik op een regel ook, dus het werkt op de telefoon. Het lijstje is een venster uit de UI-kit en volgt hoekig en rond (`crates/client/src/suggesties.rs`) | PR #115 |
| ✅ | **Acties op je eigen kaartje**: klik op je eigen poppetje en kies onder *Zin aanpassen* een van de twaalf acties; het kaartje blijft open, zodat je meteen nog een actie kunt doen | PR #107 |
| ✅ | Uiterlijk bewaard in het account (een nieuw account neemt het uiterlijk uit de editor mee) | M6, M8 |
| ✅ | **Uiterlijk-venster met preview en voorbeelden**: links staat je avatar groot op een vloertegel, precies zoals hij in de plek staat; twee knoppen draaien hem rond (alle acht kanten) en **Verras me** kiest een heel nieuw uiterlijk, ook met kleding uit je kast. Rechts drie tabbladen: **Lijf** (huid, kapsel, haarkleur, ogen), **Kleding** (shirt, jas, broek/rok/jurk, schoenen; het effen shirt met eigen kleur en patroon) en **Extra** (hoeden en accessoires). Kleuren zijn rondjes, de rest kleine plaatjes van je eigen avatar met die keuze. Haar staat los van huid en kleding: een andere kleur verandert je haar niet meer. Kleding die je in de Markt koopt, verschijnt vanzelf in je kledingkast hier, met een kleurrij als je meer kleuren van een stuk hebt. Wat je kiest licht groen op; wijs iets aan voor de naam. Werkt hoekig en rond; op een telefoon staan de tabbladen onder de preview. De plaatjes tekent dezelfde code als de avatar in de plek (`crates/client/src/portret.rs`, keuzes in `keuzes.rs`) | PR #110, deze PR |
| ✅ | **Kleding in de Markt**: de Markt heeft bovenaan **Spul** en **Kleding**; Kleding heeft zeven pagina's (hoeden, accessoires, shirts, jasjes, broeken, rokken en jurken, schoenen) met 34 eigen stukken, waarvan de meeste in vier extra kleuren. Wat je koopt komt als **paspop** in je rugzak: zet hem neer in je plek als pronkstuk, of trek hem aan (knop in de melding na het kopen, knop **Aantrekken** in de rugzak, of dubbelklik op je eigen paspop in je eigen plek). Aantrekken gebruikt de paspop op en zet het stuk voor altijd in je **kledingkast**; daarna wissel je vrij. Elk vak (hoofd, extra, boven, jas, onder, schoenen) draagt één stuk; een jurk is boven en onder tegelijk. T-shirt, hemd, spijkerbroek, korte broek, rokje en gympen zijn gratis en staan altijd in de kast. De server laat alleen kleding uit je eigen kast toe. Iedereen ziet het op je poppetje, in alle acht kanten, zittend en liggend. Prijzen in Knopen, zo gebouwd dat echt geld er later bij kan | `assets/data/kleding.ron`, `crates/protocol/src/kleding.rs`, `crates/server/src/kleding.rs`, `crates/client/src/kleding.rs` |
| ✅ | Beeldstijl "Grote koppen": pixelweergave, figuren, spul en muren uit blokken | PR #19 |
| ✅ | UI-kit in de stijl "Speelblok": alle vensters, knoppen, tabs, tegels, velden, badges, de saldo-pil, tooltips en twaalf pixeliconen komen uit één kit (`crates/client/src/uikit.rs`); elke knop is een blokje met drie tinten en een inktrand, elk venster heeft een gekleurde titelbalk (Markt oranje). Lettertypes Nunito (tekst) en Pixelify Sans (koppen), beide OFL. De knop met het paarse vierkant rechtsboven wisselt tussen hoekig (optie B, standaard sinds Bobs keuze) en rond (optie E); de keuze wordt onthouden. Opties staan in de stijlgids op de pagina "UI-componenten" Op een touchscherm staat een tooltip er alleen zolang je vinger op de knop ligt (lang drukken) Scrolt een venster dat niet op het scherm past (de Markt op een laag scherm), dan blijft de titelbalk met het kruisje bovenaan staan, ook als het venster korter wordt door een ander tabblad (was een bug: de balk sprong dan midden in het venster) | PR #61, #68, deze PR |
| ✅ | **Meldingen en statusbalk**: de statusbalk linksboven zegt alleen in welke plek je bent en hoeveel er zijn (zonder plek: hoe de verbinding is); klik op de plek voor de Plattegrond en op "N aanwezig" voor Mensen, wat open is licht geel op. Wat er net gebeurde is een melding bovenaan in het midden (op de telefoon onderaan, boven de statusbalk): een witte kaart met een gekleurd icoonblok per soort, info (lucht), gelukt (groen), let op (geel), fout (terra) en actie met knop (roze). Info en gelukt blijven 4 s, de rest 6 s, met een knop 10 s; klik om weg te halen; hoogstens drie tegelijk en dezelfde tekst niet dubbel. Alle meldingen gaan erlangs: fouten van de server, `Notice` (zwemkleding, dempen), de Markt, buren, ruilen, chat en bouwen zonder server (`crates/client/src/melding.rs`). Ontwerp in B en E: `ui-kit/meldingen-hoekig.png` en `-rond.png` in de projectbestanden | PR #104 |
| ✅ | **Vensters uit één bouwdoos**: elk venster krijgt de titelbalk van de Markt (icoon, titel, ronde sluitknop) en de kit heeft nu ook witte secties, een segmentkeuze (zoals Open, Op slot, Wachtwoord, Privé) en een rij hoofdknoppen. Knoppen krijgen overal dezelfde hoogte en groeien mee met hun tekst. Omgebouwd: Plattegrond (groen), Plek aanpassen (paars, in vier secties, met Bewaar en Plek weggooien onderaan), Account (blauw), Mensen (blauw, in het midden), Ruilen, Rugzak, Tekenen, Whiteboard, en de lades Vrienden en Chats; de losse Sluit-knoppen zijn weg, het kruisje sluit. Vensters versleep je aan hun titelbalk (niet aan het kruisje): ze blijven binnen het scherm en staan op dezelfde plek als je ze weer opent; op de telefoon staan ze vast (`crates/client/src/slepen.rs`) | PR #106, #116 |
| ✅ | **Werkbalk met iconen** uit ontwerp B: linksonder een rij vierkante knoppen met pixeliconen voor Markt, Bouwen, Plek aanpassen, Vrienden, Chats, Uiterlijk en Acties (de Plattegrond en Mensen openen vanuit de statusbalk) (Bouwen en Plek aanpassen alleen waar het mag); rechtsboven een kleine rij voor Geluid, hoeken en Account. Wijs een knop aan voor de naam; wat open is, licht geel op; tellers staan op Vrienden en Chats. Op een telefoon worden de knoppen kleiner en passen ze altijd in één rij onder de chatbalk. De chatbalk wijkt uit voor de werkbalk: in het midden waar het past, anders ernaast of erboven (PR #105). Zeven nieuwe iconen (sleutel, ster, chats, potlood, geluid uit, rond, hoekig) | PR #85 |
| ✅ | Avatar kijkt in acht richtingen: schuin over het raster zoals op het figuurbord, en recht naar voren, achteren, links en rechts met een vooraanzicht, achteraanzicht en zijaanzicht (ook bij lopen, zwaaien, dansen, met elk haar en hoofddeksel); wie binnenkomt kijkt de kant op die de server meegeeft | PR #53 |
| ✅ | Zitten en liggen: op stoel, kruk, barkruk, bank, parkbank, fauteuil en wc zit het poppetje echt (heupen op de zitting, benen naar voren, voeten bungelen; kijkt de kant van het meubel op), op een bed ligt het op de rug met het hoofd op het kussen, op een ligbed, ligstoel en in een hangmat ligt het ook; wie op een meubel van meer vakken zit of ligt, wordt op elk vak over het meubel heen getekend, en een rugleuning aan de voorkant ervoor; zitten op de grond met gestrekte benen | PR #57, liggen op ligbed |
| ✅ | Visitekaartje: klik op een avatar (zonder dat je erheen loopt) en je ziet naam, eigen zin, sinds wanneer en aantal plekken, met **Vriend vragen**, **Chat**, **Fluister**, **Ruil**, **Meld** en **Blokkeer**; eigenaars en beheerders ook **Demp**, **Stuur weg** en **Ban**. Op je eigen kaartje schrijf je je zin (hoogstens 60 tekens, door het woordfilter) | PR #39 |
| ✅ | **Pluimen**: elke dag drie pluimen om aan andere spelers te geven, met de knop **Geef een pluim** op hun visitekaartje (niet aan jezelf, één per speler per dag, alleen aan iemand in dezelfde plek, niet als een van beiden de ander blokkeerde). Het totaal staat op het kaartje ("12 pluimen"). De ontvanger krijgt een melding en 1 Knoop per pluim, hoogstens 10 per dag (daarboven telt de pluim wel, de Knoop niet); auditregel `pluim:gekregen`. Protocol 32, flag `pluimen` | `crates/server/src/pluim.rs` |

### Spul en plekken

| | Feature | Waar |
|---|---|---|
| ✅ | 64 soorten spul, procedureel getekend (`assets/data/spul.ron`); 49 daarvan komen rechtstreeks uit het design system "Grote koppen" (`design/stijl/ds_naar_rust.py` zet ze om), alles te koop op de Markt (elf pagina's) | M7, M13, PR #25 |
| ✅ | Bouwen: plaatsen, draaien, verplaatsen, oppakken, stapelen op tafel, kast, kleed en tegelvloer; rood als het niet past | M7 |
| ✅ | **Bouwhulp**: knop **Ongedaan** (of Ctrl+Z) neemt de laatste bouwstap terug; Shift-klik zet een hele rij neer vanaf het vorige stuk (tot acht tegelijk); de eigenaar pakt met **Alles oppakken** (twee keer klikken) al het spul in één keer op, terug naar ieders rugzak | PR #41 |
| ✅ | Zitten op stoel, kruk, barkruk, bank, parkbank, fauteuil, bed en wc | M7, PR #43 |
| ✅ | De Proefplek: iedereen bouwt gratis, begint na een minuut leeg weer zoals nieuw | M7 |
| ✅ | Eigen plekken maken uit zes plattegronden of een klein tekenvel, hoogstens tien per account | M9, PR #37 |
| ✅ | **Ingerichte eerste plek**: een nieuw account krijgt meteen een eigen plek, *Plek van (naam)*, in het kamertje van zes bij zes. Elke plek is anders ingericht: een van drie opstellingen, een eigen muur- en vloerkleur, en per plaats een stuk uit een kleine keuze goedkoop basisspul (bank, fauteuil/stoel/kruk, salontafel, kleed, plant/cactus/palm/grote plant, lamp of bijzettafel, kapstok/prullenbak/dozen), in een van hun kleuren. Alles kost hoogstens 18 Knopen op de Markt, zodat accounts maken om spul te verzamelen niets oplevert. Het spul is van de speler zelf: oppakken zet het in de rugzak. De plek telt mee voor de tien eigen plekken. Achter de flag `startplek` (standaard aan) (`crates/server/src/startplek.rs`) | 3.8, PR #128, PR #164 |
| ✅ | Eigen plattegrond tekenen: tegels aan/uit, hoogte en deur in een tekenvel van bovenaf (hoogstens 24×24); losse delen (niet lopend bereikbaar vanaf de deur) mogen en kleuren paars, te verbinden met teleportplaten (PR #97); de server controleert één deur en de maat. Spul op weggehaalde tegels gaat terug naar de rugzak, wie daar stond gaat naar de deur, iedereen in de plek ziet de nieuwe vorm meteen. Het tekenvel en zijn vijf gereedschappen passen in het venster (visuele doorloop) | PR #37, `crates/client/src/tekenen.rs` |
| ✅ | Plekinstellingen: naam, omschrijving, deur (open, op slot, wachtwoord, privé), max. bezoekers, muur- en vloerkleur | M9, PR #56 |
| ✅ | **Behang, vloerpatronen en uitzicht**: naast een kleur kiest de eigenaar in Plek aanpassen een behang (strepen, bakstenen, planken, tegels, stippen, ruiten, lambrisering), een vloerpatroon (planken, tegels, schaakbord, mozaïek, terrazzo, parket) en wat je door elk raam ziet (stad, zee, bos, sterren, bergen, zonsondergang). Te koop op de Markt onder **Muur en vloer** (behang en vloer 45, uitzicht 35 Knopen), met een voorbeeldplaatje; eenmaal gekocht kies je het voor al je plekken. Effen, ruitjes en lucht zijn gratis. De server laat alleen kiezen wat je kocht (tabel `patronen`); de Pleinplekken kregen er ook een paar. Achter de flag `patronen` (standaard aan; uit: kopen en wisselen kan niet, wat gekozen is blijft staan) | `crates/protocol/src/patroon.rs`, `crates/client/src/bekleding.rs`, PR #136 |
| ✅ | Bouwrechten geven en afnemen | M9 |
| ✅ | **Privé en vaste gasten**: de deur kies je in **Plek aanpassen** met vier knoppen (Open, Op slot, Wachtwoord, Privé) en een regel uitleg. Een privéplek staat niet bij Populair of Zoeken en alleen de eigenaar, bouwers en vaste gasten komen binnen; aanbellen kan daar niet. **Vaste gasten** (naam typen, **Altijd binnen**) komen door elke deur zonder bellen of wachtwoord, maar bouwen niet; hoogstens 50 per plek. Onder *Mijn plekken* staan ook de plekken waar je vaste gast bent of mag bouwen. Na het maken van een plek gaan de instellingen meteen open | PR #56 |
| ✅ | Plattegrond: Pleinplekken, populair, mijn plekken, favorieten, zoeken | M9 |
| ✅ | **Meer lijsten in de Plattegrond**: tabs *Net bezocht*, *Vaak hier* (twee keer of vaker) en *Bij buren* (met de namen van je buren op de regel), in twee rijen: vinden en over jou. *Vorige plek* en *Volgende plek* stappen als in een browser terug en vooruit. *Zomaar ergens heen* brengt je naar een willekeurige open plek met mensen, anders naar Het Plein. De server onthoudt per account de laatste 100 plekken | PR #126 |
| ✅ | **Favoriete plekken**: een ster achter elke plek in de Plattegrond, ook bij Het Plein en de andere plekken van Pixelplein zelf. De tab *Favorieten* toont ze, laatst gekozen bovenaan; hoogstens 30 per account. Een plek die privé wordt, valt eruit voor wie er niet welkom is; een weggegooide plek verdwijnt | PR #98 |
| ✅ | **Pleinplekken**: vijf publieke plekken die Pixelplein zelf inricht en die er altijd zijn: Koffiehuis Het Kopje, Het Stadspark, De Lounge, De Speelhal (met de matten naar Kleurvlak, Stoelendans en de Quiz) en De Leeszaal. Ze staan in de Plattegrond onder *Het Plein*; op het terras van Het Plein ligt een deurmat naar elk van hen, en in elke plek een mat terug | PR #25 |
| ✅ | Plek weggooien (met een tweede klik): iedereen gaat naar Het Plein, spul gaat terug naar de rugzak van wie het neerzette | PR #22 |
| ✅ | Aanbellen bij een deur op slot: wie binnen is en mag bouwen, doet open (één keer naar binnen) of niet; is er niemand, dan hoor je dat meteen | PR #22 |
| ✅ | Interactief spul: lamp aan/uit, dobbelsteen (server kiest), teleportplaten die vanzelf koppelen, deurmat naar een andere plek. Sta je op een teleportplaat, deurmat of kleedhokje, dan gaat een klik op jezelf naar die tegel (dubbelklik gebruikt hem) in plaats van je eigen kaartje te openen | M13, visuele doorloop |
| ✅ | **Meer interactief spul**: lantaarn, bijzettafel en arcadekast aan/uit; jukebox en platenspeler spelen elk een eigen synthdeuntje zolang ze aan staan; koffiemachine (pruttelt, damp), fornuis (sist, damp boven de pan), douche (water op de deur) en fontein (straal aan/uit) met eigen geluid en beeld | PR #43 |
| ✅ | **Muurspul**: schilderij, raam, wandplank, klok, lichtslinger (aan/uit) en prikbord hangen aan de achterste muren; klik op een tegel langs de muur, draaien kiest de muur. Vloerspul en muurspul zitten elkaar niet in de weg. Op de Markt onder **Muur** | PR #47 |
| ✅ | **Kleur kiezen bij kopen**: stoel, kruk, barkruk, bank, fauteuil, bed, kleed, prullenbak, arcadekast, jukebox en parasol zijn er ook in roze, groen, geel en paars. Kies het kleurrondje boven de kaarten in de Markt; de prijs is gelijk. In je rugzak staat elke kleur apart | PR #51 |
| ✅ | **Nog meer interactief spul**: de jukebox heeft vier liedjes en de platenspeler drie andere platen; elke dubbelklik zet de volgende op, daarna gaat hij uit. De piano speelt bij elke dubbelklik een ander deuntje. De dobbelsteen gooit altijd een ander getal dan de vorige keer. De parasol klapt in en uit. De arcadekast speelt een deuntje en heeft een bewegend balletjesspel op het scherm | PR #54 |
| ✅ | **Rolpad**: een lopende-bandtegel met een band die zichtbaar meeloopt (ribbels en pijlen lopen in de looprichting), die wie erop stilstaat elke halve seconde één tegel verder schuift, in de richting van de gele pijlen. Rolpaden achter elkaar vormen een band; wie vooraan staat gaat eerst, zodat een rij als geheel meeschuift. Spul van één tegel dat erop staat rolt mee, met wie erop zit (een kruk op de band is een ritje). Wie loopt wordt niet geschoven; je glijdt zonder te lopen en kijkt waar je keek. Komt de band uit op een teleportplaat, dan word je doorgestuurd; een deurmat of kleedhokje werkt zoals altijd. Draaibaar in vier richtingen, in oranje, roze, groen, blauw en paars; op de Markt onder **Onderweg** (14 Knopen). Waar spul is heengerold wordt eens per vijf seconden opgeslagen | `crates/world/src/room/rolpad.rs`, `crates/server/src/room/rolpad.rs` |
| ✅ | **Koelkast**: dubbelklik en je pakt er iets uit (cola, appelsap, ijsje, kaas of een appel), elke keer iets anders. Je avatar houdt het een minuut vast in de hand, ook tijdens het lopen; de deur staat even open. Wie later binnenkomt ziet het ook | PR #55 |
| ✅ | **Eerst erheen lopen, dan gebruiken**: dubbelklik je op spul dat je met de hand bedient (lamp, koelkast, ijskar, jukebox, platenspeler, piano, dobbelsteen, basketbalpaal, boksbal en de rest met aan/uit of liedjes), dan loopt je avatar eerst naar het vak ervoor (of het dichtstbijzijnde vak ernaast als dat bezet is) en draait zich ernaartoe; pas daar gebeurt het. Sta je er al naast, dan meteen. Loop je onderweg ergens anders heen, dan gebeurt er niets. De server dwingt dit af. Op spul waar je op zit (schommel, hometrainer, ballenbak) telt erop zitten ook; voor muurspul sta je eronder. Het whiteboard opent nog op afstand | `crates/server/src/room.rs` (`walk_up`, `use_here`) |
| ✅ | **Reeks Strand** (stijlgids ronde 3, `design/stijl/ds_obj3.py`): ligstoel (zitten, vier kleuren), zandkasteel (dubbelklik plant een vlag), surfplank, strandbal (dubbelklik schopt hem weg), emmertje met schepje en een ijskar (dubbelklik: je krijgt een ijsje). Op de Markt onder **Strand** | PR #64 |
| ✅ | **Reeks Winter**: sneeuwpop (dubbelklik: hij tilt zijn hoed), slee (zitten, vier kleuren), open haard (vuur aan en uit, knettert), cadeautjes (dubbelklik maakt het bovenste open), ski's (vier kleuren) en een iglo. Op de Markt onder **Winter** | PR #66 |
| ✅ | **Reeks Speeltuin**: schommel (zitten, dubbelklik schommelt), glijbaan, wip (dubbelklik: de andere kant omlaag), zandbak en ballenbak (allebei om in te zitten; dubbelklik roert de ballen door) en een trampoline die veert. Op de Markt onder **Speeltuin** | PR #67 |
| ✅ | **Reeks Keukenhoek**: eettafel en kookeiland (allebei om spul op te zetten, vier kleuren), broodrooster (dubbelklik: de boterhammen springen omhoog), magnetron (lampje achter het raam), vaatwasser (lampje en damp) en pedaalemmer (deksel open). Op de Markt onder **Keukenhoek** | PR #70 |
| ✅ | **Reeks Gezellig**: discobal (dubbelklik: gekleurde lichtvlekken op de vloer), fotohokje (flits en een strookje foto's), hangmat en zitzak (allebei om in te zitten, vier kleuren), lavalamp (gloeit, de bellen drijven omhoog) en een staande klok waarvan de slinger heen en weer gaat. Op de Markt onder **Gezellig** | PR #72 |
| ✅ | **Reeks Kamperen**: tent (dubbelklik: binnen gaat een lampje aan, vier kleuren), kampvuur (vlammen, vonken en rook), klapstoel (zitten, vier kleuren), koelbox (dubbelklik: het deksel gaat open en je pakt er iets uit), campinglamp en een kano. Op de Markt onder **Kamperen** | PR #73 |
| ✅ | **Reeks Feest**: taart (dubbelklik: de kaarsjes branden), confettikanon (elke klik een andere wolk confetti), ballonnen die dobberen, buffettafel (spul erop zetten), pinata (twee keer slaan laat hem slingeren, de derde keer liggen de snoepjes op de vloer) en een springkussen dat veert. Op de Markt onder **Feest** | PR #75 |
| ✅ | **Reeks Tuin**: barbecue (dubbelklik: kolen gloeien, worstjes en rook), sproeier (spuit water rond), vijver (elke klik zwemmen de vissen verder), vogelhuisje (er komt een vogeltje dat zingt), kruiwagen (vier kleuren) en een tuinkabouter die zwaait. Op de Markt onder **Tuin** | PR #77 |
| ✅ | **Reeks Sport**: basketbalpaal (dubbelklik: de bal gaat omhoog, door de ring en stuitert weg), boksbal (zwaait), hometrainer (scherm aan, pedalen draaien), pingpongtafel (de bal gaat heen en weer), voetbaldoel (goal!) en halters. Op de Markt onder **Sport** | PR #79 |
| ✅ | **Reeks Ruimte**: raket (dubbelklik: vuur en hij komt los van de grond), telescoop (draait naar een ander stuk lucht, vier kleuren), robot (steekt zijn armen op), ufo (lampjes en een lichtbundel), meteoriet (de kristallen gloeien) en een ruimtepak. Op de Markt onder **Ruimte** | PR #81 |
| ✅ | **Echt sporten**: dubbelklik op de basketbalpaal of de boksbal laat je poppetje ernaartoe lopen, zich omdraaien en de bal door de ring gooien of een paar stoten geven; de bal vliegt en stuitert weg, de zak zwaait heen en weer. Op de hometrainer kun je zitten en dan draaien de pedalen zolang je trapt. Ook als chatcommando: /gooi en /stoot | PR #102 |
| ✅ | **Springen op de trampoline**: je kunt op de trampoline staan, en zolang je erop staat spring je vanzelf (armen omhoog, blij gezicht) en veert de mat mee; staat er niemand op, dan ligt hij stil. Wie springt valt niet in slaap. Werkt ook offline in de Proefplek | PR #118 |
| ✅ | **Douche en bad om in te gaan**: je loopt de douche in en staat tussen de wanden en het glas, en dan pas loopt het water (met geluid). In bad stap je en ga je liggen, in het water achter de rand, met je hoofd aan de kant zonder kraan; dan komt er schuim en loopt de kraan. Ga je eruit, dan stopt het. Dubbelklikken doet niets meer. Werkt ook offline | PR #134 |
| ✅ | **Meer bestaand spul interactief**: dubbelklik zet de tv aan (met beeld), laat het bad schuimen en de kraan lopen, zet de kraan van de wastafel open, laat de waterkoeler bubbelen, de printer een vel uitspugen, de radiator warmte geven, de lichtjes in de kerstboom branden, het deksel van de prullenbak opengaan en de speaker en draaitafel muziek maken. Het aquarium voer je (de vissen zwemmen naar een andere plek) en op de schildersezel staat elke keer een ander schilderij | PR #82 |
| ✅ | **Nog meer bestaand spul interactief**: het lampje op het nachtkastje en de computer op het bureau gaan aan en uit, uit de dozen kijkt een kat, de archiefkast en het dressoir trekken een la open, de cactus bloeit en de wereldbol draait met elke klik verder | PR #84 |
| ✅ | **Tekenen op het whiteboard**: dubbelklik op een whiteboard en er opent een tekenvel (42×24 pixels) met negen stiftkleuren, gum, fijn of dik. Iedereen in de plek tekent mee en ziet de streken meteen op het bord in de kamer; de tekening blijft bij het whiteboard, ook na een herstart en in de rugzak. Wie mag bouwen veegt het bord schoon (met een tweede klik), beheerders overal; iedereen kan een tekening **melden** tegen wie het laatst tekende, en na drie meldingen van verschillende spelers veegt de server het bord zelf schoon (in het moderatielogboek). Gedempt is ook niet tekenen; hoogstens 20 batches per 2 s | PR #59, `crates/client/src/whiteboard.rs` |
| ✅ | **Draaihekje**: een poortje waar je maar één kant op doorheen loopt, in de richting van de pijl op de vloer (recht van achteren erin, recht vooruit eruit; terug kan niet). Draaien kiest de richting. Wie erdoor gaat, duwt de armen open; daarna klappen ze weer dicht. In vijf kleuren, op de Markt onder **Afscheiding**. De looprichting zit in de padzoeker (`Terrain::passes`), dus server en offline-modus volgen dezelfde regel | PR #119 |
| ✅ | **Afscheidingen**: zuil, balustrade, muurtje (stapelbaar, om muren mee te bouwen), afzetkoord (twee paaltjes met een rood koord) en sokkel (om spul op te zetten). Elk in negen kleuren: saliegroen en de acht kleurrondjes van de Markt, die er daarvoor vier bij kreeg (rood, blauw, zeegroen, oranje). Op de Markt onder **Afscheiding** | PR #138 |
| ✅ | **Teleporters per paar**: teleportcabine, teleportdeur en teleportkast. Je koopt ze per twee (één prijs) en ze zijn meteen aan elkaar gekoppeld: zet ze in twee plekken, stap erin (of dubbelklik) en je komt uit bij de andere. Ruil je er een weg, dan blijft het paar gekoppeld. Staand getekend (je staat erin), in vijf kleuren. De Markt splitst *Vloer en reis* in **Vloer** (kleed, tegelvloer, deurmat) en **Onderweg** (teleportplaat, rolpad en de teleporters) | PR #150 |
| ✅ | **Teleporteren zonder dubbelklik, met een lichtstraal**: erop lopen is genoeg (teleportplaat, teleporter of het rolpad dat erop uitkomt). De plaat licht op met een lichtzuil en vonkjes, je lost er even in op en komt aan de andere kant uit een oplichtende plaat. Loop je in die halve tel weg, dan blijf je | PR #175 |
| ✅ | **Platen voor de jukebox en een knetterend vuur**: acht eigen platen op de Markt onder **Platen** (8 Knopen elk): Zomer op het Plein, Neonnacht, Regen op het Raam, Knopenkoorts, Zandkastelen, Late Lounge, Pixelpolka en Ruimtewandeling. Elk een eigen liedje van ongeveer twintig seconden dat in de code wordt gemaakt (geen bestanden, geen betaalde muziek). Leg platen op een jukebox en zet hem aan: hij speelt ze, elke klik de volgende. Een open haard of kampvuur dat aan staat knettert zacht en onophoudelijk, onder de muziek. Later zachter en doffer gemaakt: gedempte tikjes met af en toe een houtplofje | PR #158, doffer vuur in een eigen PR |
| ✅ | **Voetbal**: een voetbal op de Markt onder **Sport** (6 Knopen). Loop erop en hij rolt een paar tegels weg in de richting waarin je liep, steeds langzamer; hij stuitert terug van muren, spul en spelers. Rolt hij tegen een voetbaldoel, dan is het een goal: het net bolt op en iedereen in de plek ziet hoeveel goals dat doel al heeft. Achter de flag `voetbal` | eigen PR |
| ✅ | **Schaatsijs**: een ijstegel op de Markt onder **Winter** (4 Knopen), die je op de vloer legt. Stap erop en je glijdt door in de richting waarin je liep, sneller dan lopen, tot je van het ijs af bent of iets raakt (spul, een muur, een andere speler). Sturen kan niet zolang je glijdt. Zet spul op het ijs voor een glijpuzzel. Achter de flag `schaatsen` | eigen PR |
| ✅ | **Trofee met opschrift**: een gouden beker op een houten voet, op de Markt onder **Sport** (15 Knopen). Dubbelklik erop: wie in de plek mag bouwen, graveert er één keer een tekst op (hoogstens 40 tekens, door het woordfilter); de naam van wie graveerde en de datum komen er vanzelf bij. Iedereen leest het met een dubbelklik, en het gaat mee als je de beker ruilt. Achter de flag `bekers` | eigen PR |
| ✅ | **Bots**: een Pleinbot of Butlerbot op de Markt onder **Bots** (40 en 50 Knopen, vijf kleuren). Je koopt een laadpaal; zet je die neer, dan staat de bot erop. Hij loopt een stukje rond (de Pleinbot) of blijft bij zijn paal (de Butlerbot), zegt af en toe een van zijn zinnen, groet wie binnenkomt en antwoordt als iemand zijn naam noemt. Wie in de plek mag bouwen, dubbelklikt op de laadpaal: naam, tot vijf zinnen, rondlopen en groeten. Alles gaat door het woordfilter en er staat altijd (bot) achter zijn naam; bots staan niet bij Mensen. Oppakken neemt de bot mee; ruilen neemt zijn naam en zinnen mee. Achter de flag `bots` | PR #170 |
| ✅ | **Bots: trefwoorden**: wie mag bouwen, leert een bot tot zes trefwoorden met een antwoord (bijvoorbeeld *wc* → *Achter het podium, {naam}.*). Zegt iemand het woord binnen vijf tegels van de bot, roept hij het, of noemt hij de naam van de bot erbij, dan antwoordt de bot. Hoofdletters, accenten, meervoud en verkleinwoord maken niet uit. In alle zinnen kan {naam}, {plek} en {aantal}. Woorden en antwoorden gaan door het woordfilter; een trefwoord dat het filter tegenhoudt valt weg, en een bot herhaalt nooit wat een speler zei. Achter de flag `bot_trefwoorden` (standaard alleen beheerders) | PR #181 |
| ✅ | **Bots: levendig**: een bot zwaait terug als iemand vlakbij zwaait, draait zich naar wie tegen hem praat, danst zolang een jukebox of platenspeler in de plek speelt en dut in als er drie minuten niemand iets zegt, binnenkomt of zwaait (dan wordt hij weer wakker). Hij zegt daarvoor niets nieuws. Achter de flag `bot_gedrag` (standaard alleen beheerders) | PR #185 |
| ✅ | **Bots: ober**: een bot met *Brengt snacks* aan (standaard de Butlerbot) brengt je een cola, appelsap, ijsje, kaas of appel als je erom vraagt binnen vijf tegels, roept, of zijn naam noemt. Hij zegt "Komt eraan", loopt naar een tegel naast je en geeft het in je hand, zoals een koelkast. Alleen als er een koelkast staat (voor ijs ook een ijskar); anders zegt hij sorry. Komt hij er in twintig seconden niet bij, dan geeft hij het op. Achter de flag `bot_ober` (standaard alleen beheerders) | PR #187 |
| ✅ | **Bots: portier**: een bot die groet, herkent wie er de laatste dertig dagen al kwam: nieuw is "Hoi Noor, voor het eerst hier? Welkom!", wie langer dan een uur weg was hoort "Welkom terug, Noor!". Wie mag bouwen, vraagt de bot "wie was er?" (met zijn naam erbij) en hoort fluisterend wie er de afgelopen dag kwam (hoogstens acht namen en "N anderen"). Bezoeken staan in de tabel `bot_bezoek`, per plek en speler het laatste tijdstip. Achter de flag `bot_portier` (standaard alleen beheerders) | PR #188 |
| ✅ | **Bots: gids**: vraag een bot (vlakbij, geroepen of met zijn naam) "waar is de quiz?" of "hoe kom ik bij het zwembad?". Staat er in de plek een deurmat of teleporter naar die Pleinplek, dan zegt hij "Loop maar mee" en loopt naar een tegel naast de mat, waar hij tien seconden blijft staan; anders verwijst hij naar de Plattegrond. Op "waar is het druk?" noemt hij de drie drukste plekken van Pixelplein zelf met het aantal mensen (nooit eigen plekken van spelers). Kent ook bijnamen als café, park, zwembad en boeken. Achter de flag `bot_gids` (standaard alleen beheerders) | PR #189 |
| ✅ | **Bots: spelleider**: zeg de naam van een bot met "raad het getal" en hij denkt aan een getal van 1 tot 100; iedereen in de plek raadt mee en hij zegt hoger of lager, tot iemand het heeft (met het aantal beurten). Met "quiz" stelt hij de quizvragen die zijn eigenaar hem leerde (tot zes, in het botvenster onder *Quizvragen*, elk met een kort antwoord); wie het antwoord als eerste zegt, krijgt een punt, na twintig seconden zegt hij het antwoord zelf, en aan het eind noemt hij de winnaar. Vragen gaan door het woordfilter; een antwoord dat het filter tegenhoudt valt weg. Geen Knopen als prijs. Achter de flag `bot_spelleider` (standaard alleen beheerders) | PR #191 |
| ✅ | **Bots: regels**: wie mag bouwen, geeft een bot tot acht regels van de vorm *als dit gebeurt, dan doet hij dat*. Wanneer: iemand komt binnen, zegt een woord (vlakbij, geroepen of met de naam van de bot), stapt op een tegel, gaat zitten, de laatste gaat weg, of om de 1 tot 60 minuten als er iemand is. Wat hij dan doet, tot vier dingen na elkaar: iets zeggen (met {naam} voor wie het deed), een kort gebaar, naar een tegel lopen, naar die speler toe lopen, terug naar de laadpaal, of 2 tot 30 seconden wachten. Een tegel kies je met *Hier*: waar je zelf staat. Eén regel tegelijk en daarna vijf seconden rust, zodat regels elkaar niet blijven aanzetten. Zinnen gaan door het woordfilter, een woord dat het filter tegenhoudt laat de regel wegvallen, en een melding over een bot laat ook deze zinnen zien. Achter de flag `bot_blokjes` (standaard alleen beheerders) | PR volgt |
| ✅ | Spul en toestanden blijven bewaard na een herstart | M9, M13 |
| ✅ | **Gastenboek**: in de plek van een speler staat **Gastenboek** (een open boek) in de werkbalk. Bezoekers typen er een korte boodschap in (hoogstens 120 tekens, door het woordfilter, hoogstens 3 per dag per plek); de eigenaar krijgt een seintje als die online is. Iedereen in de plek leest mee, nieuwste eerst; de plek bewaart de laatste 50. Elke boodschap van een ander kun je **Meld**en; de eigenaar en beheerders **Wis**sen elke boodschap (met "Zeker?"), wie schreef de eigen. Boodschappen van wie jij of de eigenaar blokkeerde, zie je niet; wie door de eigenaar geblokkeerd is, schrijft wel maar komt er niet in | PR #100, `crates/server/src/gastenboek.rs` |

### Economie en sociaal

| | Feature | Waar |
|---|---|---|
| ✅ | Alleen ingelogd spelen: geen gasten meer. Zonder account verbindt de client niet en staat het inlogscherm open | M8, PR #32 |
| ✅ | Accounts met naam, e-mailadres (uniek, gecontroleerd) en wachtwoord (argon2), sessie van 30 dagen; inloggen met naam of e-mailadres | M8, PR #32 |
| ✅ | Leeftijdsbevestiging bij registreren: vinkje "Ik ben 16 jaar of ouder" (verplicht, moment wordt bewaard) | PR #32 |
| ✅ | E-mailadres wijzigen in **Account** (met wachtwoord); oude accounts zonder e-mailadres krijgen na het inloggen de vraag het in te vullen | PR #32 |
| ✅ | Wachtwoord wijzigen (het oude wordt nog eens gevraagd, andere apparaten worden uitgelogd) | PR #22 |
| ✅ | Account verwijderen: plekken, spul, Knopen, vrienden en chats gaan mee; spul van anderen gaat terug naar hun rugzak. Meldingen blijven voor de beheerders | PR #22 |
| ✅ | Knopen: 200 bij de start, 25 per dag dat je langskomt, auditregel per mutatie | M10 |
| ✅ | De Markt met vier pagina's (`assets/data/markt.ron`), kopen is één keer per klik, saldo nooit onder nul | M10 |
| ✅ | Geld dat voelt: saldo altijd in beeld naast de statusregel (met "+5" of "-10" na een wijziging), te dure aanbiedingen gedimd met wat er nog ontbreekt, de Markt zegt hoe je Knopen verdient | PR #36 |
| ✅ | Knopen verdienen door er te zijn: 5 per 10 minuten in een plek met een account, hoogstens 30 per dag (auditregel `aanwezig`) | PR #36 |
| ✅ | Bouwpaneel in de Proefplek heet **Proberen (gratis)** en zegt dat het spul weer verdwijnt; alleen in je eigen plek is het je **Rugzak** | PR #36 |
| ✅ | Rugzak: gekocht en opgepakt spul, plaatsen vanuit de rugzak | M10 |
| ✅ | Plaatjes van het spul zelf in de Markt (kaartjes met naam, prijs en hoeveel je er al hebt), de rugzak (scrollt als hij vol is) en het ruilpaneel (wat jij en de ander geven). Getekend met dezelfde code als in de plek | PR #33 |
| ✅ | Vrienden (was Buren): lade rechts met online vrienden en hun plek, **Ga naar**, **Ruil** en **Chat**; tabblad **Verzoeken** met ja/nee | M11, PR #62 |
| ✅ | Chatvenster: elk gesprek een eigen venster rechtsonder in de kleur van de vriend, klein te maken tot een tegeltje; knop **Chats** met alle gesprekken en ongelezen tellers. De server bewaart gesprekken (500 berichten per vriend), ook aan wie offline is; **Oudere berichten** laadt verder terug; gelezen blijft gelezen; gesprek **melden** stuurt de laatste berichten mee naar de beheerders | M11, PR #62 |
| ✅ | **Uitnodigen**: in de vriendenlade staat bij een online vriend die niet bij je is **Nodig uit**. Die krijgt bovenin een kaartje "Mira nodigt je uit in …" met **Ga erheen** en **Nee** (en een geluidje). Is de deur dicht voor die vriend (op slot, privé of met wachtwoord), dan gaat die één keer open, 10 minuten lang, maar alleen als wie uitnodigt er mag bouwen. Verbannen blijft verbannen; alleen naar vrienden (wie elkaar blokkeert, is geen vriend meer), hoogstens 5 per minuut | PR #92, `crates/server/src/session/uitnodigen.rs` |
| ✅ | Ruilen met iedereen met een account in dezelfde plek (vanaf het visitekaartje of de vriendenlade): akkoord en bevestigen door beiden, alles of niets | M12, PR #39 |
| ✅ | Minispel Kleurvlak: 2–4 teams, 90 s, scorebord, 15 Knopen voor het winnende team | M14 |
| ✅ | **Stoelendans**: een eigen plek (mat in De Speelhal) met een verhoogde tribune en een speelveld. Na de startknop speelt de jukebox een willekeurige tijd (4 tot 11 s, geheim); als de muziek stopt, zet de server één stoel minder neer dan er spelers zijn, op willekeurige vrije plekken. Wie na 7 s niet stil op een stoel zit, valt af en loopt naar de tribune; wie afviel of later binnenkwam, mag het veld niet op tot het spel klaar is. Elke ronde een ander liedje. De laatste wint 15 Knopen (tot 6 keer per dag). Bord met ronde, aftelling en wie er afviel | `crates/server/src/stoelendans.rs`, `crates/client/src/stoelendans.rs` |
| ✅ | **Quiz**: een eigen plek, *De Quiz* (mat in De Speelhal), met een tribune en een veld met drie gekleurde vakken (oranje, blauw, groen). Na de startknop stelt de server zes vragen uit een bank van bijna vijftig, steeds met de antwoorden door elkaar; je hebt 12 s om in het vak van je antwoord te gaan staan. Daarna blijft alleen het goede vak gekleurd en krijgt wie erin stond een punt. Wie later binnenkomt, doet meteen mee. Wie de meeste goed heeft, wint 10 Knopen (bij gelijkspel allemaal; tot 6 keer per dag). Nieuwe vragen: één regel in `crates/tekst/src/vragen.rs` | `crates/server/src/quiz.rs`, `crates/client/src/quiz.rs` |
| ✅ | Dagopdrachten: elke dag drie uit negen kleine opdrachten (plek van een ander bezoeken, zwaaien, praten, dansen, Kleurvlak, springplank, spul neerzetten, kopen, visitekaartje), 15 Knopen per stuk en 15 extra voor alle drie; lijst in de Markt, auditregels `dagopdracht:*`; de lijst staat sinds PR #130 in het Knopen-venster | PR #91 |
| ✅ | **Knopen-venster met Wat je verdiende**: klik op je Knopen in de statusbalk (of op *Zo verdien je Knopen* in de Markt) voor het venster *Je Knopen*. Tabblad **Verdienen**: hoe je Knopen verdient, de dagopdrachten van vandaag (uit de Markt hierheen verhuisd) en *Wat je verdiende*, per bron (in een plek zijn, dagopdrachten, spellen winnen, pluimen gekregen, dagelijkse bonus, welkom en overig) wat je vandaag kreeg, met de grens per dag zoals "10 van 30", en in totaal. Tabblad **Laatste Knopen**: wat je op de Markt uitgaf en de laatste twaalf regels van je Knopen, met wat erbij kwam of af ging en wanneer. Zolang het venster open staat, ververst het na elke verandering van je saldo. De server telt het logboek (`transactions`) op per reden; `Bron::van_reden` deelt de redenen in. Geen knop Ophalen: Knopen komen er al vanzelf bij. Protocol 31 | PR #130, `crates/client/src/verdiensten.rs`, `crates/server/src/verdiensten.rs` |
| ✅ | **Spaarpad en Winterpad**: het Spaarpad (altijd) heeft tien opdrachten met drie niveaus (praten, zwaaien, kopen, inrichten, op bezoek, kaartjes, dansen, Kleurvlak, duiken, dagopdrachten); elk niveau geeft 10, 20 of 30 punten en langs de balk komen vanzelf acht beloningen (Knopen, plant, zitzak, lavalamp, en aan het eind de Pleinbeker). Het eerste niveau is de rondleiding: een melding en het knopje in de statusbalk noemen de volgende stap. In december is er ook een **Winterpad** (elk jaar opnieuw, zes opdrachten) met eigen winterspul dat niet op de Markt te koop is: sneeuwvlokkleed, sterrenlantaarn, sneeuwbol en ijsbeer. Alles telt mee via de dagopdrachten; auditregels `spaarpad:<pad>:<punten>` | PR #133, `crates/protocol/src/spaarpad.rs` |
| ✅ | **Buitenbad De Plons**: een Pleinplek met een zwembad (mat op het Plein). Water is een eigen soort tegel (`w`) en wie zwemkleding aanheeft, zwemt erin; omkleden doe je in een kleedhokje. De springplank heeft een rij die de server bijhoudt (niemand kan de ingang blokkeren, hoogstens 10 s op de plank, anders een bommetje). Je kiest tot drie bewegingen (bommetje, salto, schroef, spreidsprong) en springt; iedereen in het bad geeft een cijfer van 1 tot 10 en vanaf vier cijfers tellen het hoogste en laagste niet. Met paneel, cijferkaartjes boven de hoofden, plons en applaus. Nieuw spul: kleedhokje, springplank, ligbed, reddingsboei (alleen voor het bad) | PR #80, `crates/server/src/zwembad.rs`, `crates/client/src/zwembad.rs` |
| ✅ | **Groter zwembad**: Buitenbad De Plons is vier keer zo groot (bad van 15 bij 10 tegels in een plek van 22 bij 18, plaats voor 60 spelers). Zes kleedhokjes en drie douches achterin, de springplank midden aan de achterkant, ligbedden met parasols rechts en banken voorin om de sprongen te zien. Een test loopt na dat je vanaf elk hokje in elke watertegel komt en er weer uit | `crates/server/src/plein.rs` |
| ✅ | **Huisdieren (hond, kat, konijn en paard)**: in het venster **Dieren** (pootje in de werkbalk) koop je een hond of kat voor 100 Knopen of een konijn voor 60, in tien vachtkleuren en een ras naar keuze (hond: straathond, tekkel, herder, poedel, mopshond; kat: huiskat, langhaar, siamees, lynx; konijn: staoor, hangoor; elk ras met eigen oren, snuit, staart en bouw) en met een eigen naam (door het woordfilter, hoogstens 10 dieren). Eén dier loopt met je mee naar elke plek, ook na opnieuw inloggen. Klik op een dier voor zijn kaartje: iedereen mag **aaien**, de baas **voert** en geeft commando's (kom, blijf, zit, lig, slaap, spring, draai), ook in de chat ("Bello zit"). Oefenen geeft ervaring en niveaus 1 tot 10; nieuwe commando's lukken eerst niet altijd. Buik en energie lopen vanzelf terug; een dier met honger of zonder energie weigert, maar gaat nooit dood. Doet het dier even niets, dan gaat het zitten, liggen, slapen of snuffelen. In je **eigen plek** kun je een dier laten **wonen** (*Zet hier* in Mijn dieren, hoogstens 5 per plek): het loopt daar rond bij zijn eigen tegel, ook als je er niet bent, bezoekers aaien het en jij geeft het commando's (*kom* laat het naar je toe lopen). *Neem mee* haalt het weer op, waar je ook bent. **Dierenvoer** (flag `dierenvoer`): onder Mijn dieren staat je voerbak; koop 5 brokjes (15 Knopen) of 5 lekkernijen (25). Voeren kost een portie: brokjes maken een dier met honger vol, een lekkernij vult een kwart en geeft 3 ervaring, ook zonder honger (knop *Lekker* op het kaartje). Elk nieuw dier komt met 3 brokjes; hoogstens 99 porties per soort. Met de flag uit is voeren gratis. **Paarden** (flag `paarden`, eerst alleen voor beheerders): koop een rijpaard, pony of trekpaard voor 250 Knopen. Klik erop en kies *Opstappen* (woont het in je plek, dan komt het meteen mee): je zit op de rug en het paard loopt precies onder je mee; *Afstappen* zet je ernaast. In het water stap je vanzelf af; commando's werken niet zolang je erop zit | PR #122, #155, #165, , dierenvoer: #169, paarden: #171, #179; `crates/server/src/dier.rs`, `crates/client/src/dier.rs` |

### Moderatie en beheer

| | Feature | Waar |
|---|---|---|
| ✅ | Woordfilter in chat, privéberichten, namen en plekken (`assets/data/woordfilter.txt`, eigen lijst via omgevingsvariabele) | M15 |
| ✅ | Lijst **Mensen** in de plek (klik op "N aanwezig" in de statusbalk) met **Meld** (met de laatste chatregels erbij) | M15 |
| ✅ | Eigenaar kan dempen (5 min), wegsturen en bannen uit de eigen plek | M15 |
| ✅ | Beheerdersrol: overal modereren, ban van 7 dagen uit heel Pixelplein, meldingen afhandelen | M15 |
| ✅ | Limieten op chat, lopen, bouwen, inloggen, registreren, melden en herhalen | M3, M15 |
| ✅ | **Blokkeren**: op het visitekaartje (**Blokkeer**, met "Zeker?") of in het menu van een chatvenster. Daarna zie je de chat, het gefluister en de berichten van die speler niet meer, en die kan je geen vriendverzoek, ruilvraag of aanbelverzoek meer sturen; jullie zijn ook geen Vrienden meer. De ander merkt niets: wat die stuurt, komt gewoon niet aan. Wie je blokkeerde, staat in de Vrienden-lade onder Verzoeken, met **Deblokkeer**. Hoogstens 500 per account | PR #93, `crates/server/src/blokkeren.rs` |
| ✅ | **Inzicht voor beheerders, stap 1 van het beheerpaneel**: de server bewaart alle chat in plekken (zeggen, roepen, denken, omroepen en fluisteren, met wat er getypt werd als het woordfilter iets weghaalde) 30 dagen, gebeurtenissen (registreren, inloggen, plek bezocht) en elke minuut een meting (online, plekken, chat en berichten per minuut, processor, geheugen, database, langste tick, drukste plekken), die laatste twee een jaar. Wie zijn account verwijdert, neemt zijn chat mee. Het registratiescherm zegt dat chat bewaard wordt en gelezen kan worden. Ontwerp van het hele paneel: artifact *Pixelplein · beheerpaneel* | `crates/server/src/inzicht.rs` |
| ✅ | **Beheerpaneel, stap 2** op `/beheer` (alleen voor beheerders, inloggen met je eigen account): **Overzicht** (online nu, spelers en nieuwe accounts vandaag, chatregels, Knopen in omloop, online per uur, drukste plekken, servermetingen), **Meldingen**, **Chats** (alle plekken 30 dagen terug met wat het filter tegenhield, zoeken in alle chat, privégesprekken lezen, wat in het logboek komt), **Knopen** (in omloop, per bron, grootste bezitters, opvallend: ruilen met nieuwe accounts en veel verdienen op een dag), **Statistieken** (spelers per dag, terugkomers, drukste uren, plekken, spul, spellen, telemetrie), **Spelers** (zoeken, profiel met chat, meldingen, logboek en een ban van 1 dag tot altijd of opheffen), **Woordfilter** (woorden erbij, woorden van de vaste lijst uit, voorstellen aannemen of afwijzen en een proefveld, meteen actief zonder uitrol), **Flags** en **Logboek**. Eigen strikte CSP, geen andere dienst nodig | `crates/server/src/beheer.rs`, `crates/server/beheer/` |
| ✅ | **AI-moderator, stap 3 van het beheerpaneel**: een AI handelt meldingen af via het MCP-endpoint `/mcp` (sleutel uit het paneel). Hij leest meldingen met de chat eromheen, privéberichten alleen tussen melder en gemelde rond de melding, spelers en het logboek, en kan waarschuwen, dempen (tot een dag), bannen (tot 7 dagen), meldingen afhandelen, gastenboekberichten wissen, filterwoorden voorstellen en iets **naar een mens** sturen. De server bewaakt de grenzen: 30 acties per uur, nooit Knopen, spul, rollen, accounts of beheerders. In het paneel: wat de AI deed met **Terugdraaien**, de wachtrij **Voor een mens**, **Pauzeer de AI**, spelregels en sleutels. De geplande taak draait elk uur; de opdracht staat in `docs/ai-moderator.md` | `crates/server/src/aimod.rs`, `crates/server/src/mcp.rs`, `scripts/mcp.sh` |
| ✅ | **Feature flags**: beheerders zetten functies aan, uit of alleen voor beheerders, zonder nieuwe uitrol. Zeventien flags: nieuwe accounts, Markt, ruilen, privéberichten, gastenboek, whiteboard, rolpad, Kleurvlak, Stoelendans, Quiz, springplank, dagopdrachten, plek maken, plattegrond tekenen, favorieten en huisdieren. De server bewaart de stand in de database (tabel `flags`), dwingt hem af ("De Markt staat even uit.") en vertelt elke client bij inloggen en bij elke wijziging welke flags aan staan; de Markt en het gastenboek verdwijnen dan uit de werkbalk. Opruimen en melden blijft altijd kunnen. Schakelen: in het venster **Functies aan en uit** (knop met de schakelaar rechtsboven, alleen voor beheerders, of `/flag` in de chat) met per functie een naam, uitleg en de keuze Aan / Alleen beheerders / Uit (protocol 36); ook `/flag naam aan\|uit\|beheerders` in de chat, `pixelplein-server flag naam stand` op de server (binnen 15 s door) of de API `POST /api/beheer/flags` en `/api/beheer/flags/zet` voor het beheerpaneel; elke wijziging staat in het moderatielogboek. Nieuwe functies komen voortaan achter een eigen flag (AGENTS.md). Protocol 29 | `crates/protocol/src/flags.rs`, `crates/server/src/flags.rs` |
| 🟡 | Automatische moderatie: zelf dempen bij herhaald filtergebruik, spam en meldingen van drie spelers (ook over privéchats), met een melding voor de beheerders en een moderatielogboek (`pixelplein-server logboek`); zie [SECURITY.md](SECURITY.md) | security |

### Techniek en uitrol

| | Feature | Waar |
|---|---|---|
| ✅ | Docker-image met server en browserclient, `docker compose up`, volume voor SQLite, healthcheck op `/health` | M16 |
| ✅ | Online testserver op pixelplein.madebybob.dev (DigitalOcean), elke push naar `main` rolt automatisch uit | `deploy/` |
| ✅ | Back-ups van de database op de Droplet: elke nacht om 4 uur (zeven blijven staan) en vlak voor elke uitrol (drie), gecontroleerd met `PRAGMA integrity_check`; terugzetten met `sudo pixelplein-terugzetten` | `deploy/README.md`, `crates/server/src/backup.rs` |
| ✅ | Testbot en loadtest (`pixelplein-bot --users 50 --seconds 60`); elke bot maakt een eigen account (`PIXELPLEIN_NIEUWE_ACCOUNTS=1000` op de server voor veel bots) | M3, PR #32 |
| ✅ | Controles in `scripts/check.sh`: fmt, clippy (ook wasm32), tests, trunk; `--snel` zonder trunk. Cloudomgeving met `scripts/cloud-setup.sh` | M0 |
| ✅ | Snapshot- en roundtriptests voor elk protocolbericht | M2 |
| ✅ | Alle teksten voor spelers in één tabel (`crates/tekst`): Nederlands nu, Engels per regel erbij; een test bewaakt dat er geen losse teksten in de code komen en dat elke `{naam}` wordt ingevuld | PR #27 |
| ✅ | Laadscherm in de stijl Grote koppen: voortgangsbalk met percentage tijdens het ophalen (zonder megabytes), "Spel starten…" tot de game tekent, en een duidelijke foutmelding met **Opnieuw proberen** als het laden mislukt | PR #34 |
| ✅ | Kleinere wasm-download: 38,6 MB werd 20,2 MB (fat LTO, `opt-level = "z"`, wasm-opt `-Oz`), en de server stuurt hem met brotli als 4,1 MB (`scripts/comprimeer.sh`) | PR #34 |

---

## 2. Gaten in wat er al staat

Dingen die het ontwerp noemt of die bij een gebouwde feature horen, maar die nog niet (helemaal) werken.

| | Gat | Toelichting | Maat |
|---|---|---|---|
| ⬜ | Engels | Alle teksten staan in één tabel (`crates/tekst/src/tabel.rs`), klaar voor Engels. Nog te doen: de Engelse tekst per regel invullen, een taalkeuze in de client (of de taal van de browser), en de taal meesturen naar de server zodat die zijn meldingen per speler in de juiste taal stuurt. Namen van spul in `spul.ron` en `markt.ron` en van de Pleinplekken zijn nog alleen Nederlands. | M |
| ⬜ | E-mail versturen | Het datamodel staat klaar (`email_verified_at`, tabel `email_tokens`), maar er is nog geen mailprovider. Nodig voor e-mailadres bevestigen en wachtwoord vergeten. Bob koos: geen extra uitgaven, dus alleen een gratis oplossing of voorlopig niet. | M |
| ✅ | Knopengeschiedenis in beeld | Het venster *Wat je verdiende* toont de laatste regels uit `transactions` en de totalen per bron (PR #130). | S |
| ⬜ | Postgres | Het ontwerp houdt Postgres open voor later; nu alleen SQLite. Nodig zodra één server niet meer genoeg is. | M |
| ⬜ | CI die vanzelf draait | De workflow start alleen met de hand, om minuten te sparen. Een lichte variant (fmt, clippy, tests zonder trunk) op elke PR zou fouten vroeger vangen. | S |
| ⬜ | Binaire codering | Het protocol is JSON. `postcard` achter dezelfde types scheelt bandbreedte bij drukke plekken. | M |

---

## 2b. Wensen van Bob

Verzoeken die Bob zelf deed, met hun stand. Een wens die gebouwd is, gaat naar *Gebouwd*.

| | Wens | Stand |
|---|---|---|
| ✅ | Eigen visuele stijl | Gebouwd: stijl Grote koppen (PR #19) |
| ✅ | Featurelijst met bouwstatus | Gebouwd: dit document (PR #20) |
| ✅ | Online testen op een kleine DigitalOcean-server, met automatische uitrol | Gebouwd: https://pixelplein.madebybob.dev, main rolt vanzelf uit (PR #23) |
| ✅ | Markt, rugzak en ruilen mooier, met plaatjes van het spul zelf | Gebouwd: kaartjes en tegels met plaatjes (PR #33) |
| ✅ | Geldsysteem: kopen op de Markt moet echt iets kosten | Gebouwd: saldo in beeld, verdienen door er te zijn, Proefplek duidelijk als gratis proefruimte. Echt geld betalen hoort er niet bij |
| ✅ | Meer meubels | Gebouwd: alle 55 objecten uit de stijlgids staan in het spel en op de Markt (PR #25) |
| ✅ | Standaard ingerichte publieke kamers | Gebouwd: de vijf Pleinplekken (PR #25) |
| ✅ | Geen gasten: alleen ingelogd, registreren met e-mailadres, 16+ | Gebouwd (PR #32) |
| ✅ | Eigenaars tekenen zelf de vorm van hun plek (geen vaste plattegronden alleen) | Gebouwd: Plattegrond tekenen (PR #37) |
| ✅ | Logo (naam blijft Pixelplein) | Gebouwd: woordmerk op het laadscherm en app-icoon als favicon (PR #31) |
| ✅ | Whiteboard interactief: tekenen in een venster met een paint-achtig tooltje | Gebouwd: Tekenen op het whiteboard (PR #59) |
| ✅ | Nieuwe meubels naar voorbeelden uit een ander spel, in eigen stijl en met eigen namen: eenrichtingspoortjes, afscheidingen (zuilen, balustrades, muurtjes) in veel kleuren, teleporters per paar tussen plekken, bots die lopen en praten, een jukebox met eigen muziek. Lopende band heeft een eigen sessie | Gebouwd: draaihekje (PR #119), afscheidingen (PR #138), teleporters (PR #150), platen en haardvuur (PR #158) en bots (PR #170) |
| ✅ | Het zwembad, waar mensen lyrisch over waren: onderzoek, eigen voorbeelden, plan en bouwen | Gebouwd: Buitenbad De Plons; plan met onderzoek: https://claude.ai/artifact/Eax2C6986ffV6w3vXoyq2L |
| ✅ | Uiterlijk kiezen visueel aantrekkelijker, met preview en voorbeelden | Gebouwd: Uiterlijk-venster met grote preview, draaien, Verras me en voorbeeldplaatjes (PR #110) |
| ✅ | Kleding in de Markt (hoeden, accessoires, shirts, jasjes, broeken, rokken, jurken, schoenen) | Gebouwd: Kleding in de Markt met paspoppen en kledingkast |
| ✅ | Haarkleur en huidskleur los van de kledingkleur, en verschillende soorten kleding kiezen | Gebouwd: tabbladen Lijf, Kleding en Extra in Uiterlijk, met kapsel en haarkleur los en de kledingkast per vak |
| ✅ | Eén plek om te lezen wat er wanneer is uitgebracht | Gebouwd: `docs/CHANGELOG.md` per dag, vult zichzelf bij elke uitrol; in het spel de knop **Wat is nieuw** (cadeautje rechtsboven), voorlopig alleen voor beheerders (flag `wat_is_nieuw`) |
| ✅ | Functies makkelijk aan en uit zetten met feature flags | Gebouwd: Feature flags, zie *Moderatie en beheer* |
| 🟡 | Huisdieren: kopen (soort, kleur, naam), meenemen, aaien, voeren, commando's leren, later paarden om op te rijden | Gebouwd: hond en kat (PR #122), wonen in je eigen plek (PR #155), konijn en rassen, dierenvoer, paarden om op te rijden |

---

## 3. Ideeën voor nieuwe features

Gegroepeerd per thema. Elk idee heeft een maat en de mijlpalen waar het op leunt. De voorgestelde volgorde staat in hoofdstuk 4.

### 3.1 Samen zijn

| | Idee | Wat | Maat | Leunt op |
|---|---|---|---|---|
| ✅ | **Uitnodigen** | Gebouwd: zie *Uitnodigen* bij Economie en sociaal. | S | M11 |
| ⬜ | **Verenigingen** | Groepen van spelers met een naam, een eigen kleur en een clubplek. Leden zien elkaar in een eigen lijst en hebben een groepschat. | L | M9, M11 |
| ⬜ | **Prikbord op het Plein** | Spelers zetten er een activiteit op ("Kleurvlak om 20:00 in …"). Verloopt vanzelf. Gefilterd en te melden. | M | M15 |
| ✅ | **Meer gebaren en gezichten** | Gebouwd: zie *Acties en gezichten* bij Praten en avatars. | S | M6 |
| ✅ | **Haar kiezen** | Kapsel en haarkleur zijn eigen velden in `Appearance` (`haar: {stijl, kleur}`, negen kapsels, acht kleuren); een andere kleding- of huidkleur verandert het haar niet. Oude accounts houden het haar dat ze hadden. Kiezen in Uiterlijk, tabblad **Lijf**. | S | M6, Kleding |
| ✅ | **Huisdiertje** | Gebouwd: zie *Huisdieren (hond, kat, konijn en paard)* bij Economie en sociaal. Volgende stappen: hernoemen en weggeven. | M | M7, M10 |
| ⬜ | **Eigen chatwolkje** | In **Uiterlijk** een eigen wolkjesstijl kiezen (een kleur los van je kleren, of een randje met stippen of sterretjes), bewaard bij het uiterlijk. Later te koop op de Markt. Bouwt op de chatwolkjes. | S | Chatwolkjes |

### 3.2 Plekken

| | Idee | Wat | Maat | Leunt op |
|---|---|---|---|---|
| ⬜ | **Duimpje voor een plek** | Bezoekers geven een plek één duimpje. Plattegrond krijgt een tab **Gewaardeerd**. | S | M9 |
| ✅ | **Favoriete plekken** | Gebouwd: zie *Favoriete plekken* bij Spul en plekken. | S | M9 |
| ⬜ | **Soorten plekken** | Eigenaar kiest een soort (chatten, spel, feest, rust, bouwen); de Plattegrond filtert erop. | S | M9 |
| ✅ | **Gastenboek** | Gebouwd: zie *Gastenboek* bij Spul en plekken. | S | M9, M15 |
| ⬜ | **Plekfoto** | Een plaatje van je plek maken als voorbeeld in de Plattegrond of om te delen. | M | M9 |
| ⬜ | **Wachtrij bij een volle plek** | Wie er niet in past, wacht in een rij en gaat vanzelf naar binnen zodra er ruimte is. | S | M9 |

### 3.3 Spul en bouwen

| | Idee | Wat | Maat | Leunt op |
|---|---|---|---|---|
| 🟡 | **Meer spul in reeksen** | Nieuwe reeksen van 6–10 stuks met een eigen sfeer, eerst in de stijlgids (`ds_obj3.py`). Strand (PR #64), Winter (PR #66), Speeltuin (PR #67), Keukenhoek (PR #70), Gezellig (PR #72), Kamperen (PR #73), Feest (PR #75), Tuin (PR #77), Sport (PR #79) en Ruimte (PR #81) zijn gebouwd. | M per reeks | M7, M10 |
| ✅ | **Muurspul** | Gebouwd (PR #47): schilderij, raam, wandplank, klok, lichtslinger (aan/uit) en prikbord hangen aan de achterste muren. | M | M7 |
| ✅ | **Kleur kiezen bij kopen** | Gebouwd (PR #51): elf soorten spul in vier extra kleuren, kies het rondje in de Markt. | S | M10 |
| ⬜ | **Schakelaars** | Eenvoudige logica die eigenaars zelf koppelen: een drukplaat of knop zet een lamp aan, opent een poortje of telt bezoekers. Maakt zelfgebouwde spelletjes en doolhoven mogelijk. Eigen namen en eigen ontwerp, geen kopie van bestaande systemen. | L | M13 |
| ⬜ | **Zeldzaam spul** | Spul dat maar een tijdje of in beperkte aantallen te koop is, genummerd. Maakt ruilen interessanter. | M | M10, M12 |
| ✅ | **Bouwhulp** | Gebouwd (PR #41): ongedaan maken, een rij met Shift-klik, alles oppakken. | S | M7 |

### 3.4 Knopen en de Markt

| | Idee | Wat | Maat | Leunt op |
|---|---|---|---|---|
| ⬜ | **Knopen geven** | Een vriend Knopen geven, met een maximum per dag tegen misbruik. | S | M10, M11 |
| ⬜ | **Terugverkopen** | Spul terug aan de Markt verkopen voor de helft. | S | M10 |
| ⬜ | **Markt zoeken en voorbeeld** | Zoekveld en een draaiend voorbeeld van het spul voor je koopt. | S | M10 |
| ⬜ | **Cadeau** | Spul kopen voor een vriend; het komt in diens rugzak met een kaartje. | S | M10, M11 |
| ⬜ | **Outfits bewaren** | Een paar complete outfits (kleding plus haar) bewaren en met één klik wisselen. | S | Kleding |
| ⬜ | **Effecten** | Iets dat om je heen zweeft of fonkelt (sterretjes, blaadjes, bubbels), te koop als zeldzaam stuk. | M | Kleding |
| ⬜ | **Haar verven** | Extra haarkleuren (blauw, roze, groen) te koop in de Markt, naast de acht gratis kleuren. | S | Kleding, Haar kiezen |
| ⬜ | **Kleding ruilen en verkopen** | Een paspop die je nog niet aantrok ruil je al; kleding uit de kast terug in een paspop doen, zodat ook die te ruilen is. | S | Kleding, M12 |

### 3.5 Spellen

| | Idee | Wat | Maat | Leunt op |
|---|---|---|---|---|
| ⬜ | **Ranglijst** | Wie won de meeste potjes Kleurvlak deze week. | S | M14 |
| ⬜ | **Zwembad, ronde 2** | Pool-spul op de Markt en water in je eigen plek tekenen; een badmeester-rol; een week-ranglijst van de beste sprongen; meer bewegingen. | M | zwembad |
| ⬜ | **Kleurvlak-varianten** | Ander veld (met hoogte of gaten), kortere potjes, één-tegen-één. | S | M14 |
| ✅ | **Stoelendans** | Gebouwd: zie *Stoelendans* bij Economie en sociaal. | M | M7, M14 |
| ✅ | **Quiz** | Gebouwd: zie *Quiz* bij Economie en sociaal. | M | M14 |
| ⬜ | **Quiz met eigen vragen** | De eigenaar van een plek legt drie vakken op de vloer en stelt zelf de vragen. Het protocol stuurt de vraag al als tekst, dus dat kan erbij. | M | Quiz |
| ⬜ | **Doolhofrace** | Wie het eerst bij de uitgang is. Kan later ook met Schakelaars door spelers zelf gebouwd worden. | M | M14 |
| ⬜ | **Stempelkaart** | Stempels voor dingen die je gedaan hebt (eerste plek, tien vrienden, Kleurvlak gewonnen), te zien op je visitekaartje. Eigen naam en eigen vormgeving. | M | M8 |

### 3.6 Veiligheid en beheer

| | Idee | Wat | Maat | Leunt op |
|---|---|---|---|---|
| ⬜ | **Beheerderslogboek** | Elke ban, demping en afgehandelde melding met wie het deed en wanneer, te lezen door beheerders. | S | M15 |
| ⬜ | **Ban met een duur** | Bij bannen uit een plek kiezen: een uur, een dag, altijd. | S | M15 |
| ⬜ | **Rondleiding voor nieuwe spelers** | Bij de eerste keer een korte rondleiding: lopen, praten, de Plattegrond, je eerste plek. | M | M9 |
| ⬜ | **Wachtwoord vergeten** | Herstellen via een e-mailadres dat je optioneel opgeeft. Vraagt een mailkoppeling. | M | M8 |

### 3.7 Techniek

| | Idee | Wat | Maat | Leunt op |
|---|---|---|---|---|
| ⬜ | **Metrieken** | Aantal spelers, plekken en berichten per minuut op een `/metrics`-adres, voor monitoring. | S | M3 |
| ⬜ | **Meerdere servers** | Plekken verdelen over meerdere processen; vraagt Postgres en een gedeelde berichtenbus. | L | Postgres |
| ⬜ | **Nog kleinere wasm-download** | Laadscherm, compressie en zuinige build zijn gebouwd (PR #34). Wat rest: alleen de Bevy-onderdelen meenemen die we gebruiken, en hashbestanden lang laten cachen. | S | PR #34 |

### 3.8 Uit een rondgang door het genre (9 december 2026)

Ideeën na een middag rondkijken in een bestaand spel uit hetzelfde genre: wat daar spelers bindt en wat Pixelplein nog niet heeft. Alles is vertaald naar onze eigen versie met eigen namen; er is niets overgenomen aan namen, beelden of teksten. Wat al in de maak is (rolpad, poortjes, bots, jukebox, afscheidingen, teleporters tussen plekken, huisdieren, kleding in de Markt, gastenboek, favorieten, chatwolkjes, quiz) staat hier niet. Waarde: hoe veel het spelers oplevert (hoog, midden, laag). Maat zoals hierboven.

**Samen zijn**

| | Idee | Wat | Waarde | Maat | Leunt op |
|---|---|---|---|---|---|
| ✅ | **Pluim geven** | Gebouwd: zie *Pluimen* bij Economie en sociaal. | hoog | S | visitekaartje |
| ⬜ | **Beste vrienden op je kaartje** | Kies tot drie vrienden per soort (hartje, lach, maatje) die op je visitekaartje staan. Alleen echte vrienden, de ander ziet het en kan zichzelf eraf halen. | midden | S | M11, visitekaartje |
| ⬜ | **Bordje omhoog** | Een actie waarbij je avatar een bordje boven zijn hoofd houdt: een cijfer van 0 tot 10, een hartje, een ster of een vraagteken. Handig voor wedstrijden, stemmen en spelletjes die spelers zelf verzinnen. Het cijferkaartje van het zwembad bestaat al en kan model staan. | midden | S | acties |
| ⬜ | **Iets aangeven** | Wat je in je hand hebt (uit de koelkast, de ijskar of de koelbox) geef je met één klik op het visitekaartje aan een ander. Klein, maar het maakt een plek met een bar meteen gezellig. | midden | S | koelkast |
| ⬜ | **Titel in de plek** | De eigenaar geeft bezoekers een korte titel die alleen in die plek op het kaartje staat (zoals "Barkeeper" of "Teamleider"), door het woordfilter. Helpt spelers die rollenspel en eigen clubjes in hun plek spelen. | midden | S | M9, visitekaartje |

**Plattegrond en plekken**

| | Idee | Wat | Waarde | Maat | Leunt op |
|---|---|---|---|---|---|
| ✅ | **Ingerichte eerste plek** | Gebouwd (PR #128). Een nieuw account krijgt meteen een eigen plek met wat basisspul erin (bank, lamp, plant, kleed), in plaats van niets. Een nieuwe speler heeft dan direct iets om te laten zien en mee te schuiven. | hoog | S | M9, M10 |
| ⬜ | **Thuisplek** | Kies in de Plattegrond (of bij Plek aanpassen) een plek waar je na het inloggen begint, in plaats van Het Plein. | midden | S | M9 |
| ✅ | **Zomaar ergens heen** | Gebouwd (PR #126). Een grote knop in de Plattegrond die je naar een willekeurige open plek met mensen erin brengt. Goed tegen "ik weet niet waar ik heen moet". | hoog | S | M9 |
| ✅ | **Meer lijsten in de Plattegrond** | Gebouwd (PR #126), zonder *Plekken van vrienden*. Tabbladen of kopjes voor *Net bezocht* (je laatste tien plekken), *Waar vrienden zijn*, *Plekken van vrienden* en *Waar ik vaak kom*. Plus vorige en volgende plek met twee pijltjes. | hoog | S | M9, M11 |
| ⬜ | **Plekkaartje in de Plattegrond** | Een i-knop bij elke plek met een plaatje, eigenaar, sinds wanneer, aantal bezoekers en of je er mag ruilen, zonder dat je erheen hoeft. Zoeken kan ook op eigenaar en op twee eigen trefwoorden per plek. Het plaatje komt van *Plekfoto* (3.2). | midden | M | M9, Plekfoto |
| ⬜ | **Nu te doen** | Een eigenaar zet zijn plek een of twee uur in een lijst *Nu te doen* in de Plattegrond, met een korte zin en een soort (feest, spel, ruilmarkt, bouwen). Verloopt vanzelf, door het woordfilter, te melden. De snelle variant van het *Prikbord op het Plein* (3.1). | hoog | M | M9, M15 |
| ⬜ | **Deel je plek** | Knop **Link kopiëren** in de plek; de link opent Pixelplein meteen in die plek (na inloggen). | midden | S | M9 |
| ⬜ | **Teruglezen** | Een lade aan de zijkant met de chat van deze plek sinds je binnenkwam, met tijden. Wie even weg was of iets miste, leest het terug, en melden met de juiste regel erbij wordt makkelijker. | hoog | S | M5 |

**Plek aanpassen**

| | Idee | Wat | Waarde | Maat | Leunt op |
|---|---|---|---|---|---|
| ✅ | **Wie mag modereren** | Gebouwd (PR #135), in het tabblad Regels; een bouwer laat andere bouwers met rust. De eigenaar kiest in Plek aanpassen of zijn bouwers ook mogen dempen, wegsturen en bannen. Grote plekken worden zo niet alleen door de eigenaar bewaakt. | hoog | S | M9, M15 |
| ✅ | **Eigen woorden in het filter** | Gebouwd (PR #135): tot 20 woorden, `koek*` vangt ook koekje, alleen de eigenaar ziet de lijst. De eigenaar zet een paar extra woorden op het filter van alleen zijn plek. | midden | S | M15 |
| ✅ | **Stilte in de plek** | Gebouwd (PR #135) als instelling in het tabblad Regels. Knop die de chat voor iedereen zonder bouwrechten even uitzet, voor een uitleg, een quiz of een uitvoering. | midden | S | M15 |
| ✅ | **Ruilen aan of uit** | Gebouwd (PR #135), zonder de tussenstand *alleen met bouwrechten*. Per plek instellen of er geruild mag worden (aan, alleen met bouwrechten, uit). Fijn voor rustige plekken en voor ruilmarkten die zich willen laten zien. | laag | S | M12 |
| ✅ | **Door elkaar lopen** | Gebouwd (PR #135); standaard uit, zoals het altijd was. Instelling of avatars door elkaar heen mogen lopen. Uit maakt spelletjes als tikkertje en doolhoven mogelijk. | midden | S | M1, M9 |
| ✅ | **Muren verbergen en dikte** | Gebouwd (PR #135), in het tabblad Sfeer; rand geen, dun, gewoon of dik. Muren uit (zwevende vloer, mooi voor een eiland of een podium) en een dunnere of dikkere vloerrand. | midden | S | M9 |
| ✅ | **Sfeerlicht** | Gebouwd (PR #135) met gewoon, warm, koel, avond en nacht; disco en onderwater kunnen later. Eén lamp per plek waarmee de eigenaar kleur en helderheid van de hele plek kiest (avond, disco, onderwater). Een kleurfilter over de plek, zonder echte belichting. | hoog | S | M13 |

**Spul**

| | Idee | Wat | Waarde | Maat | Leunt op |
|---|---|---|---|---|---|
| ✅ | **Behang en vloerpatronen** | Naast een kleur ook een patroon voor muur en vloer (strepen, bakstenen, planken, tegels), te koop op de Markt en te kiezen in Plek aanpassen. Een uitzicht achter het raam (stad, zee, bos, sterren) hoort erbij. | hoog | M | M9, M10 |
| ⬜ | **Kraakspul** | Spul dat je samen open krijgt: een spaarpot, ei of kist die na een aantal klikken (ook van bezoekers) openbreekt en iets uit een vaste lijst geeft. De pinata werkt al zo, maar zonder beloning. | hoog | M | M13, M10 |
| ⬜ | **Inruilautomaat** | Stop vijf stuks spul dat je niet meer wilt erin en krijg één willekeurig ander stuk terug, soms iets zeldzaams. Haalt spul uit de economie en past bij *Zeldzaam spul* (3.3). | midden | M | M10, Zeldzaam spul |
| ⬜ | **Knutselbank** | Combineer spul volgens een recept tot iets nieuws (een bank en een kussen worden een luxe bank). Recepten om te ontdekken, ook als dagopdracht. | midden | M | M10 |
| ✅ | **Beker met tekst** | Gebouwd als *Trofee* (zie bij Spul), zonder schildje; graveren gaat na het neerzetten in plaats van bij het kopen. Een beker of schildje waarop je bij het kopen een korte tekst zet (door het woordfilter); je naam en de datum staan er vanzelf bij. Voor wie een wedstrijd in zijn plek houdt. | midden | S | M10, M15 |
| ✅ | **Schaatsijs** | Gebouwd: zie *Schaatsijs* bij Spul. Een vloertegel waarop je doorglijdt tot je iets raakt, en een schaatsbaan in de reeks Winter. Maakt glijpuzzels en een ijsbaan mogelijk; hergebruikt het glijden van het rolpad. | midden | M | rolpad, reeks Winter |
| ✅ | **Voetbal in je plek** | Gebouwd: zie *Voetbal* bij Spul. Een bal die een tegel verder rolt als je ertegenaan loopt, en het voetbaldoel telt de goals. Spelers maken zelf een veldje. | midden | M | reeks Sport |

**Knopen, opdrachten en spellen**

| | Idee | Wat | Waarde | Maat | Leunt op |
|---|---|---|---|---|---|
| ✅ | **Spaarpad** | Gebouwd (PR #133), met een Winterpad in december. Een pad met stappen voor nieuwe spelers: elke opdracht heeft niveaus (1, 5, 20 plekken bezocht; 1, 10, 50 keer gepraat), elke stap geeft punten, en langs een balk liggen beloningen (spul, Knopen). Werkt als rondleiding en als reden om terug te komen; de opdrachten uit de dagopdrachten zijn de basis. | hoog | M | dagopdrachten, Rondleiding |
| ✅ | **Wat je verdiende** | Eén venster met al je verdiensten per bron (aanwezig, dagopdrachten, spellen, dagelijkse beloning) en **Ophalen**. Gebouwd zonder Ophalen, omdat Knopen er al vanzelf bij komen (PR #130). Laat zien waar Knopen vandaan komen en vult het gat *Knopengeschiedenis in beeld* (hoofdstuk 2). | midden | S | M10 |
| ⬜ | **Niveau** | Een niveau met een balkje op je visitekaartje dat groeit met wat je doet (spelen, bouwen, pluimen krijgen). Alleen voor de show, geen voordelen. | midden | M | Spaarpad of Stempelkaart |
| ⬜ | **Seizoensmunt** | Bob koos op 9 december voor een seizoenspad zonder eigen munt (gebouwd met het Spaarpad, PR #133); dit idee blijft liggen. Een tweede, tijdelijke munt (bijvoorbeeld sneeuwvlokjes in december) die je alleen met seizoensopdrachten verdient en in de Markt inwisselt voor seizoensspul. Na het seizoen kun je het spul niet meer krijgen, wel houden. Kan zonder echt geld en past bij *Zeldzaam spul*. | midden | M | M10, dagopdrachten |
| ⬜ | **Sneeuwbalslag** | Een teamspel in de Speelhal: raap sneeuwballen op, gooi in een rechte lijn, wie geraakt is staat even bevroren. Laatste team met spelers wint. | midden | L | M14 |
| ⬜ | **Ranglijst met jouw plek** | Bij elke ranglijst (3.5) ook je eigen plaats onderaan, ook als je niet in de top tien staat. | laag | S | Ranglijst |

**Kleine dingen in beeld**

| | Idee | Wat | Waarde | Maat | Leunt op |
|---|---|---|---|---|---|
| ⬜ | **Zinnetjes op het laadscherm** | Onder de laadbalk wisselt een grappige zin ("De vissen worden gevoerd…"), uit de teksttabel. | laag | S | laadscherm |
| ⬜ | **Nieuws op het Plein** | Bij binnenkomst een klein venster met twee of drie tegels: een nieuwe reeks in de Markt, een spel van de week, wat er net gebouwd is. Wegklikken onthoudt het tot er iets nieuws is. | midden | S | M10 |

---

## 4. Voorstel voor de volgende stappen

Een volgorde die eerst de gaten dicht en daarna spelers langer laat blijven:

1. **Beeldstijl afmaken**: Grote koppen staat (PR #19), alle meubels staan in het spel en de UI-panelen gebruiken de UI-kit. Hoekig is de standaard, rond blijft als keuze. Nog te doen: titelbalken met icoon voor de overige vensters (nu alleen de Markt). De tekstballonnen zijn klaar (chatwolkjes).
2. **Kleine gaten**: klaar. Fluisteren in de client (PR #21); plek verwijderen, wachtwoord wijzigen, account verwijderen en aanbellen (PR #22).
3. ~~**Uitnodigen**~~: klaar (PR #92).
4. **Dagopdrachten en een spulreeks**: een reden om terug te komen en iets om Knopen aan uit te geven. Dagopdrachten zijn klaar (PR #91).
5. ~~**Telefoon en tablet**~~: klaar (PR #35). Getest in een nagebootste telefoon (Chromium), nog niet op een echt toestel.
6. **Schakelaars**: spelers bouwen zelf spellen; de grootste stap, en wat het spel lang leuk houdt. Eigen plattegrond tekenen staat al (PR #37).

**Top vijf uit de rondgang van 9 december** (zie 3.8), allemaal klein of middelgroot en zonder nieuwe afhankelijkheden:

1. ✅ **Ingerichte eerste plek** (S): een nieuwe speler heeft meteen iets van zichzelf. Gebouwd in PR #128.
2. **Pluim geven** (S): een dagelijks, positief gebaar tussen spelers, met een teller op het kaartje.
3. ~~**Meer lijsten in de Plattegrond en Zomaar ergens heen**~~: klaar (PR #126).
4. ~~**Spaarpad**~~ (M): klaar (PR #133), met een Winterpad in december.
5. **Teruglezen** (S): de chat van de plek terugzien, ook handig bij melden.
