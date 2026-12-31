<p align="center"><img src="assets/logo.png" width="96" alt="Logo von Lumen CAD"></p>
<h1 align="center">Lumen CAD</h1>
<p align="center">Elektroinstallationspläne und Schemas zeichnen, mit Symbolen für die Schweiz und Kroatien.<br>In Rust, quelloffen, offline, eine einzige .exe ohne Installation.</p>

![Plan mit Schaltern, Leuchten und Leitungen](docs/bilder/zeichnen.png)

## Was es kann

**Plan**
- Grundriss hinterlegen: DWG, DXF, PDF, JPG, PNG. Der Massstab wird bei PDFs im Plan gesucht und lässt sich an einer bekannten Strecke ausrichten.
- Oder selbst zeichnen: Räume mit genauem Innenmass, Wände, Türen, Fenster, Masse, Texte
- Über 100 Symbole für Licht, Kraft, Apparate, Heizung, Telematik, Sonnerie, Brand- und Einbruchschutz. An Wänden drehen sie sich von selbst richtig.
- Leuchten verteilen: Raum anpeilen, Rechteck oder Linie wählen, Anzahl oder Raster vorgeben, auf Wunsch gleich verdrahtet
- Schriftgrösse von Bezeichnung, Stromkreis und Typ einstellbar, fürs ganze Projekt (Ebenen) oder einzeln (Eigenschaften)
- Apparate bezeichnen: Namen selbst schreiben (z. B. `L1`), beim Setzen, Verteilen und Kopieren zählt er weiter. Vorhandene lassen sich auswählen und durchnummerieren.
- Leitungen von Symbol zu Symbol, nach Verlegeart gestrichelt (Decke, Boden, Wand, Hohldecke, Trasse, Kanal). Sie wandern mit, wenn ein Symbol verschoben wird.
- Bauherrenansicht: ohne Leitungen, mit Namen statt Kürzeln

**Schweiz oder Kroatien**
- Über 160 Symbole mit kroatischen Namen, nach einem kroatischen Projekt und den Tafeln „Elektrotehnički simboli“ der Tehnička enciklopedija (LZMK), selbst gezeichnet
- Umschalten unten rechts: Symbole, Farben, Kabel, Legende, Plankopf und Materialliste wechseln mit, gesetzte Symbole werden getauscht
- Farben je Gewerk frei wählbar oder alles schwarz

**Schema**
- Rund 70 Symbole, ein- und allpolig, dazu Netzwerk
- Einspeisung und 16 Strompfade mit einem Klick; Pfadnummern zählen von selbst, volle Blätter führen auf dem nächsten weiter

**Ausgabe**
- PDF im Massstab, A4 bis A0, mit Plankopf und automatischer Legende
- DXF: Symbole als Blöcke, jedes Gewerk auf eigener Ebene
- Materialliste (CSV für Excel) mit Kabellängen samt der senkrechten Stücke und einem Zuschlag
- Apparateliste (CSV) mit Bezeichnung, Typ, Stromkreis und Höhe; im Programm springt ein Klick zum Apparat

| | |
|---|---|
| ![Einpoliges Schema einer Unterverteilung](docs/bilder/schema.png) | ![Materialliste neben dem Plan](docs/bilder/material.png) |
| **Schema** aus fertigen Strompfaden | **Material** wird laufend gezählt |

## Starten

Die ZIP-Datei der [neuesten Version](https://github.com/Brgic/Lumen_CAD/releases/latest) herunterladen, entpacken und `LumenCAD.exe` öffnen (Windows 10 oder 11, 64 Bit). Die Datei ist nicht signiert: Fragt Windows nach, auf „Weitere Informationen“ und „Trotzdem ausführen“ klicken. Zum Kennenlernen „Beispiel ansehen“ wählen.

## Bedienung

| | |
|---|---|
| Mausrad | zoomen |
| rechte Taste halten | Plan verschieben (Touchpad: Leertaste und linke Taste) |
| V E L Q W T M | Auswahl, Verteilen, Leitung, Raum, Wand, Text, Mass |
| R, S | drehen, spiegeln |
| Zahl und Enter | genaue Länge in Metern, beim Raum z. B. `4.2x3.5` |
| Umschalt | frei setzen, ohne Wand und Flucht |
| F1 | alle Tasten |

Rechtsklick auf ein Symbol links legt es zu den Favoriten.

## Bitte beachten

Absicherungen, Querschnitte und Kabellängen sind Ausgangswerte zum Anpassen. Das Programm prüft nichts nach NIN; dafür ist die Fachperson verantwortlich. Die Symbole sind nach verbreiteten Schweizer Plänen selbst gezeichnet, nicht aus der Norm kopiert.

## Technik

- `crates/core`: Projekt, Symbole, Legende, Material, PDF (krilla) und DXF (acadrust), ohne Oberfläche testbar
- `crates/app`: Oberfläche mit egui
- `crates/arch-core`, `crates/arch-gpu`: Lesen und Zeichnen der Architektenpläne, übernommen aus [Lumen Arch](https://github.com/Brgic/Lumen_Arch_Windows)
- Ein neues Symbol ist eine Zeile in `crates/core/src/symbols.rs`
- Projektdatei `.lumencad`: ein ZIP mit lesbarem JSON und den hinterlegten Plänen

```
cargo test --release -p lumen-cad-core
cargo run --release -p lumen-cad
cargo run --release -p lumen-cad-core --example beispiel ausgabe   # Beispiel als PDF, DXF, CSV und alle Symbole
```

Das Programm geht nie ins Internet; das prüft der Windows-Build an der fertigen .exe.

Lizenz: MIT. Bibliotheken in `LIZENZEN.txt`.
