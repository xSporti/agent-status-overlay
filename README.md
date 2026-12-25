# agent-status

Overlay für Windows: zeigt den Status aller Claude-Code-Sitzungen (VS Code, CLI, Desktop) und
beantwortet Freigaben, Fragen und Pläne per Klick. Aufbau und Entscheidungen: [PLAN.md](PLAN.md). Aussehen: [STYLE.md](STYLE.md).

## Voraussetzungen

- Windows 10 oder 11
- [Claude Code](https://claude.com/claude-code), angemeldet (VS-Code-Erweiterung, CLI oder Desktop)
- [Git](https://git-scm.com/download/win)
- [Rust](https://rustup.rs) (aktuelle stabile Version, MSVC-Toolchain). Fehlen die Visual Studio Build Tools mit
  `Desktopentwicklung mit C++`, bietet `rustup-init` die Installation an.

Fertige Downloads gibt es nicht, du baust selbst.

## Einrichten

Alle Befehle in PowerShell.

**1. Holen und bauen**

```powershell
git clone https://github.com/xSporti/agent-status-overlay.git
cd agent-status-overlay
cargo build --release
```

**2. An einen festen Ort kopieren**

So kannst du den Quellordner später verschieben oder `cargo clean` ausführen, ohne dass etwas kaputtgeht.

```powershell
$ziel = "$env:LOCALAPPDATA\Programs\agent-status"
New-Item -ItemType Directory -Force $ziel | Out-Null
Copy-Item target\release\agent-status.exe, target\release\agent-status-overlay.exe $ziel
```

**3. Hook eintragen und starten**

```powershell
& "$ziel\agent-status.exe" install
& "$ziel\agent-status-overlay.exe"
```

`install` trägt den Hook für Freigaben in `~/.claude/settings.json` ein (vorhandene Datei wird vorher gesichert) und
legt den Startmenü-Eintrag `agent-status` an. Beides zeigt auf den Ordner der exe, mit der `install` lief.

**4. Autostart einschalten**

```powershell
Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status -Value "`"$ziel\agent-status-overlay.exe`""
```

Ab der nächsten Anmeldung startet das Overlay von selbst. Wieder ausschalten:

```powershell
Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status
```

**5. Prüfen**

Starte eine neue Claude-Code-Sitzung und gib ihr einen Auftrag. Das Overlay erscheint und zeigt sie an.
Solange keine Sitzung läuft, bleibt es unsichtbar. Das Tray-Symbol (eventuell hinter dem Pfeil `^`) zeigt es trotzdem.

Das Overlay liegt standardmäßig auf `\\.\DISPLAY2`, ohne diesen auf einem anderen Nebenmonitor, sonst auf dem
einzigen Monitor. Mit den Pfeilen `‹` und `›` oder durch Ziehen verschiebst du es.

## Aktualisieren

Zuerst das Overlay über das Tray-Symbol beenden (Rechtsklick, `Beenden`), sonst lässt sich die exe nicht
überschreiben. Dann im Quellordner:

```powershell
git pull
cargo build --release
$ziel = "$env:LOCALAPPDATA\Programs\agent-status"
Copy-Item target\release\agent-status.exe, target\release\agent-status-overlay.exe $ziel
& "$ziel\agent-status.exe" install
& "$ziel\agent-status-overlay.exe"
```

## Entfernen

Overlay über das Tray-Symbol beenden, dann:

```powershell
$ziel = "$env:LOCALAPPDATA\Programs\agent-status"
& "$ziel\agent-status.exe" uninstall   # Hook und Startmenü-Eintrag
Remove-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name agent-status
Remove-Item -Recurse $ziel
Remove-Item -Recurse "$env:APPDATA\agent-status"   # Einstellungen und Verlauf
```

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

## Lizenz

[PolyForm Noncommercial 1.0.0](LICENSE.md): Nutzen, ändern und weitergeben ist für nicht-kommerzielle Zwecke erlaubt, kommerziell nicht.
