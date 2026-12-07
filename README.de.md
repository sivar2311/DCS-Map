# DCS Map Viewer

[English](README.md) · **Deutsch** · [Changelog](CHANGELOG.md)

**[Download](https://github.com/sivar2311/DCS-Map/releases/latest)**

Wo ist der Rollhalt? Wie komme ich von meinem Stellplatz zur Piste? Mit DCS Map Viewer kannst du das vor dem Start nachschauen, ohne DCS zu öffnen.

Wähle eine deiner installierten DCS-Karten, suche nach einem Flugplatz und schau dir Start- und Landebahnen, Rollwege und Stellplätze an. Du kannst Orte nach Namen oder Flugplätze nach ICAO-Kennung suchen und Entfernungen und Richtungen direkt auf der Karte messen.

Die App nutzt die DCS-Kartendaten auf deinem Rechner.

## Flugplatzkarten bearbeiten

Klicke auf die Kartenvorschau, um den Editor zu öffnen.

- **Rollplan (GND):** Blende Rollhalte und ihre Koordinatentabelle aus, wenn du mehr Platz für den Plan möchtest. Ohne Tabelle wird der Flugplatz neu zentriert und größer dargestellt.
- **Stellplatzplan (PAR):** Ergänze eigene Vorfeldnamen, benenne sie um oder lösche sie. Du kannst Beschriftungen auch auf einzelnen Blättern verschieben oder ausblenden. Mit **Reset** stellst du die automatische Beschriftung wieder her.

Der Editor speichert deine Änderungen automatisch und übernimmt sie in Vorschau und Export.

## Flugplatzkarten exportieren

Brauchst du nur den Rollplan für deinen Startplatz oder gleich die Karten für Start, Ziel und Ausweichflugplatz? Du kannst einen einzelnen Flugplatz exportieren oder mehrere auswählen und ihre Karten in einem Durchgang speichern. Je nach Flugplatz kannst du zum Beispiel den Rollplan oder den Stellplatzplan exportieren.

- **PNG fürs DCS-Kneeboard:** Jedes Kartenblatt wird als eigene Bilddatei gespeichert. So kannst du genau die Blätter ins Kneeboard legen, die du im Cockpit dabeihaben möchtest.
- **PDF zum Nachschlagen und Drucken:** Speichere die Karten eines Flugplatzes als PDF. Beim Sammelexport kannst du einzelne PDFs pro Flugplatz oder ein gemeinsames PDF mit den ausgewählten Karten erstellen.
- **Verlinkte PDF-Übersicht:** Für ein ganzes DCS-Gebiet kannst du eine Übersicht erstellen, von der aus du direkt zu den Flugplatzkarten springst.
- **SVG zum Weiterbearbeiten:** Wenn du eine Karte in einem Grafikprogramm bearbeiten willst, kannst du sie auch als Vektordatei speichern.

## Erste Schritte

1. Ordner entpacken und `dcs-map-viewer.exe` starten.
2. Der Viewer findet deine DCS-Installation selbst. Falls nicht, stelle sie unter *Einstellungen* ein.
3. Eine Map wählen. Das erste Öffnen dauert eine Weile (die Flugplätze werden gelesen und die Karten gezeichnet),
   danach geht es schnell.

Seine Daten (Einstellungen, Kartenanpassungen, gelesene Flugplätze, gezeichnete Karten) legt der Viewer neben der exe ab, oder in
`%LOCALAPPDATA%\DCS Map Viewer`, wenn dieser Ordner nicht beschreibbar ist. *Einstellungen* zeigt, wo, und
erlaubt, ihn zu verschieben.

<details>
<summary>Mehr zur Karte und zum Karteneditor</summary>

**Karten ansehen**
- Jede installierte Map in vier Ansichten: Landnutzung, Karte des Missionseditors, topografische Karte mit
  Höhenlinien und Kartenstil.
- **Satellitenansicht** für Terrains mit unterstützten Farb-Clipmaps oder virtuellen Texturen: DCS-eigene Bodentexturen, passend zur
  Zoomstufe. Gröbere Texturen füllen Abdeckungslücken; ohne Bilddaten erscheint die Landnutzung. Straßen und
  Dachmuster können bereits Teil der Textur sein. Auf Zoomstufen 8–10 erscheinen vereinfachte Straßen,
  Bahnstrecken, Waldflächen und Flugplatzbeläge sowie aus Gebäudeplatzierungen abgeleitete Siedlungsflächen.
  Ab Zoomstufe 11 folgen einzelne Gebäude, Bäume und weitere Details. Unterstützte Straßen- und Bahnbrücken
  werden aus ihren originalen texturierten Modellen statt als Dachrechtecke gezeichnet;
   unterstützte moderne und ältere Pisten und Rollwege verwenden originale DCS-Materialtexturen,
  mit nativen Nahaufnahmen bis Zoom 21. Für andere Flugplätze bleibt die vereinfachte Darstellung erhalten.
  Wassereffekte fehlen, und die Ortsflächen der Kartenebenen sind ausgeblendet.
   Verwendet werden die Texturen der Standardjahreszeit; auf Caucasus sind es die virtuellen Sommertexturen.
- **Vektorgelände**: Landnutzungsfarben und dezente Geländeschattierung statt Satelliten-Bodentexturen,
  mit derselben zoomabhängigen Szenerie wie „Satellit“. Auch ohne unterstützte Satellitenbilder verfügbar.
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
- Ein Klick auf ein Vorschaubild im Flugplatz-Infofenster oder in der linken Flugplatzauswahl öffnet den Editor.
  Mit **‹ / ›** blätterst du in der linken Flugplatzauswahl durch alle angehakten Plätze. Ziehen verschiebt das
  Blatt; ein Klick auf die Zoom-Prozentzahl passt es wieder ein.
  Auf GND ist die Koordinatentabelle nur mit eingeblendeten Holding-Point-Markierungen sichtbar.
  Ohne Tabelle wird der Flugplatz neu zentriert und vergrößert, soweit der Kartenrahmen es zulässt.
  Auf PAR lassen sich Vorfeldnamen hinzufügen, umbenennen, löschen oder pro Blatt verschieben oder ausblenden.
  Bei manueller PAR-Beschriftung entfällt die automatische Parkpositionstabelle; die Karte nutzt den freien Platz.
  Übersichtsblätter mit Detailausschnitten behalten ihr Layout, damit vorhandene Beschriftungen nicht verrutschen.
  Änderungen werden automatisch gespeichert und in Vorschau und Export verwendet. **Reset** stellt die automatische PAR-Beschriftung wieder her.

Beim ersten Öffnen einer Map werden die Karten im Hintergrund gezeichnet; ein Fortschrittsbalken zeigt den Stand.
Danach sind sie sofort da. Änderungen an Vorfeldnamen erfordern keine erneute Flugplatzextraktion.

</details>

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
| `--style` | `landuse`, `memap`, `topo`, `chart`, `vectorsat`, `satellite` (wenn verfügbar) |
| `--layers` | Liste mit Kommas: `water`, `towns`, `power`, `rail`, `roads`, `borders`, `mgrs`, `lines`, `placenames`, `navaids` |

## Unter Ubuntu starten

Der native Linux-Viewer liest die Windows-DCS-Installation direkt. Unter WSL wird
`/mnt/c/Programme/DCS World` automatisch gesucht; andere Pfade lassen sich in den *Einstellungen* angeben.
Daten landen standardmäßig in `$XDG_DATA_HOME/dcs-map-viewer`
bzw. `~/.local/share/dcs-map-viewer`. Unter WSL ist eine grafische Umgebung wie WSLg erforderlich.

Mit Rust und Node.js installiert:

```sh
sudo apt update
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev xdg-utils
npm ci
npm run dev
```

`npm run build` erstellt die Release-Binärdatei `src-tauri/target/release/dcs-map-viewer`.
`npm run build -- --bundles deb` erstellt zusätzlich ein Debian-Paket.
Jeder Release-Build über npm bekommt eine neue Version (`JJJJ.MMDD.Build`, mit UTC-Datum und lokalem Zähler),
damit sich ein älteres Paket aktualisieren lässt. Den Ordner `.build-version/` zwischen Builds beibehalten.

## Unter Windows aus dem Quellcode bauen

Benötigt Rust und Node.js:

```powershell
npm install
npm run dev
```

`npm run build` erstellt einen versionierten Windows-Release.

Hinweise für Entwickler stehen in `AGENTS.md` (englisch), offene Punkte in `TODO.md`.
