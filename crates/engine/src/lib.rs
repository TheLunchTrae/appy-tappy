//! The rule evaluator: a pure transition from signal values to action
//! requests.
//!
//! A [`Session`] holds one app session's rule state, from when its
//! automations start running until they stop. Each new value goes in as a
//! method call, and the [`Effect`]s that come out say which rules fired, which
//! were held back by their cooldown, and which were released. The evaluator
//! does no I/O and reads no clock: every call that can fire or release
//! carries the time. `wiki/Rules.md` explains the model.
//!
//! See `wiki/Architecture.md` for this crate's boundaries.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use appytappy_config::rule::Rule;
use appytappy_config::signal::{SignalName, Value};

/// The position of a rule in the list a [`Session`] started with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleIndex(pub usize);

/// What the runtime must do after a new value, a recheck, or a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The rule fired: run its actions.
    Fire(RuleIndex),
    /// The rule was released: run its undo.
    Release(RuleIndex),
    /// The rule would have fired, but its cooldown held it back. Nothing
    /// runs; the runtime's trace records it.
    Held(RuleIndex),
}

/// One rule's state within a session.
#[derive(Debug, Clone, Copy)]
struct RuleState {
    /// Whether the rule may fire: it has not fired, or it was released
    /// since.
    armed: bool,
    /// Whether the rule fired, has an undo, and was not released yet.
    active: bool,
    /// When the rule last fired.
    last_fired: Option<Instant>,
    /// Since when the condition of a rule that fired has been known to be
    /// false, while it waits out [`Rule::release`] to be released.
    false_since: Option<Instant>,
}

impl RuleState {
    const fn new() -> Self {
        Self {
            armed: true,
            active: false,
            last_fired: None,
            false_since: None,
        }
    }

    fn cooled(&self, rule: &Rule, at: Instant) -> bool {
        self.last_fired
            .is_none_or(|fired| at.saturating_duration_since(fired) >= rule.cooldown())
    }

    /// Whether the rule may fire now that its condition holds on `values`,
    /// apart from its cooldown.
    fn due(&self, rule: &Rule, values: &BTreeMap<SignalName, Value>) -> bool {
        self.armed && rule.condition().holds(values)
    }

    /// Records a fire at `at` and returns its effect.
    fn fire(&mut self, rule: &Rule, index: usize, at: Instant) -> Effect {
        self.armed = false;
        self.active = !rule.undo().is_empty();
        self.last_fired = Some(at);
        Effect::Fire(RuleIndex(index))
    }

    /// Re-arms a rule that fired and releases it once its condition has
    /// been known to be false on `values` for [`Rule::release`] at `at`.
    /// A condition that holds again, or that cannot be told, starts the
    /// wait over.
    fn settle(
        &mut self,
        rule: &Rule,
        values: &BTreeMap<SignalName, Value>,
        at: Instant,
        index: usize,
        effects: &mut Vec<Effect>,
    ) {
        if self.armed {
            return;
        }
        if rule.condition().truth(values) != Some(false) {
            self.false_since = None;
            return;
        }
        let since = *self.false_since.get_or_insert(at);
        if at.saturating_duration_since(since) >= rule.release() {
            self.armed = true;
            self.false_since = None;
            self.release(index, effects);
        }
    }

    /// Releases the rule if it is active.
    fn release(&mut self, index: usize, effects: &mut Vec<Effect>) {
        if self.active {
            self.active = false;
            effects.push(Effect::Release(RuleIndex(index)));
        }
    }
}

/// The rule state of one app session.
///
/// Every session starts with each rule armed and no signal values, so a rule
/// that fired in an earlier session can fire again.
#[derive(Debug)]
pub struct Session {
    rules: Arc<[Rule]>,
    states: Vec<RuleState>,
    values: BTreeMap<SignalName, Value>,
}

impl Session {
    /// Starts a session with every rule armed and no signal values.
    #[must_use]
    pub fn new(rules: Arc<[Rule]>) -> Self {
        Self {
            states: vec![RuleState::new(); rules.len()],
            rules,
            values: BTreeMap::new(),
        }
    }

