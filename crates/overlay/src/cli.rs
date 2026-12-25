use agent_status_core::broker::{self, Broker};
use agent_status_core::language::tr;
use agent_status_core::protocol::{Decision, Kind, Pending, suggestion_label};
use agent_status_core::snapshot::{Card, Collector, Keep, State};
use agent_status_core::{claude_dir, config::Config, install, now_ms, shortcut};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

const HELP_GERMAN: &str = "agent-status: Status und Freigaben für Claude-Sitzungen

  (ohne Befehl)              Hook einrichten und das Overlay starten
  status                     aktive und kürzlich fertige Sitzungen
  watch                      wie status, laufend
  install | uninstall        Hook in ~/.claude/settings.json und Startmenü-Eintrag
                             anlegen oder entfernen
  hook                       wird von Claude Code aufgerufen

Testbetrieb ohne Overlay:
  serve                      Broker mit Fernsteuerung starten
  pending                    offene Anfragen
  allow <id> [nr]            erlauben, mit nr zusätzlich Vorschlag nr übernehmen
  deny <id> [grund]          ablehnen
  answer <id> <antwort>...   Fragen beantworten, eine Antwort pro Frage";

const HELP_ENGLISH: &str = "agent-status: status and approvals for Claude sessions

  (no command)               set up the hook and start the overlay
  status                     active and recently finished sessions
  watch                      like status, continuously
  install | uninstall        create or remove the hook in ~/.claude/settings.json
                             and the Start menu entry
  hook                       called by Claude Code

Test mode without the overlay:
  serve                      start a broker with remote control
  pending                    open requests
  allow <id> [no]            allow, with no also apply suggestion no
  deny <id> [reason]         deny
  answer <id> <answer>...    answer questions, one answer per question";

