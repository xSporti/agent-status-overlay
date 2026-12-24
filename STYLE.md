# Style

Look des Overlays: iOS-Mitteilungen im Dark Mode. Neutrales Graphit, eine Akzentfarbe, dezentes Glas.
Die Werte stehen in [theme.rs](crates/overlay/src/theme.rs). Weichen Code und dieses Dokument ab, gilt der Code,
und das Dokument wird angepasst.

## Prinzipien

1. **Ruhig.** Farbe trägt Bedeutung, nie Dekoration. Keine Farbverläufe, kein Glow, keine bunten Flächen.
2. **Nur was den Nutzer braucht, fällt auf.** Orange heißt „du bist dran“, rot heißt „gleich ist Schluss“.
   Nach 30 Minuten verlieren Rückfragen und Fertiges ihre Farbe. Offene Freigaben behalten sie.
3. **Eine Hauptaktion.** Pro Anfrage gibt es genau einen blauen Button. Alles andere ist grau.
4. **Lesbar vor schick.** Text hat mindestens 4,5:1 Kontrast, auch über einem weißen Desktop.
5. **Still.** Keine Daueranimation. Das Overlay liegt neben der Arbeit, nicht darüber.

## Farben

Flächen sind weiße oder schwarze Schleier. So passen sie auf Glas und auf den deckenden Hintergrund.

| Token | Wert | Verwendung |
|---|---|---|
| `GLASS` | `#1C1C1E`, 86 % | Fenster über dem weichgezeichneten Desktop |
| `SOLID` | `#1C1C1E` | Fenster, wenn Windows keinen Blur anbietet |
| `CARD` | Weiß, 7 % | Karte |
| `EDGE` | Weiß, 9 % | Lichtkante der Karte, 1 px |
| `FILL` | Weiß, 11 % | graue Buttons, Auswahlzeilen, Icon-Buttons |
| `FILL_HOVER`, `FILL_PRESSED` | Weiß, 14 % und 7 % | Maus darüber, gedrückt |
| `INSET` | Schwarz, 28 % | Eingabefelder, Befehle, Pläne |
| `TEXT` | `#F5F5F7` | Titel und Inhalt |
| `MUTED` | `#BEBEC4` | Nebeninfos auf Fenster, Karte und `INSET` |
| `MUTED_ON_FILL` | `#E4E4E9` | Nebeninfos auf `FILL` |
| `ACCENT` | `#0A6CE0` | Hauptbutton, Haken. Dunkler als das iOS-Blau, damit weiße Schrift lesbar bleibt |
| `LINK` | `#84C1FF` | Links, Fokusring |
| `WAITING` | `#FFB340` | wartet und Rückfrage: Punkt und Text |
| `ALERT`, `ALERT_EDGE` | Orange, 15 % und 63 % | Fläche und Rand einer Karte, die eine Eingabe braucht |
| `CRITICAL`, `CRITICAL_FILL` | `#FFADA6`, `#FF453A` | Text und Ring ab 90 % |
| `WORKING` | `#409CFF` | arbeitet: offener Kreis. Limit-Ring im normalen Bereich |
| `FINISHED` | `#30D158` | fertig: nur Punkt |

## Schrift

Segoe UI, für Titel und Buttons Segoe UI Semibold. SF Pro ist für Windows nicht lizenziert.
Befehle und Pläne stehen in der Monospace-Schrift von egui.

| Token | Größe | Verwendung |
|---|---|---|
| `SIZE_BODY` | 13 | Titel, Fragen, Buttons, Felder |
| `SIZE_SMALL` | 11,5 | Vorschau, Historie, Beschreibungen, Befehle |
| `SIZE_GAUGE` | 10,5 | Zahl im Limit-Ring |

## Maße

| Token | Wert |
|---|---|
| `RADIUS_CARD` | 16 |
| `RADIUS_CONTROL` | 10, für Buttons, Felder, Auswahlzeilen und `INSET`-Flächen |
| `WINDOW_MARGIN`, `CARD_MARGIN` | 10 und 14 |
| `CARD_GAP`, `SECTION_GAP` | 8 zwischen Karten, 6 zusätzlich zwischen Abschnitten |
| `CONTROL_HEIGHT` | 34, Mindesthöhe von Buttons und Auswahlzeilen |
| `ICON_SIZE`, `GAUGE_SIZE` | 24 und 30 |
| `MARK_SIZE` | 8, Statuszeichen und Spalte der Historie |