    /// Records all changed readings from one frame, read at `at`. A
    /// missing reading clears the signal without assuming a condition is
    /// false. No rule sees a mix of old and new values from this frame.
    ///
    /// Releases come before fires, so an undo never undoes a change that
    /// another rule makes on the same value.
    pub fn sample(
        &mut self,
        changes: impl IntoIterator<Item = (SignalName, Option<Value>)>,
        at: Instant,
    ) -> Vec<Effect> {
        let mut changes = changes.into_iter().peekable();
        if changes.peek().is_none() {
            return Vec::new();
        }
        for (signal, value) in changes {
            if let Some(value) = value {
                self.values.insert(signal, value);
            } else {
                self.values.remove(&signal);
            }
        }
        self.evaluate(at, true)
    }

    /// Releases, then fires, at `at`: each rule that fired and whose
    /// condition has been false long enough is released, and each armed
    /// rule whose condition holds fires, or, while its cooldown lasts, is
    /// held back when `report_held` asks for that.
    fn evaluate(&mut self, at: Instant, report_held: bool) -> Vec<Effect> {
        let mut effects = Vec::new();
        for (index, (rule, state)) in self.rules.iter().zip(&mut self.states).enumerate() {
            state.settle(rule, &self.values, at, index, &mut effects);
        }
        for (index, (rule, state)) in self.rules.iter().zip(&mut self.states).enumerate() {
            if state.due(rule, &self.values) {
                if state.cooled(rule, at) {
                    effects.push(state.fire(rule, index, at));
                } else if report_held {
                    effects.push(Effect::Held(RuleIndex(index)));
                }
            }
        }
        effects
    }