/// Runs one command. Without arguments the program is the overlay instead.
pub fn main(args: &[&str]) -> ExitCode {
    // A program without a console of its own writes to the one it was called from. The hook
    // talks through pipes and needs none.
    if args != ["hook"] {
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: {error}", tr("Fehler", "Error"));
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let pipe = broker::default_pipe();
    match args {
        ["hook"] => {
            // Any problem means "no opinion": Claude then asks in its own dialog.
            let mut input = String::new();
            if std::io::stdin().read_to_string(&mut input).is_ok()
                && let Ok(input) = serde_json::from_str(&input)
                && let Some(output) = broker::ask(&pipe, input)
            {
                println!("{output}");
            }
        }
        ["status"] => print_cards(&collect(&mut Collector::new(claude_dir()), &[])),
        ["watch"] => {
            let mut collector = Collector::new(claude_dir());
            loop {
                print!("\x1b[2J\x1b[H");
                print_cards(&collect(&mut collector, &[]));
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        ["serve"] => {
            let broker = Broker::start(&pipe, true, || {})?;
            println!("{} {pipe}", tr("Testbetrieb auf", "Test mode on"));
            let collector = Collector::new(claude_dir());
            loop {
                broker.reconcile(&collector.sessions());
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        ["pending"] => broker::remote_list(&pipe)?.iter().for_each(print_pending),
        ["allow", id] => decide(&pipe, id, Decision::Allow)?,
        ["allow", id, index] => decide(&pipe, id, Decision::AllowAlways(index.parse()?))?,
        ["deny", id, reason @ ..] => decide(&pipe, id, Decision::Deny(reason.join(" ")))?,
        ["answer", id, answers @ ..] => {
            let wanted: u64 = id.parse()?;
            let pending = broker::remote_list(&pipe)?;
            let request = pending.iter().find(|p| p.id == wanted).ok_or(tr("Anfrage nicht gefunden", "Request not found"))?;
            let Kind::Question(questions) = request.kind() else { return Err(tr("Anfrage ist keine Frage", "Request is not a question").into()) };
            if questions.len() != answers.len() {
                let count = questions.len();
                return Err(tr(format!("{count} Antworten erwartet"), format!("{count} answers expected")).into());
            }
            let answers = questions.into_iter().map(|q| q.question).zip(answers.iter().map(|a| a.to_string()));
            decide(&pipe, id, Decision::Answer(answers.collect()))?;
        }
        ["install"] => {
            report(setup()?);
            println!("{}: agent-status", tr("Startmenü", "Start menu"));
        }
        ["uninstall"] => {
            report(install::apply(&claude_dir().join("settings.json"), None)?);
            if shortcut::remove(&shortcut::start_menu(), &icon_file())? {
                println!("{}", tr("Startmenü-Eintrag entfernt.", "Start menu entry removed."));
            }
        }
        _ => println!("{}", tr(HELP_GERMAN, HELP_ENGLISH)),
    }
    Ok(())
}

/// Points the hook and the start menu entry at this program. Returns the settings backup,
/// or None if the hook was already right.
pub fn setup() -> Result<Option<PathBuf>, Box<dyn std::error::Error>> {
    let program = std::env::current_exe()?;
    let exe = program.to_str().ok_or(tr("Programmpfad ist kein gültiges Unicode", "Program path is not valid Unicode"))?.replace('\\', "/");
    let backup = install::apply(&claude_dir().join("settings.json"), Some(&exe))?;
    shortcut::create(&shortcut::start_menu(), &program, &icon_file())?;
    Ok(backup)
}

fn icon_file() -> PathBuf {
    Config::path().with_file_name("icon.ico")
}

fn report(backup: Option<PathBuf>) {
    match backup {
        Some(path) => println!("{} Backup: {}", tr("Hook geändert.", "Hook changed."), path.display()),
        None => println!("{}", tr("Hook: nichts zu ändern.", "Hook: nothing to change.")),
    }
}

fn decide(pipe: &str, id: &str, decision: Decision) -> Result<(), Box<dyn std::error::Error>> {
    if broker::remote_decide(pipe, id.parse()?, decision)? {
        println!("ok");
        Ok(())
    } else {
        Err(tr(
            "Nicht angenommen: Anfrage erledigt, Antwort unpassend oder kein Testbetrieb",
            "Not accepted: request already settled, answer does not fit or no test mode",
        )
        .into())
    }
}

fn collect(collector: &mut Collector, pending: &[Pending]) -> Vec<Card> {
    let sessions = collector.sessions();
    collector.cards(&sessions, pending, now_ms(), Keep { done_ms: 0, ..Config::load().keep() })
}

/// Prints a line without control characters. The texts come from sessions and could otherwise
/// send commands to the terminal.
macro_rules! say {
    ($($part:tt)*) => {
        println!("{}", format!($($part)*).replace(char::is_control, " "))
    };
}

fn print_cards(cards: &[Card]) {
    if cards.is_empty() {
        say!("{}", tr("Keine aktive Sitzung.", "No active session."));
    }
    for card in cards {
        let state = match card.state {
            State::Waiting => tr("WARTET", "WAITING"),
            State::Working => tr("ARBEITET", "WORKING"),
            State::Finished | State::Done => tr("FERTIG", "FINISHED"),
        };
        let seconds = card.since_ms / 1000;
        let since = tr("seit", "for");
        say!("{state:<9} {} ({}, {}) {since} {}:{:02}", card.title, card.project, card.source, seconds / 60, seconds % 60);
        for (label, text) in [
            ("Prompt", &card.prompt),
            ("Claude", &card.text),
            (tr("Frage", "Question"), &card.question),
            (tr("Jetzt", "Now"), &card.action),
            (tr("Wartet auf", "Waiting for"), &card.waiting_for),
        ] {
            if let Some(text) = text {
                say!("          {label}: {text}");
            }
        }
        for agent in &card.subagents {
            say!("          Agent {}: {} | {}", agent.kind, agent.description, agent.step.as_deref().unwrap_or("-"));
        }
    }
}

fn print_pending(pending: &Pending) {
    say!("#{} {}", pending.id, pending.summary());
    if let Kind::Question(questions) = pending.kind() {
        for question in questions {
            let labels: Vec<_> = question.options.iter().map(|option| option.label.as_str()).collect();
            say!("   {} [{}]", question.question, labels.join(" | "));
        }
    }
    for (index, suggestion) in pending.suggestions.iter().enumerate() {
        say!("   ({index}) {}", suggestion_label(suggestion));
    }
}
