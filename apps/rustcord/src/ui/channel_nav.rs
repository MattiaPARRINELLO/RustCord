//! Back / forward history of recently visited text channels, walked by the
//! mouse's side buttons (Mouse 4 back, Mouse 5 forward).

use discord::model::{channel_kind, Id};

/// One visit: the channel opened, and where it was opened from (`place` is
/// RustCord's `current_guild`: a server, Favorites, or Home for a DM).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visit {
    pub channel: Id,
    pub place: Option<Id>,
}

/// Whether a channel belongs in the visit history and can be reached from it:
/// a text (or forum) channel that isn't hidden (Show Hidden Channels).
pub fn can_visit(kind: u8, hidden: bool) -> bool {
    !hidden && (channel_kind::is_text(kind) || channel_kind::is_forum(kind))
}

/// A browser's back / forward stacks, kept for channel visits.
pub struct ChannelNav {
    back: Vec<Visit>,
    forward: Vec<Visit>,
    current: Option<Visit>,
    limit: usize,
}

/// How many visits the back stack keeps.
pub const LIMIT: usize = 50;

impl Default for ChannelNav {
    fn default() -> Self {
        Self::new(LIMIT)
    }
}

impl ChannelNav {
    pub fn new(limit: usize) -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
            current: None,
            limit,
        }
    }

    /// The channel visit the history is at.
    pub fn current(&self) -> Option<Visit> {
        self.current
    }

    fn push_back(&mut self, visit: Visit) {
        self.back.push(visit);
        let extra = self.back.len().saturating_sub(self.limit);
        if extra > 0 {
            self.back.drain(..extra);
        }
    }

    /// Records opening `visit`: the visit it replaces goes on the back stack
    /// and the forward stack is dropped, as in a browser. Visiting the same
    /// place again changes nothing.
    pub fn visit(&mut self, visit: Visit) {
        if self.current == Some(visit) {
            return;
        }
        // Returning to the channel just left (after `leave`) is not a new
        // history stop: the visit already sits at the top of the back stack.
        if self.current.is_none() && self.back.last().is_some_and(|last| last.channel == visit.channel) {
            self.back.pop();
        }
        if let Some(prev) = self.current.replace(visit) {
            self.push_back(prev);
        }
        self.forward.clear();
    }

    /// Records leaving the channel for somewhere that isn't one (Friends, an
    /// empty server, a voice call): the channel left can be reached with Back.
    pub fn leave(&mut self) {
        if let Some(prev) = self.current.take() {
            self.push_back(prev);
        }
        self.forward.clear();
    }

    /// Goes back to the newest valid visit, returning it. Invalid visits
    /// (deleted or hidden channels) are dropped as they are met; `None` when
    /// there is no valid visit, leaving the history where it was.
    pub fn back(&mut self, mut valid: impl FnMut(&Visit) -> bool) -> Option<Visit> {
        let target = loop {
            let visit = self.back.pop()?;
            if valid(&visit) {
                break visit;
            }
        };
        if let Some(prev) = self.current.replace(target) {
            self.forward.push(prev);
        }
        Some(target)
    }

    /// Goes forward to the newest valid visit, returning it, as [`Self::back`]
    /// does the other way.
    pub fn forward(&mut self, mut valid: impl FnMut(&Visit) -> bool) -> Option<Visit> {
        let target = loop {
            let visit = self.forward.pop()?;
            if valid(&visit) {
                break visit;
            }
        };
        if let Some(prev) = self.current.replace(target) {
            self.push_back(prev);
        }
        Some(target)
    }

    /// Forgets every visit (logging out, switching accounts).
    pub fn clear(&mut self) {
        self.back.clear();
        self.forward.clear();
        self.current = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use channel_kind::*;

    fn visit(channel: u64) -> Visit {
        Visit {
            channel: Id(channel),
            place: None,
        }
    }

    #[test]
    fn back_and_forward_walk_the_visits() {
        let mut nav = ChannelNav::default();
        assert_eq!(nav.back(|_| true), None);
        assert_eq!(nav.forward(|_| true), None);
        nav.visit(visit(1));
        nav.visit(visit(2));
        nav.visit(visit(3));
        assert_eq!(nav.current(), Some(visit(3)));
        assert_eq!(nav.back(|_| true), Some(visit(2)));
        assert_eq!(nav.back(|_| true), Some(visit(1)));
        assert_eq!(nav.back(|_| true), None);
        assert_eq!(nav.current(), Some(visit(1)));
        assert_eq!(nav.forward(|_| true), Some(visit(2)));
        assert_eq!(nav.forward(|_| true), Some(visit(3)));
        assert_eq!(nav.forward(|_| true), None);
        assert_eq!(nav.current(), Some(visit(3)));
    }

    #[test]
    fn visiting_after_back_drops_forward_and_repeats_are_ignored() {
        let mut nav = ChannelNav::default();
        nav.visit(visit(1));
        nav.visit(visit(2));
        nav.visit(visit(3));
        nav.visit(visit(3));
        assert_eq!(nav.back(|_| true), Some(visit(2)));
        nav.visit(visit(4));
        assert_eq!(nav.forward(|_| true), None);
        assert_eq!(nav.back(|_| true), Some(visit(2)));
        assert_eq!(nav.back(|_| true), Some(visit(1)));
        assert_eq!(nav.back(|_| true), None);
    }

    #[test]
    fn deleted_or_hidden_visits_are_skipped() {
        let mut nav = ChannelNav::default();
        nav.visit(visit(1));
        nav.visit(visit(2));
        nav.visit(visit(3));
        // Channel 2 was deleted or became hidden.
        let valid = |v: &Visit| v.channel != Id(2);
        assert_eq!(nav.back(valid), Some(visit(1)));
        assert_eq!(nav.current(), Some(visit(1)));
        // Forward skips it too, back to 3.
        assert_eq!(nav.forward(valid), Some(visit(3)));
        // Nothing valid left: the history stays where it was.
        nav.visit(visit(4));
        nav.visit(visit(5));
        assert_eq!(nav.back(|_| false), None);
        assert_eq!(nav.current(), Some(visit(5)));
        assert_eq!(nav.forward(|_| true), None);
    }

    #[test]
    fn leaving_a_channel_can_be_reached_with_back() {
        let mut nav = ChannelNav::default();
        nav.visit(visit(1));
        nav.visit(visit(2));
        nav.leave();
        assert_eq!(nav.current(), None);
        nav.visit(visit(3));
        assert_eq!(nav.back(|_| true), Some(visit(2)));
        nav.leave();
        assert_eq!(nav.back(|_| true), Some(visit(2)));
        assert_eq!(nav.back(|_| true), Some(visit(1)));
        assert_eq!(nav.forward(|_| true), Some(visit(2)));
    }

    #[test]
    fn returning_to_the_channel_just_left_does_not_duplicate_it() {
        let mut nav = ChannelNav::default();
        nav.visit(visit(1));
        nav.leave();
        nav.visit(visit(1));
        assert_eq!(nav.back(|_| true), None);
        assert_eq!(nav.current(), Some(visit(1)));

        nav.clear();
        nav.visit(visit(1));
        nav.visit(visit(2));
        nav.leave();
        nav.visit(visit(2));
        assert_eq!(nav.back(|_| true), Some(visit(1)));
    }

    #[test]
    fn the_back_stack_is_capped() {
        let mut nav = ChannelNav::new(2);
        for id in 1..=4 {
            nav.visit(visit(id));
        }
        assert_eq!(nav.back(|_| true), Some(visit(3)));
        assert_eq!(nav.back(|_| true), Some(visit(2)));
        assert_eq!(nav.back(|_| true), None);
    }

    #[test]
    fn the_place_visited_from_is_kept() {
        let a = Visit {
            channel: Id(1),
            place: Some(Id(10)),
        };
        let b = Visit {
            channel: Id(2),
            place: Some(Id(20)),
        };
        let mut nav = ChannelNav::default();
        nav.visit(a);
        nav.visit(b);
        assert_eq!(nav.back(|_| true), Some(a));
        assert_eq!(nav.forward(|_| true), Some(b));
        nav.clear();
        assert_eq!(nav.current(), None);
        assert_eq!(nav.back(|_| true), None);
    }

    #[test]
    fn only_visible_text_channels_are_visited() {
        assert!(can_visit(GUILD_TEXT, false));
        assert!(can_visit(DM, false));
        assert!(can_visit(GROUP_DM, false));
        assert!(can_visit(GUILD_ANNOUNCEMENT, false));
        assert!(can_visit(PUBLIC_THREAD, false));
        assert!(can_visit(MEDIA_THREAD, false));
        assert!(can_visit(GUILD_FORUM, false));
        assert!(can_visit(GUILD_MEDIA, false));
        assert!(!can_visit(GUILD_TEXT, true));
        assert!(!can_visit(GUILD_VOICE, false));
        assert!(!can_visit(GUILD_STAGE_VOICE, false));
        assert!(!can_visit(GUILD_CATEGORY, false));
    }
}
