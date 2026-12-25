# agent-status: Tech-Stack und Prozessplan

Overlay für Windows, das den Status aller Claude-Code-Sitzungen (VS Code, CLI, Desktop) zeigt
und Freigaben und Fragen direkt beantwortet.

## Belegte Grundlagen (Claude Code 2.1.355, per Spike geprüft)

| Frage | Ergebnis |
|---|---|
| Woher kommt der Status? | `~/.claude/sessions/<pid>.json`: `busy`, `idle`, `waiting` plus `waitingFor`. Undokumentiert, deshalb tolerant gelesen. |
| Kann ein externes Programm freigeben? | Ja, über den dokumentierten Hook `PermissionRequest`. |
| Blockiert der Hook den Dialog in VS Code? | Nein. Beide laufen parallel, die erste Antwort gilt. Der andere Dialog schließt sich. |
| Kann der Hook `AskUserQuestion` beantworten? | Ja, über `updatedInput.answers`. Mehrfachauswahl wird mit `, ` verbunden. |
| Woher kommen Subagenten? | `projects/<projekt>/<sitzung>/subagents/agent-*.meta.json` (`finished`) und die zugehörige `.jsonl`. |
| Woher kommen die Limits? | `cachedUsageUtilization` in `~/.claude.json`, aufgefrischt durch `claude -p /usage` (0 Modellanfragen). Undokumentiert, deshalb optional. |
| Wie voll ist ein Chat? | `usage` der letzten Antwort im Transkript, gemessen an 400k Tokens (laut `/context`) oder `autoCompactWindow` aus den Settings. |

## Tech-Stack

| Teil | Wahl | Grund |
|---|---|---|
| UI | `eframe`/`egui` (glow) | Eine exe, kein WebView, Always-on-top, headless testbar |
| Fenstersteuerung | `windows-sys` | Anzeigen ohne Fokusklau, Monitorwahl |
| IPC | Named Pipe (`interprocess`) | Lokal, kein Port, kein Token in den Settings |
| Daten | `serde`, `serde_json` | JSON und JSONL |
| Threads | `std::thread` | Wenige Verbindungen, kein async nötig |

## Aufbau

```
Claude-Sitzung --PermissionRequest--> agent-status.exe hook --Named Pipe--> Broker (im Overlay)
~/.claude/sessions, projects  ---------------- lesen, 1x pro Sekunde -----> Snapshot --> UI
```

- `crates/core`: Registry, Transkript, Snapshot, Broker, Hook-Protokoll, Installation
- `crates/overlay`: `agent-status.exe`, das einzige Programm. Ohne Befehl die UI (und Einrichtung), mit Befehl
  Hook, Status, Installation und Testbetrieb

## Regeln

1. Läuft das Overlay nicht oder stürzt es ab, endet der Hook still mit 0. VS Code fragt wie gewohnt.
2. Das Overlay entscheidet nie selbst. Ohne Klick keine Antwort.
3. Die Pipe des Overlays nimmt keine Entscheidungen an. Sonst könnte ein Agent sich per Shell selbst
   freigeben. Fernsteuerung gibt es nur in `agent-status serve`, dem Testbetrieb.
4. "Immer erlauben" zeigt die genaue Regel, bevor sie gilt.
5. Sichtbar sind nur Sitzungen, die arbeiten, warten oder in den letzten 24 Stunden fertig wurden.
   Sonst ist das Fenster ausgeblendet. Das Tray-Symbol hat Vorrang. Ist nur Erledigtes übrig, klappt es zur Leiste ein.
6. Das Fenster nimmt beim Erscheinen keinen Fokus.

## Ablauf

1. **Spike:** Hook-Verhalten gegen echtes Claude prüfen. Erledigt.
2. **Core und CLI.** Erledigt.
3. **Tor: Tests in der CLI.** Unit- und Pipe-Tests, danach Ende-zu-Ende gegen echtes Claude:
   erlauben, ablehnen, Frage beantworten, Plan freigeben, Host antwortet zuerst, Broker fehlt.
   Die UI beginnt erst, wenn alles grün ist. Erledigt.
4. **UI**, danach Headless-UI-Tests und Sichtprüfung auf dem Monitor. Erledigt.
5. **Installation** in `~/.claude/settings.json`, mit Backup und nur nach Freigabe.

## Umbau der Oberfläche

1. **Sitzungen:** Vorschau aus Titel, Alter und einer Zeile. Klick öffnet die Details: letzte Schritte als
   Zeitleiste wie im Git-Log, Auftrag, Projekt, Kontext. Freigaben und Fragen bleiben ohne Klick sichtbar. Erledigt.
2. **Fenster:** eine Kopfzeile. Limits als Ring mit Zahl, Statuszähler ohne Namen, Einzelheiten per Hover,
   Pfeile links und rechts für den Monitorwechsel. Erledigt.

## Grenzen

- Neue Prompts in eine fertige Sitzung schicken: kein dokumentierter Weg. Stattdessen holt "Fenster zeigen" das VS-Code-Fenster nach vorn.
- MCP-Formulare (Elicitation) erscheinen als "wartet", beantwortet werden sie in VS Code.
- Sind in einer Sitzung mehrere Anfragen gleichzeitig offen und wird eine davon in VS Code beantwortet, bleibt sie
  im Overlay stehen, bis alle erledigt sind. Ein Klick darauf hat keine Wirkung.
