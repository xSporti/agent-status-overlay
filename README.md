# agent-status

Overlay für Windows: zeigt den Status aller Claude-Code-Sitzungen (VS Code, CLI, Desktop) und
beantwortet Freigaben, Fragen und Pläne per Klick. Aufbau und Entscheidungen: [PLAN.md](PLAN.md). Aussehen: [STYLE.md](STYLE.md).

## Einrichten

```powershell
cargo build --release
.\target\release\agent-status.exe install     # trägt den Hook in ~/.claude/settings.json ein, mit Backup
.\target\release\agent-status-overlay.exe     # startet das Overlay
```

Der Hook zeigt auf die exe, mit der `install` lief. Nach einem Umzug `install` erneut ausführen.
Entfernen: `agent-status.exe uninstall`.

Autostart: Wert `agent-status` mit dem Pfad des Overlays unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

## Verhalten

- Sichtbar, solange eine Sitzung arbeitet, wartet oder in den letzten 24 Stunden fertig wurde.
- Laufende Sitzungen zeigen Auftrag, letzte Aussage von Claude und den aktuellen Schritt, fertige das Ergebnis.
- Endet die Antwort mit einer Frage, steht die Sitzung als `Rückfrage` in Orange da.
- Oben stehen das 5-Stunden- und das Wochenlimit mit Zeit bis zum Reset, in jeder Karte die Kontextgröße des Chats.
  Ab 75 % werden sie orange, ab 90 % rot.
- Braucht eine Sitzung eine Eingabe, ist die ganze Karte orange. Rückfragen und fertige Sitzungen werden nach
  30 Minuten grau und zählen nicht mehr als wartend. Offene Freigaben bleiben orange.
- Zwei leise Töne melden, dass eine Sitzung eine Eingabe braucht, ein einzelner Ton, dass sie fertig ist.
  Der Lautsprecher neben dem Monitor-Symbol schaltet sie aus und ein.
- `Erledigt` listet fertige Sitzungen, auch geschlossene. Klick zeigt das ganze Ergebnis, `Leeren` räumt auf.
  Ist nur noch Erledigtes da, klappt das Overlay zur Leiste ein.
- Ohne laufendes Overlay fragt Claude wie gewohnt in VS Code.
- VS Code und Overlay zeigen dieselbe Anfrage. Die erste Antwort gilt.
- Leiste ziehen verschiebt das Fenster, `Monitor` wechselt den Bildschirm. Beides wird gespeichert.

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

Die erledigten Sitzungen liegen daneben in `history.json`, mit Auftrag und Anfang der letzten Antwort.

## Tests

```powershell
cargo test             # Logik, Pipe und UI ohne Fenster
python tests/e2e.py    # gegen echtes Claude Code, verbraucht wenige Haiku-Tokens
```
