# Prüfbericht: Flugplatz-Presets und Straßenstrecken

## Bestand der lokalen DCS-Installation

Lesender Abgleich der `.rn5`-Dateinamen in `Mods/terrains/<Karte>/AirfieldsTaxiways`
mit den mitgelieferten Presets. Wie im Viewer wird der interne Name zuerst über
`names` aufgelöst; ohne Eintrag gilt der Dateiname ohne Endung. Anschließend
wird der Anzeigename in `icao` und `highway` nachgeschlagen.

| Terrain | RN5-Netze | `icao`-Eintrag | `highway`-Eintrag | Ohne Kennung im Preset |
|---|---:|---:|---:|---:|
| Caucasus | 21 | 21 | 0 | 0 |
| GermanyColdWar | 227 | 78 | 7 | 142 |
| Kola | 37 | 35 | 2 | 0 |
| MarianaIslands | 8 | 0 | 0 | 8 |
| MarianasWWII | 11 | 0 | 0 | 11 |
| Nevada | 17 | 17 | 0 | 0 |
| PersianGulf | 30 | 30 | 0 | 0 |
| Syria | 225 | 73 | 0 | 152 |
| **Gesamt** | **576** | **254** | **9** | **313** |

`icao` bezeichnet hier das Preset-Feld, nicht zwingend eine amtliche Kennung.
Ein RN5-Netz ist nicht automatisch ein Flugplatz mit Landebahn: Auch
Hubschrauberplätze werden mitgezählt. Der Abgleich prüft Dateinamen, nicht
die Lesbarkeit oder Geometrie jedes Netzes. `MarianasWWII` hat kein
mitgeliefertes Preset; das ist eine Abdeckungslücke, kein nachgewiesener Typfehler.

## Befunde

- **Kola, Vuojarvi (`BAS100`):** Im Preset schon vorher unter `highway`; die
  fehlende Einstufung war ein Viewer-Fehler. Das Preset braucht dafür keine
  weitere Änderung.
- **Kola, Hosio:** Der alte Preset-Hinweis dokumentierte `XFHO` als erfunden.
  Die [finnische Luftwaffe](https://ilmavoimat.fi/en/-/baana-20-to-bring-f/a-18s-to-a-highway-strip-in-lapland)
  bestätigt die Straßenlandebahn in Hosio auf der Regionalstraße 924.
  Im Quell-Preset steht nun `highway: RV924`; das ist eine Anzeigekennung,
  kein ICAO-Code.
- **GermanyColdWar:** Alle sieben vorhandenen `highway`-Einträge finden ein
  RN5-Netz: Adelsheim, Perwenitz, Sittensen, Sprendlingen, Thurland, Zollschen
  und Tagra. Ihre Kennungen passten bereits zur bisherigen Präfixregel.
- **Suchtreffer ohne Straßenbeleg:** `Pagan_Airstrip` (beide Marianas-Karten),
  `Charon_Kanoa_Strip` und `Marpi_Point_Strip` (WWII) sowie
  `PahuteMesaAirstrip` (Nevada). „Strip“ allein belegt keine Straßenlandebahn;
  daraus folgt keine Preset-Änderung.

Kein `icao`- oder `highway`-Eintrag blieb ohne passenden RN5-Anzeigenamen.
Die Dateinamensuche nach Straßenbezeichnungen lieferte außer den Kola-Fällen
keinen weiteren eindeutigen Treffer. Das schließt falsch oder gar nicht
klassifizierte Plätze mit neutralen Namen nicht aus.

## Nächster Prüfschritt

RN5-Netze mit Landebahn herausfiltern und ihre Bahngeometrie mit dem DCS-Straßennetz
vergleichen. Nur längere Überlappungen entlang der Bahn als Kandidaten melden;
einzelne Kreuzungen oder parallele Straßen reichen nicht. Kandidaten anhand
der DCS-Kartenansicht oder dokumentierter DCS-Plätze bestätigen. Kennung
und Flugplatztyp bei der anschließenden Preset-Prüfung getrennt bewerten.

Bestehende lokale Preset-Kopien haben Vorrang vor den eingebetteten Presets
und werden durch einen Neubau nicht überschrieben.
