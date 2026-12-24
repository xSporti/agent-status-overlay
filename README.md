# agent-status

Overlay für Windows: zeigt den Status aller Claude-Code-Sitzungen (VS Code, CLI, Desktop) und
beantwortet Freigaben, Fragen und Pläne per Klick. Aufbau und Entscheidungen: [PLAN.md](PLAN.md). Aussehen: [STYLE.md](STYLE.md).

## Einrichten

```powershell
cargo build --release
.\target\release\agent-status.exe install     # Hook in ~/.claude/settings.json (mit Backup) und Startmenü-Eintrag
.\target\release\agent-status-overlay.exe     # startet das Overlay
```

Danach startet das Overlay auch über `agent-status` im Startmenü. Läuft es schon, wird es angezeigt.

Hook und Startmenü-Eintrag zeigen auf den Ordner der exe, mit der `install` lief. Nach einem Umzug `install` erneut ausführen.
Entfernen: `agent-status.exe uninstall`.

Autostart: Wert `agent-status` mit dem Pfad des Overlays unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## Verhalten

- Das Tray-Symbol zeigt oder versteckt das Overlay per Linksklick, auch wenn keine Sitzung läuft.
  Rechtsklick: `Anzeigen`/`Verstecken` und `Beenden`. Windows legt neue Symbole zuerst hinter den Pfeil `^`.
- Verstecktes bleibt versteckt, bis du es wieder anzeigst. Töne kommen weiter.
- Sonst sichtbar, solange eine Sitzung arbeitet, wartet oder in den letzten 24 Stunden fertig wurde.
- Jede Sitzung zeigt Titel, Alter und eine Zeile: den aktuellen Schritt oder das Ergebnis.
  Klick klappt die letzten Schritte, deinen Auftrag, Projekt und Kontextgröße auf.
- Endet die Antwort mit einer Frage, steht die Sitzung als `Rückfrage` in Orange da.
- Die Ringe oben zeigen links das 5-Stunden- und rechts das Wochenlimit in Prozent. Maus darüber zeigt Name und Zeit
  bis zum Reset. Ab 75 % werden sie orange, ab 90 % rot. Daneben: wie viele Sitzungen warten, arbeiten und fertig sind.
- Braucht eine Sitzung eine Eingabe, ist die ganze Karte orange. Rückfragen und fertige Sitzungen werden nach
  30 Minuten grau und zählen nicht mehr als wartend. Offene Freigaben bleiben orange.
- Zwei leise Töne melden, dass eine Sitzung eine Eingabe braucht, ein einzelner Ton, dass sie fertig ist.
  Der Lautsprecher schaltet sie aus und ein.
- `Erledigt` listet fertige Sitzungen, auch geschlossene. `Leeren` räumt auf.
  Ist nur noch Erledigtes da, klappt das Overlay zur Leiste ein.
- Ohne laufendes Overlay fragt Claude wie gewohnt in VS Code.
- VS Code und Overlay zeigen dieselbe Anfrage. Die erste Antwort gilt.
- Leiste ziehen verschiebt das Fenster, die Pfeile `‹` und `›` schieben es auf den Monitor links oder rechts. Beides wird gespeichert.

Einstellungen: `%APPDATA%\agent-status\config.json`

| Feld | Bedeutung | Standard |
|---|---|---|
| `display` | Nummer aus `\\.\DISPLAY<n>` | 2 |
| `right`, `top` | Abstand vom rechten und oberen Rand in Pixeln | 16 |
| `finished_minutes` | Wie lange fertige Sitzungen eine volle Karte behalten | 10 |
| `done_hours` | Wie lange sie, ab dem Ende gerechnet, unter `Erledigt` stehen | 24 |
| `highlight_minutes` | Wie lange Rückfragen und Fertiges farbig bleiben | 30 |
| `usage_minutes` | Abstand, in dem die Limits abgefragt werden, solange etwas läuft (sonst sechsmal so lang). `0` schaltet ab | 5 |
| `sound` | Töne an oder aus | `true` |

Die Limits holt Claude Code selbst: Das Overlay ruft `claude -p /usage` auf (kostet keine Tokens) und liest danach
den Zwischenspeicher in `~/.claude.json`. Anmeldedaten fasst es nicht an. Würde der Aufruf je eine Modellanfrage
auslösen, stellt das Overlay ihn bis zum Neustart ein.

Die erledigten Sitzungen liegen daneben in `history.json`, mit Auftrag, Anfang der letzten Antwort und den letzten
Schritten (Beschreibungen, sonst auch Befehle).

## Tests

```powershell
cargo test             # Logik, Pipe und UI ohne Fenster
python tests/e2e.py    # gegen echtes Claude Code, verbraucht wenige Haiku-Tokens
```