Das Fenster ist 400 breit. Seine runden Ecken und den Schatten zeichnet Windows.

## Bausteine

Neue Oberfläche nutzt diese Funktionen aus `theme.rs`, statt eigene Farben oder Radien zu setzen.

| Funktion | Regel |
|---|---|
| `level`, `gauge` | Farbe und Ring mit Zahl für Limits: normal, ab 75 % orange, ab 90 % rot. Name und Reset im Tooltip |
| `card` | Eine Karte pro Sitzung. `alert` nur, wenn der Nutzer dran ist. Keine Karte in einer Karte |
| `button` | `main` nur für die Hauptaktion. Sie steht links, „Ablehnen“ rechts, beide gleich breit |
| `choice` | Ganze Zeile klickbar, Haken rechts. Gleiches Aussehen für Einzel- und Mehrfachauswahl |
| `field` | Einzeiliges Eingabefeld mit Hinweistext |
| `icon` | Gezeichnetes Zeichen, 1,5 px Linie. Fläche erst bei Hover. Braucht Namen und Tooltip |
| `mark`, `count` | Statuszeichen: offener Kreis für Laufendes, sonst Punkt. Der Name steht in den Details oder im Tooltip |
| `timeline` | Schritte an einer Linie wie in `git log --graph`, neuester oben, unten offen dein Auftrag |
| `chevron` | Zeigt, dass eine Zeile aufklappt. Den Klick nimmt die ganze Zeile |
| `lines` | Text mit fester Zeilenzahl, danach „…“ |
| `row` | Klickbare Zeile: Kopf jeder Sitzung |
| `strong`, `small` | Semibold-Text und graue Nebeninfo |

## Inhalt

Die Vorschau beantwortet nur: Worum geht es, und was ist jetzt? Alles andere steht hinter einem Klick oder Hover.

- **Sätze statt Rohdaten.** Claudes eigene Worte und Beschreibungen vor Befehlen und Pfaden: „Liest theme.rs“.
- **Vorschau:** Titel, Alter und höchstens eine Zeile. Arbeitet: aktueller Schritt. Fertig: Ergebnis oder offene Frage.
- **Details:** die letzten Schritte, der Auftrag, dann Status, Projekt, Programm und Kontext. Nur eine Sitzung ist offen.
- **Erledigt:** nur Titel und Alter. Eine Zeile mehr, solange eine Rückfrage frisch ist.
- **Freigaben kürzen nie.** Was der Nutzer erlaubt, steht vollständig da. Claudes Beschreibung ergänzt es nur.

## Ton

- Zwei Töne aufwärts: Eingabe nötig. Ein Ton: fertig. Mehr Klänge gibt es nicht.
- Leise und kurz, 10 % Lautstärke, unter einer Sekunde. Die Töne entstehen in [sound.rs](crates/overlay/src/sound.rs).
- Ein Ton pro Neuigkeit. Beim Start des Overlays bleibt es still.

## Zustände

- **Hover:** Fläche etwas heller, beim Hauptbutton etwas dunkler.
- **Gedrückt:** Fläche dunkler. Nichts bewegt oder vergrößert sich.
- **Gesperrt:** egui blendet das Element ab. Gilt auch für die 600 ms Klicksperre nach neuen Anfragen.
- **Fokus:** Ring in `LINK`, 1,5 px. Selbst gezeichnete Elemente brauchen ihn auch.

## Glas

Der Blur kommt aus `Window::blur` in [window.rs](crates/overlay/src/window.rs). Der dokumentierte Windows-Effekt
(`DWMWA_SYSTEMBACKDROP_TYPE`) wird deckend, sobald das Fenster inaktiv ist, und das ist hier der Normalfall.
Deshalb nutzt das Overlay das undokumentierte `SetWindowCompositionAttribute`. Fehlt es, gilt `SOLID`.
Nur das Fenster ist Glas. Karten bekommen keinen eigenen Blur.

## Änderungen prüfen

1. `cargo test -p agent-status-overlay` prüft Verhalten und Kontrast. Neue Farbpaare im Test in `theme.rs` ergänzen.
2. `cargo run --example gallery -- <szene>` zeigt Beispieldaten. Szenen: `permission`, `question`, `plan`, `status`.
   Mit dem Zusatz `solid` ohne Blur, mit `open` samt Details der arbeitenden Sitzung.
3. Über hellem und dunklem Hintergrund ansehen.
