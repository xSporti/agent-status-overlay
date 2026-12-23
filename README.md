# agent-status

Overlay für Windows: zeigt den Status aller Claude-Code-Sitzungen (VS Code, CLI, Desktop) und
beantwortet Freigaben, Fragen und Pläne per Klick. Aufbau und Entscheidungen: [PLAN.md](PLAN.md).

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

- Sichtbar, solange eine Sitzung arbeitet, wartet oder vor höchstens 10 Minuten fertig wurde.
- Ohne laufendes Overlay fragt Claude wie gewohnt in VS Code.
- VS Code und Overlay zeigen dieselbe Anfrage. Die erste Antwort gilt.
- Leiste ziehen verschiebt das Fenster, `Monitor` wechselt den Bildschirm. Beides wird gespeichert.

Einstellungen: `%APPDATA%\agent-status\config.json`

| Feld | Bedeutung | Standard |
|---|---|---|
| `display` | Nummer aus `\\.\DISPLAY<n>` | 2 |
| `right`, `top` | Abstand vom rechten und oberen Rand in Pixeln | 16 |
| `finished_minutes` | Wie lange fertige Sitzungen sichtbar bleiben | 10 |

## Tests

```powershell
cargo test             # Logik, Pipe und UI ohne Fenster
python tests/e2e.py    # gegen echtes Claude Code, verbraucht wenige Haiku-Tokens
```
