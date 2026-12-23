use agent_status_core::protocol::{Decision, Pending};
use agent_status_core::snapshot::{Card, State};
use agent_status_core::usage::{Usage, Window};
use agent_status_overlay::theme::style;
use agent_status_overlay::view::{Action, LOCK_MS, View, WIDTH};
use eframe::egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::{Value, json};

struct Model {
    view: View,
    cards: Vec<Card>,
    now: u64,
    actions: Vec<Action>,
    height: f32,
}

fn card(id: &str, state: State, pending: Vec<Pending>) -> Card {
    Card {
        session_id: id.into(),
        title: format!("Titel {id}"),
        project: "proj".into(),
        cwd: "C:\\proj".into(),
        source: "VS Code".into(),
        state,
        fresh: true,
        context: Some((380_000, 400_000)),
        since_ms: 65_000,
        waiting_for: None,
        prompt: Some("mach was".into()),
        text: Some("Ich teste.".into()),
        question: None,
        action: Some("Tests laufen".into()),
        subagents: vec![],
        pending,
    }
}

fn request(id: u64, tool: &str, input: Value) -> Pending {
    let hook = json!({"hook_event_name":"PermissionRequest","session_id":"s","cwd":"c","tool_name":tool,"tool_input":input,
        "permission_suggestions":[{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"ls"}],"behavior":"allow","destination":"session"}]});
    Pending::from_hook(id, &hook, 0).unwrap()
}

fn bash(id: u64) -> Pending {
    request(id, "Bash", json!({"command":"rm -rf build"}))
}

/// Shows the cards and waits until the click lock is over.
fn harness(cards: Vec<Card>) -> Harness<'static, Model> {
    let model = Model { view: View::default(), cards, now: 10_000, actions: vec![], height: 0.0 };
    let mut harness = Harness::builder().with_size([WIDTH, 900.0]).build_ui_state(
        |ui, model: &mut Model| {
            style(ui.ctx());
            let window = |percent, resets_at| Some(Window { percent, resets_at: Some(resets_at) });
            let usage = Usage { fetched_at: model.now, five_hour: window(69.0, model.now + 5_400_000), seven_day: window(24.0, 1) };
            let (actions, height) = model.view.show(ui, &model.cards, Some(&usage), model.now);
            model.actions.extend(actions);
            model.height = height;
        },
        model,
    );
    harness.run_steps(3);
    harness.state_mut().now += LOCK_MS;
    harness.run_steps(3);
    harness
}

fn click(harness: &mut Harness<'static, Model>, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(3);
}

fn decisions(harness: &Harness<'static, Model>) -> Vec<Action> {
    harness.state().actions.iter().filter(|action| matches!(action, Action::Decide(..))).cloned().collect()
}

#[test]
fn allow_and_remember() {
    let mut harness = harness(vec![card("s", State::Waiting, vec![bash(7)])]);
    click(&mut harness, "Erlauben");
    click(&mut harness, "Erlauben und merken");
    harness.run_steps(30); // opening animation
    click(&mut harness, "allow: Bash(ls) [nur diese Sitzung]");
    assert_eq!(decisions(&harness), [Action::Decide(7, Decision::Allow), Action::Decide(7, Decision::AllowAlways(0))]);
}

#[test]
fn deny_sends_the_reason() {
    let mut harness = harness(vec![card("s", State::Waiting, vec![bash(7)])]);
    let field = harness.get_by_role(Role::TextInput);
    field.click();
    harness.run_steps(2);
    harness.get_by_role(Role::TextInput).type_text("zu riskant");
    harness.run_steps(2);
    assert!(harness.state().actions.contains(&Action::TakeKeyboard));
    click(&mut harness, "Ablehnen");
    assert_eq!(decisions(&harness), [Action::Decide(7, Decision::Deny("zu riskant".into()))]);
}

#[test]
fn clicks_are_locked_after_the_requests_change() {
    let mut harness = harness(vec![card("s", State::Waiting, vec![bash(1), bash(2)])]);
    harness.state_mut().cards[0].pending.remove(0);
    harness.run_steps(1);
    click(&mut harness, "Erlauben");
    assert_eq!(decisions(&harness), [], "2 moved to where 1 was");
    harness.state_mut().now += LOCK_MS;
    harness.run_steps(2);
    click(&mut harness, "Erlauben");
    assert_eq!(decisions(&harness), [Action::Decide(2, Decision::Allow)]);
}

#[test]
fn question_with_single_and_multi_select() {
    let input = json!({"questions":[
        {"question":"Farbe?","options":[{"label":"Rot","description":"warm"},{"label":"Blau"}],"multiSelect":false},
        {"question":"Obst?","options":[{"label":"Apfel"},{"label":"Birne"},{"label":"Pflaume"}],"multiSelect":true}]});
    let mut harness = harness(vec![card("s", State::Waiting, vec![request(3, "AskUserQuestion", input)])]);
    click(&mut harness, "Rot");
    click(&mut harness, "Blau");
    click(&mut harness, "Antworten");
    assert_eq!(decisions(&harness), [], "second question is still open");
    for label in ["Pflaume", "Birne", "Apfel", "Birne", "Antworten"] {
        click(&mut harness, label);
    }
    let answer = vec![("Farbe?".into(), "Blau".into()), ("Obst?".into(), "Apfel, Pflaume".into())];
    assert_eq!(decisions(&harness), [Action::Decide(3, Decision::Answer(answer))]);
}

