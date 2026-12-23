//! Decides when a change is worth a sound.

use crate::snapshot::{Card, State};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chime {
    NeedsUser,
    Finished,
}

struct Seen {
    active: bool,
    needs_user: bool,
    pending: Vec<u64>,
}

#[derive(Default)]
pub struct Watch {
    /// None until the first look, which is always silent.
    seen: Option<HashMap<String, Seen>>,
}

impl Watch {
    /// Compares with the last look. At most one sound, the more important one.
    pub fn look(&mut self, cards: &[Card]) -> Option<Chime> {
        let now = cards.iter().map(|card| {
            let seen = Seen {
                active: matches!(card.state, State::Waiting | State::Working),
                needs_user: card.needs_user(),
                pending: card.pending.iter().map(|pending| pending.id).collect(),
            };
            (card.session_id.clone(), seen)
        });
        let before = self.seen.replace(now.collect())?;
        let chimes = cards.iter().filter_map(|card| {
            let old = before.get(&card.session_id);
            if card.needs_user() {
                // Claude reports "waiting" a moment before or after the request itself arrives.
                // Only a further request is news then, not the first one.
                let further = |old: &Seen| {
                    !old.pending.is_empty() && card.pending.iter().any(|pending| !old.pending.contains(&pending.id))
                };
                return old.is_none_or(|old| !old.needs_user || further(old)).then_some(Chime::NeedsUser);
            }
            let ended = matches!(card.state, State::Finished | State::Done) && old.is_some_and(|old| old.active);
            // Scripted runs (SDK) end by the dozen.
            (ended && card.source != "SDK").then_some(Chime::Finished)
        });
        chimes.min_by_key(|chime| *chime != Chime::NeedsUser)
    }
}