    /// When the session next has something to do with no new value: a
    /// rule that its cooldown held back comes due, or a fired rule whose
    /// condition stays false reaches the end of its [`Rule::release`]. The
    /// runtime calls [`Session::recheck`] then, because a value that holds
    /// still sends no sample.
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        self.rules
            .iter()
            .zip(&self.states)
            .filter_map(|(rule, state)| {
                if state.due(rule, &self.values) {
                    state.last_fired?.checked_add(rule.cooldown())
                } else {
                    state.false_since?.checked_add(rule.release())
                }
            })
            .min()
    }

    /// Checks at `at`, with no new value, whether a fired rule is released
    /// because its condition stayed false, and whether a rule that its
    /// cooldown held back fires now that the cooldown passed.
    pub fn recheck(&mut self, at: Instant) -> Vec<Effect> {
        self.evaluate(at, false)
    }

    /// Forgets every signal's value, as when the values can no longer be
    /// seen. Each rule keeps its state: a rule that fired stays fired, and
    /// keeps its cooldown, until the values read next decide its condition.
    /// A rule waiting to be released waits again from the start.
    pub fn forget_values(&mut self) {
        self.values.clear();
        for state in &mut self.states {
            state.false_since = None;
        }
    }

    /// Ends the session, because the app exited or its automations stop
    /// running: releases every active rule at once, whether or not its
    /// condition still holds.
    #[must_use]
    pub fn stop(mut self) -> Vec<Effect> {
        let mut effects = Vec::new();
        for (index, state) in self.states.iter_mut().enumerate() {
            state.release(index, &mut effects);
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use appytappy_config::action::{Action, MediaCommand, MediaTarget};
    use appytappy_config::rule::{Comparison, Condition, DEFAULT_RELEASE, UndoStep};
    use appytappy_config::signal::{Number, StateName};

    use std::time::Duration;

    use super::*;

    fn pause() -> Box<[Action]> {
        Box::new([Action::Media {
            target: MediaTarget::Current,
            command: MediaCommand::Pause,
        }])
    }

    fn put_back() -> Box<[UndoStep]> {
        Box::new([UndoStep::PutBack])
    }

    fn name(raw: &str) -> SignalName {
        SignalName::new(raw).expect("valid name")
    }

    fn number(raw: f64) -> Value {
        Value::Number(Number::new(raw).expect("finite"))
    }

    fn progress(comparison: Comparison, threshold: f64) -> Condition {
        Condition::compare(name("progress"), comparison, number(threshold)).expect("valid")
    }

    fn rule(condition: Condition, cooldown: Duration, undo: Box<[UndoStep]>) -> Rule {
        Rule::new(condition, pause(), cooldown, DEFAULT_RELEASE, undo).expect("valid")
    }

    fn at_90(cooldown: Duration, undo: Box<[UndoStep]>) -> Rule {
        rule(progress(Comparison::AtLeast, 90.0), cooldown, undo)
    }

    /// A clock for one test: `clock.at(ms)` is `ms` milliseconds after start.
    struct Clock(Instant);

    impl Clock {
        fn new() -> Self {
            Self(Instant::now())
        }

        fn at(&self, milliseconds: u64) -> Instant {
            self.0
                .checked_add(Duration::from_millis(milliseconds))
                .expect("a test time fits in an Instant")
        }
    }

    /// [`DEFAULT_RELEASE`] in milliseconds after `from`.
    fn held_from(from: u64) -> u64 {
        u64::try_from(DEFAULT_RELEASE.as_millis())
            .expect("the hold fits")
            .checked_add(from)
            .expect("a test time fits")
    }

    /// Feeds `progress` values one millisecond apart from `from` and collects the effects.
    fn feed(session: &mut Session, clock: &Clock, from: u64, values: &[f64]) -> Vec<Effect> {
        let mut effects = Vec::new();
        for (offset, value) in (from..).zip(values) {
            effects.extend(
                session.sample([(name("progress"), Some(number(*value)))], clock.at(offset)),
            );
        }
        effects
    }

    const FIRST: RuleIndex = RuleIndex(0);
    const SECOND: RuleIndex = RuleIndex(1);

    #[test]
    fn a_rule_is_released_once_its_condition_stays_false_for_the_hold() {
        let clock = Clock::new();
        let mut session = Session::new(vec![at_90(Duration::ZERO, put_back())].into());
        assert_eq!(feed(&mut session, &clock, 1, &[10.0, 50.0, 89.9]), []);
        assert_eq!(
            feed(&mut session, &clock, 4, &[90.0, 95.0, 100.0]),
            [Effect::Fire(FIRST)]
        );
        assert_eq!(feed(&mut session, &clock, 7, &[0.0]), [], "the hold starts");
        assert_eq!(session.next_due(), Some(clock.at(held_from(7))));
        assert_eq!(session.recheck(clock.at(held_from(6))), [], "still holding");
        assert_eq!(
            session.recheck(clock.at(held_from(7))),
            [Effect::Release(FIRST)]
        );
        assert_eq!(session.next_due(), None);
        // Released, so the next crossing fires again.
        assert_eq!(
            feed(&mut session, &clock, held_from(8), &[45.0, 91.0]),
            [Effect::Fire(FIRST)]
        );
    }

    #[test]
    fn each_rule_waits_out_its_own_release_time() {
        let clock = Clock::new();
        let quick = Rule::new(
            progress(Comparison::AtLeast, 90.0),
            pause(),
            Duration::ZERO,
            Duration::from_millis(100),
            put_back(),
        )
        .expect("valid");
        let mut session = Session::new(vec![quick, at_90(Duration::ZERO, put_back())].into());
        assert_eq!(
            feed(&mut session, &clock, 0, &[95.0, 10.0]),
            [Effect::Fire(FIRST), Effect::Fire(SECOND)]
        );
        assert_eq!(session.next_due(), Some(clock.at(101)));
        assert_eq!(session.recheck(clock.at(101)), [Effect::Release(FIRST)]);
        assert_eq!(session.next_due(), Some(clock.at(held_from(1))));
        assert_eq!(
            session.recheck(clock.at(held_from(1))),
            [Effect::Release(SECOND)]
        );
    }

    #[test]
    fn a_new_false_value_after_the_hold_releases_without_a_recheck() {
        let clock = Clock::new();
        let mut session = Session::new(vec![at_90(Duration::ZERO, put_back())].into());
        feed(&mut session, &clock, 0, &[95.0, 10.0]);
        assert_eq!(
            feed(&mut session, &clock, held_from(1), &[20.0]),
            [Effect::Release(FIRST)]
        );
    }

    #[test]
    fn a_flickering_value_neither_undoes_nor_fires_again() {
        let clock = Clock::new();
        let mut session = Session::new(vec![at_90(Duration::ZERO, put_back())].into());
        assert_eq!(
            feed(&mut session, &clock, 1, &[90.1, 89.9, 90.1, 89.9, 90.1]),
            [Effect::Fire(FIRST)]
        );
        assert_eq!(session.next_due(), None, "holding again ends the wait");
        assert_eq!(session.recheck(clock.at(held_from(5))), []);
        // A drop that starts during the flicker waits from its own start.
        assert_eq!(feed(&mut session, &clock, 600, &[89.9]), []);
        assert_eq!(session.recheck(clock.at(held_from(5))), []);
        assert_eq!(
            session.recheck(clock.at(held_from(600))),
            [Effect::Release(FIRST)]
        );
    }

    #[test]
    fn rules_only_see_the_complete_frame() {
        let clock = Clock::new();
        let lobby = Condition::compare(name("lobby"), Comparison::Equals, Value::Flag(true))
            .expect("valid");
        let both = Condition::all(vec![progress(Comparison::AtLeast, 90.0), lobby]).expect("valid");
        let mut session = Session::new(vec![rule(both, Duration::ZERO, put_back())].into());
        let frame = |lobby, progress| {
            [
                (name("lobby"), Some(Value::Flag(lobby))),
                (name("progress"), Some(number(progress))),
            ]
        };
        assert_eq!(session.sample(frame(false, 95.0), clock.at(1)), []);
        assert_eq!(session.sample(frame(true, 10.0), clock.at(2)), []);
        assert_eq!(
            session.sample(frame(true, 95.0), clock.at(3)),
            [Effect::Fire(FIRST)]
        );
        assert_eq!(session.sample(frame(false, 95.0), clock.at(4)), []);
        assert_eq!(
            session.recheck(clock.at(held_from(4))),
            [Effect::Release(FIRST)]
        );
    }

    #[test]
    fn a_lost_reading_cannot_fire_on_a_stale_value_when_its_cooldown_ends() {
        let clock = Clock::new();
        let cooldown = Duration::from_secs(5);
        let mut session = Session::new(vec![at_90(cooldown, put_back())].into());
        assert_eq!(
            feed(&mut session, &clock, 0, &[95.0, 10.0]),
            [Effect::Fire(FIRST)]
        );
        assert_eq!(
            session.recheck(clock.at(held_from(1))),
            [Effect::Release(FIRST)]
        );
        assert_eq!(
            feed(&mut session, &clock, held_from(2), &[95.0]),
            [Effect::Held(FIRST)]
        );
        assert_eq!(session.next_due(), Some(clock.at(5000)));
        assert_eq!(session.sample([], clock.at(3000)), [], "there is no update");
        assert_eq!(
            session.sample([(name("progress"), None)], clock.at(3000)),
            []
        );
        assert_eq!(session.next_due(), None);
        assert_eq!(session.recheck(clock.at(5000)), []);
        assert_eq!(
            feed(&mut session, &clock, 5001, &[95.0]),
            [Effect::Fire(FIRST)]
        );
        assert_eq!(
            session.sample([(name("progress"), None)], clock.at(5002)),
            []
        );
        assert_eq!(
            session.recheck(clock.at(9000)),
            [],
            "an unknown condition is not a false one"
        );
        assert_eq!(feed(&mut session, &clock, 9001, &[10.0]), []);
        assert_eq!(
            session.recheck(clock.at(held_from(9001))),
            [Effect::Release(FIRST)],
            "an undo waits until its condition is known to be false"
        );
    }

    #[test]
    fn forgotten_values_keep_each_rule_as_it_was_until_they_are_read_again() {
        let clock = Clock::new();
        let lobby = Condition::compare(name("lobby"), Comparison::Equals, Value::Flag(true))
            .expect("valid");
        let both = Condition::all(vec![progress(Comparison::AtLeast, 90.0), lobby]).expect("valid");
        let mut session =
            Session::new(vec![rule(both, Duration::from_secs(60), put_back())].into());
        session.sample([(name("lobby"), Some(Value::Flag(true)))], clock.at(1));
        assert_eq!(
            feed(&mut session, &clock, 2, &[95.0]),
            [Effect::Fire(FIRST)]
        );
        session.forget_values();
        // One value back is not enough to tell, so nothing is released.
        assert_eq!(feed(&mut session, &clock, 3, &[95.0]), []);
        // Both back and still true: it neither releases nor fires again.
        assert_eq!(
            session.sample([(name("lobby"), Some(Value::Flag(true)))], clock.at(4)),
            []
        );
        // A value that settles the group as false starts the hold, and
        // forgetting the values starts it over.
        assert_eq!(feed(&mut session, &clock, 5, &[10.0]), []);
        session.forget_values();
        assert_eq!(session.next_due(), None);
        session.sample([(name("lobby"), Some(Value::Flag(true)))], clock.at(500));
        assert_eq!(feed(&mut session, &clock, 501, &[10.0]), []);
        assert_eq!(session.recheck(clock.at(held_from(5))), []);
        assert_eq!(
            session.recheck(clock.at(held_from(501))),
            [Effect::Release(FIRST)]
        );
    }

    #[test]
    fn a_forgotten_value_cannot_release_an_any_group() {
        let clock = Clock::new();
        let lobby = Condition::compare(name("lobby"), Comparison::Equals, Value::Flag(true))
            .expect("valid");
        let either =
            Condition::any(vec![progress(Comparison::AtLeast, 90.0), lobby]).expect("valid");
        let mut session = Session::new(vec![rule(either, Duration::ZERO, put_back())].into());
        session.sample([(name("lobby"), Some(Value::Flag(false)))], clock.at(1));
        assert_eq!(
            feed(&mut session, &clock, 2, &[95.0]),
            [Effect::Fire(FIRST)]
        );
        session.forget_values();
        assert_eq!(feed(&mut session, &clock, 3, &[10.0]), []);
        assert_eq!(
            session.recheck(clock.at(held_from(3))),
            [],
            "the lobby might be true now"
        );
        assert_eq!(
            session.sample([(name("lobby"), Some(Value::Flag(false)))], clock.at(4)),
            []
        );
        assert_eq!(
            session.recheck(clock.at(held_from(4))),
            [Effect::Release(FIRST)]
        );
    }

    #[test]
    fn a_rule_without_an_undo_re_arms_but_releases_nothing() {
        let clock = Clock::new();
        let mut session = Session::new(vec![at_90(Duration::ZERO, Box::new([]))].into());
        assert_eq!(
            feed(&mut session, &clock, 1, &[95.0]),
            [Effect::Fire(FIRST)]
        );
        assert_eq!(feed(&mut session, &clock, 2, &[0.0]), []);
        assert_eq!(session.recheck(clock.at(held_from(2))), []);
        assert_eq!(
            feed(&mut session, &clock, held_from(3), &[95.0]),
            [Effect::Fire(FIRST)],
            "re-armed after the hold"
        );
        assert_eq!(session.stop(), []);
    }

    #[test]
    fn a_cooldown_holds_back_a_rule_that_was_released() {
        let clock = Clock::new();
        let cooldown = Duration::from_secs(3);
        let mut session = Session::new(vec![at_90(cooldown, Box::new([]))].into());
        assert_eq!(session.next_due(), None, "nothing fired yet");
        feed(&mut session, &clock, 1, &[95.0, 10.0]);
        session.recheck(clock.at(held_from(2)));
        assert_eq!(
            feed(&mut session, &clock, held_from(3), &[95.0]),
            [Effect::Held(FIRST)]
        );
        // The value then holds still, so no sample comes.
        assert_eq!(session.next_due(), Some(clock.at(3001)));
        assert_eq!(session.recheck(clock.at(3000)), [], "still cooling down");
        assert_eq!(session.recheck(clock.at(3001)), [Effect::Fire(FIRST)]);
        assert_eq!(session.next_due(), None, "it fired, so nothing is due");
        assert_eq!(session.recheck(clock.at(9000)), []);
    }

    #[test]
    fn a_rule_whose_condition_stopped_holding_is_not_due_to_fire() {
        let clock = Clock::new();
        let cooldown = Duration::from_secs(3);
        let mut session = Session::new(vec![at_90(cooldown, Box::new([]))].into());
        feed(&mut session, &clock, 1, &[95.0, 10.0]);
        session.recheck(clock.at(held_from(2)));
        feed(&mut session, &clock, held_from(3), &[95.0, 10.0]);
        assert_eq!(
            session.next_due(),
            None,
            "armed, and its condition is false"
        );
        assert_eq!(session.recheck(clock.at(3001)), []);
        // Held again, then the value can no longer be seen: unknown is not
        // holding either.
        feed(&mut session, &clock, held_from(5), &[95.0]);
        assert_eq!(session.next_due(), Some(clock.at(3001)));
        session.forget_values();
        assert_eq!(session.next_due(), None);
        assert_eq!(session.recheck(clock.at(3001)), []);
    }

    #[test]
    fn releases_come_before_fires_across_rules() {
        let clock = Clock::new();
        let first = rule(
            progress(Comparison::AtLeast, 1.0),
            Duration::from_millis(1500),
            put_back(),
        );
        let second = rule(progress(Comparison::Below, 1.0), Duration::ZERO, put_back());
        let mut session = Session::new(vec![first, second].into());
        assert_eq!(feed(&mut session, &clock, 0, &[2.0]), [Effect::Fire(FIRST)]);
        assert_eq!(
            feed(&mut session, &clock, 1, &[0.0]),
            [Effect::Fire(SECOND)]
        );
        assert_eq!(
            session.recheck(clock.at(held_from(1))),
            [Effect::Release(FIRST)]
        );
        assert_eq!(
            feed(&mut session, &clock, held_from(2), &[2.0]),
            [Effect::Held(FIRST)]
        );
        // The second rule undoes its change before the first one makes its own.
        assert_eq!(
            session.recheck(clock.at(held_from(held_from(2)))),
            [Effect::Release(SECOND), Effect::Fire(FIRST)]
        );
    }

    #[test]
    fn a_state_rule_fires_on_the_state_and_releases_on_another() {
        let clock = Clock::new();
        let state = |name: &str| Value::State(StateName::new(name).expect("valid"));
        let paused =
            Condition::compare(name("status"), Comparison::Equals, state("Paused")).expect("valid");
        let mut session = Session::new(vec![rule(paused, Duration::ZERO, put_back())].into());
        let mut status = |value, at| session.sample([(name("status"), Some(value))], clock.at(at));
        assert_eq!(status(state("Live"), 1), []);
        assert_eq!(status(state("Paused"), 2), [Effect::Fire(FIRST)]);
        assert_eq!(status(state("Paused"), 3), []);
        assert_eq!(status(Value::State(StateName::none()), 4), []);
        assert_eq!(
            status(state("Live"), held_from(4)),
            [Effect::Release(FIRST)]
        );
    }

    #[test]
    fn stopping_releases_each_active_rule_with_an_undo_at_once() {
        let clock = Clock::new();
        let mut session = Session::new(
            vec![
                at_90(Duration::ZERO, put_back()),
                at_90(Duration::ZERO, Box::new([])),
                rule(
                    progress(Comparison::Below, 50.0),
                    Duration::ZERO,
                    put_back(),
                ),
            ]
            .into(),
        );
        assert_eq!(
            feed(&mut session, &clock, 1, &[10.0]),
            [Effect::Fire(RuleIndex(2))]
        );
        assert_eq!(
            feed(&mut session, &clock, 2, &[95.0]),
            [Effect::Fire(FIRST), Effect::Fire(SECOND)]
        );
        // The third rule waits out its hold, and the first still holds.
        assert_eq!(
            session.stop(),
            [Effect::Release(FIRST), Effect::Release(RuleIndex(2))]
        );
    }

    #[test]
    fn released_rules_are_not_released_again_when_the_session_stops() {
        let clock = Clock::new();
        let mut session = Session::new(vec![at_90(Duration::ZERO, put_back())].into());
        feed(&mut session, &clock, 1, &[95.0, 0.0]);
        assert_eq!(
            session.recheck(clock.at(held_from(2))),
            [Effect::Release(FIRST)]
        );
        assert_eq!(session.stop(), []);
    }
}