#[test]
fn plan_is_shown_and_approved() {
    let mut harness = harness(vec![card("s", State::Waiting, vec![request(4, "ExitPlanMode", json!({"plan":"Schritt eins"}))])]);
    harness.get_by_label("Schritt eins");
    click(&mut harness, "Plan freigeben");
    assert_eq!(decisions(&harness), [Action::Decide(4, Decision::Allow)]);
}

#[test]
fn collapsed_view_opens_for_a_new_request() {
    let mut harness = harness(vec![card("a", State::Working, vec![])]);
    let full = harness.state().height;
    click(&mut harness, "–");
    assert!(harness.state().height < full && harness.query_by_label("Titel a").is_none());
    harness.state_mut().cards.insert(0, card("s", State::Waiting, vec![bash(9)]));
    harness.run_steps(3);
    harness.get_by_label("Erlauben");
}

#[test]
fn long_content_does_not_widen_and_waiting_without_request_is_explained() {
    let mut long = card("a", State::Working, vec![]);
    long.title = "Sehr langer Titel ".repeat(20);
    let mut harness = harness(vec![card("w", State::Waiting, vec![]), long]);
    harness.get_by_label("Wartet auf dich. Antwort nur in der Sitzung möglich.");
    for node in harness.get_all_by_role(Role::Button) {
        assert!(node.rect().right() <= WIDTH);
    }
    let links: Vec<_> = harness.get_all_by_label("Fenster zeigen").collect();
    links[0].click();
    drop(links);
    harness.run_steps(2);
    assert_eq!(harness.state().actions, [Action::ShowProject("proj".into())]);
}

#[test]
fn header_buttons_do_not_drag_the_window() {
    let mut harness = harness(vec![card("a", State::Working, vec![])]);
    for (label, action) in [("Monitor", Some(Action::NextMonitor)), ("–", None), ("×", Some(Action::Quit))] {
        harness.state_mut().actions.clear();
        click(&mut harness, label);
        assert_eq!(harness.state().actions, action.into_iter().collect::<Vec<_>>(), "{label}");
    }
    harness.state_mut().actions.clear();
    harness.drag_at(eframe::egui::pos2(200.0, 20.0));
    harness.run_steps(2);
    assert_eq!(harness.state().actions, [Action::Drag], "the free part of the bar does");
}

#[test]
fn done_sessions_are_listed_opened_and_cleared() {
    let done = |index: usize| Card { action: None, ..card(&index.to_string(), State::Done, vec![]) };
    let mut cards = vec![card("a", State::Working, vec![])];
    cards.extend((0..6).map(done));
    cards[1].question = Some("Weiter?".into());
    let mut harness = harness(cards);
    harness.get_by_label("Weiter?");
    harness.get_by_label("1 wartet");
    harness.get_by_label("5 fertig");
    assert!(harness.query_by_label("Details: Titel 5").is_none(), "only the latest are listed");
    click(&mut harness, "Alle 6 anzeigen");
    harness.get_by_label("Details: Titel 5");
    assert!(harness.query_by_label("Auftrag: mach was").is_some());
    let before = harness.get_all_by_label("Fenster zeigen").count();
    click(&mut harness, "Details: Titel 0");
    assert_eq!(harness.get_all_by_label("Fenster zeigen").count(), before + 1, "opened in full");
    click(&mut harness, "Leeren");
    assert_eq!(harness.state().actions, [Action::ClearDone]);
}

#[test]
fn view_folds_itself_when_only_done_sessions_are_left() {
    let mut harness = harness(vec![card("d", State::Done, vec![])]);
    assert!(harness.query_by_label("Erledigt").is_none());
    click(&mut harness, "+");
    harness.get_by_label("Erledigt");
    harness.state_mut().cards.insert(0, card("a", State::Working, vec![]));
    harness.run_steps(3);
    harness.state_mut().cards.remove(0);
    harness.run_steps(3);
    assert!(harness.query_by_label("Erledigt").is_none());
    harness.state_mut().cards.insert(0, card("a", State::Working, vec![]));
    harness.run_steps(3);
    harness.get_by_label("Titel a");
}

#[test]
fn limits_and_context_are_shown_and_old_questions_do_not_count() {
    let mut old = card("o", State::Done, vec![]);
    (old.question, old.fresh) = (Some("Weiter?".into()), false);
    let harness = harness(vec![card("a", State::Working, vec![]), old]);
    for label in ["5 Stunden 69 %", "neu in 1 h 30 min", "Kontext 380k · 95 %", "1 fertig", "Weiter?"] {
        harness.get_by_label(label);
    }
    harness.get_by_label("Woche 0 %"); // Its reset has passed.
    assert!(harness.query_by_label("1 wartet").is_none());
}

#[test]
fn sound_can_be_muted_and_turned_on_again() {
    let mut harness = harness(vec![card("a", State::Working, vec![])]);
    click(&mut harness, "Ton ausschalten");
    click(&mut harness, "Ton einschalten");
    assert_eq!(harness.state().actions, [Action::Mute(true), Action::Mute(false)]);
}
