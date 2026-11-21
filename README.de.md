# DCS Map Viewer

[English](README.md) · **Deutsch**

Eine Karte jeder DCS-World-Map, die auf deinem Rechner installiert ist, mit fertigen Flugplatzkarten für jeden
Flugplatz, fürs Kneeboard oder zum Ausdrucken.

Der Viewer liest die Terrain-Dateien deiner eigenen DCS-Installation. Er braucht keine Internetverbindung, keine
DCS-Mission und keine zusätzlichen Programme und ändert nichts an DCS. DCS muss dafür nicht laufen.

## Was er kann

**Karten ansehen**
- Jede installierte Map in vier Ansichten: Landnutzung, Karte des Missionseditors, topografische Karte mit
  Höhenlinien und Kartenstil.
- Ebenen zum Ein- und Ausschalten: Straßen, Bahnlinien, Gewässer, Grenzen, Stromleitungen, MGRS-Gitter,
  Ortsnamen, Funkfeuer.
- Die Flugplätze als Symbole wie auf einer Übersichtskarte. Beim Hineinzoomen erscheint der Flugplatz selbst:
  Pisten mit Kennungen, Rollwege, Gebäude und die Nummern der Parkpositionen.
- Mit der Maus über einem Flugplatz: Name, Höhe, Pisten und Frequenzen. Ein Klick öffnet die Infobox mit seinen
  Karten.
- Suche (Strg+F) nach Name, ICAO-Code oder Ortsname.
- Oberfläche auf Deutsch oder Englisch (*Einstellungen*), sofort umgeschaltet; anfangs in der Sprache von Windows.
- Cursorposition in Breite/Länge und DCS-Koordinaten. Messen (M): Entfernung in km und NM mit Kurs.

**Flugplatzkarten**
- Für jeden Flugplatz im Stil der offiziellen DCS-Karten: eine Flugplatzkarte (GND) mit Rollwegen,
  Haltepunkten, Pistenkursen und verfügbaren Längen, dazu Parkpositionsblätter (PAR) mit jeder Standnummer.
- Jahr wählbar: Die Missweisung und die magnetischen Pistenkurse richten sich danach, wie in einer DCS-Mission
  dieses Datums.
- Filter nach Flugplatzart (Flughäfen, Graspisten, Hubschrauberlandeplätze …).
- **Export** eines oder vieler Flugplätze auf einmal als PNG, SVG oder PDF. Ein PDF einer ganzen Map beginnt mit
  einer Übersichtsseite, auf der jeder Flugplatz zu seinen Karten verlinkt.

Beim ersten Öffnen einer Map werden die Karten im Hintergrund gezeichnet; ein Fortschrittsbalken zeigt den Stand.
Danach sind sie sofort da und werden erst nach einem DCS-Update neu gezeichnet.

## Erste Schritte

1. Ordner entpacken und `dcs-map-viewer.exe` starten.
2. Der Viewer findet deine DCS-Installation selbst. Falls nicht, stelle sie unter *Einstellungen* ein.
3. Eine Map wählen. Das erste Öffnen dauert eine Weile (die Flugplätze werden gelesen und die Karten gezeichnet),
   danach geht es schnell.

Seine Daten (Einstellungen, gelesene Flugplätze, gezeichnete Karten) legt der Viewer neben der exe ab, oder in
`%LOCALAPPDATA%\DCS Map Viewer`, wenn dieser Ordner nicht beschreibbar ist. *Einstellungen* zeigt, wo, und
erlaubt, ihn zu verschieben.

## Kommandozeile

Der Viewer kann auch direkt an einer Stelle öffnen:

```
dcs-map-viewer.exe --map GermanyColdWar --ll 53.630,9.988 --zoom 12 --style memap --layers water,roads,borders,navaids
```

| Option | Bedeutung |
|---|---|
| `--map` | Name des Terrain-Ordners |
| `--ll <lat>,<lon>` oder `--center <x>,<z>` | Kartenmitte (Breite/Länge oder DCS-Koordinaten in Metern) |
| `--zoom <n>` | Zoomstufe, 0 = 8192 m/px … 15 = 0,25 m/px |
| `--style` | `landuse`, `memap`, `topo`, `chart` |
| `--layers` | Liste mit Kommas: `water`, `towns`, `power`, `rail`, `roads`, `borders`, `mgrs`, `lines`, `placenames`, `navaids` |

## Aus dem Quellcode bauen

Benötigt Rust und Node.js:

```powershell
npm install
npm run dev
```

Hinweise für Entwickler stehen in `AGENTS.md` (englisch), offene Punkte in `TODO.md`.
