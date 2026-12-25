//! The action thread: runs the actions of each automation that fires, and
//! its undo when it is released.
//!
//! It owns the [`Actions`] journal, so every change and its undo happen on
//! one thread, in the order the owner sent them. The operating system's
//! media and audio controls are made on this thread too, because Windows
//! ties them to the thread that made them.
//!
//! When the controls cannot be made, such as while Windows is still
//! starting up after sign-in, the thread tells the owner that actions
//! cannot run, so the tray can show it, and makes them again after a wait
//! that grows with each failure, or when an automation fires after that
//! wait. It tells the owner again once actions can run. A restore that
//! fails is tried again when the journal says it is due, and after each
//! later job. When the jobs stop, every restore still pending gets a last
//! try.
//!
//! A click is placed on the screen here, just before it clicks, because
//! where it lands depends on where its target's window is now. A click sent
//! as messages gets a line in the log once it is sent, because nothing
//! else says whether its application acted on it.

use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use appytappy_actions::{
    ActionError, Actions, Controls, Keeps, Performable, PlacedClick, Retrying, Watched,
};
use appytappy_config::action::Action;
use appytappy_config::click::{Click, ClickDelivery};
use appytappy_config::rule::UndoStep;
use appytappy_sources::screen::Capture;
use appytappy_sources::system::System;

use crate::click::{self, ClickTargets};
use crate::model::Owner;
use crate::trace::{Detail, Record, Trace, What};

/// What the owner asks the action thread to do.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Job {
    /// Run an automation's actions in order.
    Run {
        /// The fired automation.
        owner: Owner,
        /// Its name, for the log.
        automation: String,
        /// The process its session follows: a key press presses keys only
        /// while that process's window is in front.
        watched: Watched,
        /// Its actions.
        actions: Box<[Action]>,
        /// What placing its clicks needs.
        clicks: Arc<ClickTargets>,
        /// What the journal keeps of its changes: whether they are undone
        /// when it is released.
        keeps: Keeps,
        /// When the frame arrived whose reading fired it, for the trace.
        cause: Option<Instant>,
    },
    /// Run an automation's undo in order.
    Undo {
        /// The released automation.
        owner: Owner,
        /// Its name, for the log.
        automation: String,
        /// The process its session follows, as for [`Job::Run`].
        watched: Watched,
        /// Its undo: putting back what its actions changed, and actions.
        steps: Box<[UndoStep]>,
        /// What placing its undo's clicks needs.
        clicks: Arc<ClickTargets>,
        /// When the frame arrived whose reading released it, for the trace.
        cause: Option<Instant>,
    },
}

impl Job {
    /// The automation the job runs or undoes, and the reading that caused
    /// it.
    pub(crate) const fn traced(&self) -> (Owner, Option<Instant>) {
        match self {
            Self::Run { owner, cause, .. } | Self::Undo { owner, cause, .. } => (*owner, *cause),
        }
    }

    /// What the trace says as the job starts, and once it is done.
    const fn trace_events(&self) -> (What, What) {
        match self {
            Self::Run { .. } => (What::Started, What::Done),
            Self::Undo { .. } => (What::Undoing, What::Undone),
        }
    }
}

/// What reaches the action thread.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Control {
    /// Run or undo an automation's actions.
    Job(Job),
    /// Record to this trace from now on.
    Trace(Trace),
}

/// What a job did.
#[derive(Debug)]
struct Done {
    /// Lines for the log.
    notes: Vec<String>,
    /// Whether an action, or the undo, failed or could not run.
    failed: bool,
}

/// What the action thread tells the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActionReport {
    /// A line for the log, such as an action that could not run.
    Note(String),
    /// Whether actions can run: `false` when the controls cannot be made,
    /// and `true` once they are. It comes once when the thread starts, so a
    /// thread started again replaces what the one before it said, and after
    /// that only when it changes.
    CanRun(bool),
}

/// Runs each job that `jobs` brings, recording to the trace it last
/// brought, until the owner stops sending them, then gives each restore
/// still pending a last try. `controls` makes the operating system's
/// controls on this thread; when it fails, the jobs that come meanwhile are
/// reported as not run, and it is called again after a wait that grows
/// with each failure. Clicks find their windows on `screen`. Each note,
/// whether actions can run once it starts, and each change in that go to
/// `reports`.
pub(crate) fn run<C, S, E>(
    controls: impl FnMut() -> io::Result<C>,
    screen: &S,
    jobs: &Receiver<Control>,
    reports: &Sender<E>,
) where
    C: Controls,
    S: System + Capture,
    E: From<ActionReport>,
{
    let mut told = None;
    let mut report = |notes: Vec<String>, can_run: bool| {
        let noted = notes
            .into_iter()
            .all(|note| reports.send(E::from(ActionReport::Note(note))).is_ok());
        if !noted || told == Some(can_run) {
            return noted;
        }
        told = Some(can_run);
        reports.send(E::from(ActionReport::CanRun(can_run))).is_ok()
    };
    let (mut worker, notes) = Worker::start(controls, Instant::now());
    if !report(notes, worker.can_run()) {
        return;
    }
    let mut trace = Trace::OFF;
    loop {
        let job = match worker.retry_in(Instant::now()) {
            Some(wait) => match jobs.recv_timeout(wait) {
                Ok(job) => Some(job),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match jobs.recv() {
                Ok(job) => Some(job),
                Err(_) => break,
            },
        };
        let notes = match job {
            Some(Control::Trace(next)) => {
                trace = next;
                continue;
            },
            Some(Control::Job(job)) => {
                let ((session, rule), cause) = job.traced();
                let (starts, ends) = job.trace_events();
                let started = trace.wants(starts.category()).then(Instant::now);
                trace.record(starts, |record| Record {
                    session: Some(session),
                    item: Some(rule.0),
                    cause,
                    ..record
                });
                let done = worker.job(job, screen, Instant::now);
                trace.record(ends, |record| Record {
                    session: Some(session),
                    item: Some(rule.0),
                    took: started.map(|started| record.at.saturating_duration_since(started)),
                    cause,
                    detail: Detail::Note(if done.failed { "failed" } else { "ok" }),
                    ..record
                });
                done.notes
            },
            None => worker.retry(Instant::now),
        };
        if !report(notes, worker.can_run()) {
            break;
        }
    }
    // Nothing reads a note once the owner stopped, so a failed send is fine.
    let notes = worker.finish();
    report(notes, worker.can_run());
}

/// The action thread's state: the journal once the controls are made, and
/// what it needs to make them again until then.
struct Worker<C: Controls, F> {
    /// Makes the controls.
    make: F,
    /// The journal, or why the controls are missing.
    actions: Retrying<Actions<Owner, C>>,
}

impl<C, F> Worker<C, F>
where
    C: Controls,
    F: FnMut() -> io::Result<C>,
{
    /// Makes the controls, and says so in the log when they cannot be made.
    fn start(mut make: F, now: Instant) -> (Self, Vec<String>) {
        let actions = Retrying::new(make().map(Actions::new), now);
        let notes = actions
            .get()
            .err()
            .map(|error| {
                format!(
                    "actions cannot run yet, so the controls are made again, waiting longer after each failure: {error}"
                )
            })
            .into_iter()
            .collect();
        (Self { make, actions }, notes)
    }

    /// Runs `job`, after making the controls again if they are missing and
    /// their wait is over, then retries the pending restores, as
    /// [`Actions::retry_restores`] does. They come after the job, so a pending restore of a target the job
    /// changes is taken over by the job instead of being sent just before
    /// it.
    fn job<S: System + Capture>(
        &mut self,
        job: Job,
        screen: &S,
        mut now: impl FnMut() -> Instant,
    ) -> Done {
        let mut notes = self.make_again(&mut now);
        let actions = match self.actions.get_mut() {
            Ok(actions) => actions,
            Err(error) => {
                // A job that comes while the controls are missing changes
                // nothing, so putting back has nothing to put back.
                let (automation, what) = match &job {
                    Job::Run { automation, .. } => (automation, "its actions"),
                    Job::Undo {
                        automation, steps, ..
                    } if steps.iter().any(|step| matches!(step, UndoStep::Run(_))) => {
                        (automation, "its undo's actions")
                    },
                    Job::Undo { .. } => {
                        return Done {
                            notes,
                            failed: false,
                        };
                    },
                };
                notes.push(format!(
                    "{automation}: {what} did not run, because the controls cannot be made: {error}"
                ));
                return Done {
                    notes,
                    failed: true,
                };
            },
        };
        let failed = match job {
            Job::Run {
                owner,
                automation,
                watched,
                actions: steps,
                clicks,
                keeps,
                ..
            } => {
                let mut failed = false;
                for (step, number) in steps.iter().zip(1_usize..) {
                    let ran = run_action(actions, screen, owner, step, keeps, &clicks, &watched);
                    failed |= noted(ran, &automation, &format!("action {number}"), &mut notes);
                }
                failed
            },
            Job::Undo {
                owner,
                automation,
                watched,
                steps,
                clicks,
                ..
            } => {
                let mut failed = false;
                for (step, number) in steps.iter().zip(1_usize..) {
                    let ran = match step {
                        UndoStep::PutBack => match actions.release(owner, &mut now) {
                            Ok(()) => Ok(None),
                            Err(error) => Err(format!("{error}, so it is tried again")),
                        },
                        // What an undo's action changes stays, as a rule's
                        // without putting back does.
                        UndoStep::Run(action) => run_action(
                            actions,
                            screen,
                            owner,
                            action,
                            Keeps::Permanent,
                            &clicks,
                            &watched,
                        ),
                    };
                    failed |= noted(ran, &automation, &format!("undo step {number}"), &mut notes);
                }
                failed
            },
        };
        notes.extend(given_up(actions.retry_restores(now())));
        Done { notes, failed }
    }

    /// Whether the controls are made, so actions can run.
    fn can_run(&self) -> bool {
        self.actions.get().is_ok()
    }

    /// When no job came in time: makes the controls again if they are
    /// missing and their wait is over, or else retries the pending restores,
    /// as [`Actions::retry_restores`] does: every volume restore,
    /// and each media restore whose wait is over.
    fn retry(&mut self, mut now: impl FnMut() -> Instant) -> Vec<String> {
        match self.actions.get_mut() {
            Ok(actions) => given_up(actions.retry_restores(now()))
                .into_iter()
                .collect(),
            Err(_) => self.make_again(now),
        }
    }

    /// Gives each pending restore a last try, when no job will come.
    fn finish(&mut self) -> Vec<String> {
        let Ok(actions) = self.actions.get_mut() else {
            return Vec::new();
        };
        actions
            .last_try()
            .err()
            .map(|error| format!("a restore failed on its last try, as actions stop: {error}"))
            .into_iter()
            .collect()
    }

    /// How long to wait at `now` for a job before [`Worker::retry`], or
    /// `None` to wait for one however long it takes.
    fn retry_in(&self, now: Instant) -> Option<Duration> {
        let due = match self.actions.get() {
            Ok(actions) => actions.next_retry(),
            Err(_) => self.actions.retry_at(),
        };
        due.map(|due| due.saturating_duration_since(now))
    }

    /// Makes the controls again if they are missing and their wait is over.
    fn make_again(&mut self, now: impl FnMut() -> Instant) -> Vec<String> {
        let make = &mut self.make;
        if self.actions.make_again(now, || make().map(Actions::new)) {
            vec!["actions can run now".to_owned()]
        } else {
            Vec::new()
        }
    }
}

/// Runs `action` for `owner`, keeping what `keeps` says: a click is placed
/// on `screen` with `clicks`, and every action runs for `watched`. Answers
/// what the log says it did, if it says anything, or why it failed.
fn run_action<C: Controls, S: System + Capture>(
    actions: &mut Actions<Owner, C>,
    screen: &S,
    owner: Owner,
    action: &Action,
    keeps: Keeps,
    clicks: &ClickTargets,
    watched: &Watched,
) -> Result<Option<String>, String> {
    match Performable::try_from(action) {
        Err(wanted) => click_now(actions, screen, wanted, clicks, watched),
        Ok(step) => actions
            .perform(owner, step, keeps, watched)
            .map(|()| None)
            .map_err(|error| error.to_string()),
    }
}

/// Adds the log line of what `ran` did, at `step` of `automation`, to
/// `notes`, and answers whether it failed.
fn noted(
    ran: Result<Option<String>, String>,
    automation: &str,
    step: &str,
    notes: &mut Vec<String>,
) -> bool {
    match ran {
        Ok(Some(did)) => {
            notes.push(format!("{automation}: {step} {did}"));
            false
        },
        Ok(None) => false,
        Err(error) => {
            notes.push(format!("{automation}: {step} failed: {error}"));
            true
        },
    }
}

/// Places `wanted` on `screen` with `clicks` and clicks it for `watched`.
/// Answers what the log says it did, if it says anything, or why it did not
/// click.
fn click_now<C: Controls, S: System + Capture>(
    actions: &mut Actions<Owner, C>,
    screen: &S,
    wanted: &Click,
    clicks: &ClickTargets,
    watched: &Watched,
) -> Result<Option<String>, String> {
    let placed = click::place(screen, wanted, clicks)?;
    appytappy_actions::click(actions.input(), &placed, watched)
        .map(|()| sent(&placed))
        .map_err(|error| error.to_string())
}

/// What the log says `click` did once it ran without an error, after the
/// automation and the action's number, or `None` for a click that needs no
/// line. A click sent as messages was only sent: its application may
/// ignore it, and nothing reports whether it acted on it, so the log says
/// so each time.
fn sent(click: &PlacedClick) -> Option<String> {
    match click.delivery {
        ClickDelivery::Cursor { .. } => None,
        ClickDelivery::Message => Some(format!(
            "sent its click to {app}'s window; nothing tells AppyTappy whether {app} acted on it",
            app = click.app
        )),
    }
}

/// The log line for a restore that failed again and is given up.
fn given_up(retried: Result<(), ActionError>) -> Option<String> {
    let error = retried.err()?;
    Some(format!(
        "a media restore failed again, so it is given up: {error}"
    ))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;

    use appytappy_actions::{
        Input, MEDIA_RETRY, MediaSession, MouseEvent, MouseMessage, Press, Stroke, VOLUME_RETRY,
        Volume,
    };
    use appytappy_config::action::{
        MediaCommand, MediaTarget, Modifier, OpenTarget, VolumeLevel, VolumeTarget,
    };
    use appytappy_config::click::{ClickAt, ClickButton, Corner, Spot};
    use appytappy_config::process::ProcessId;

    use appytappy_sources::system::Unsupported;

    use appytappy_engine::RuleIndex;

    use super::*;
    use crate::model::SessionId;

    /// One media session that plays until paused, and a system volume when
    /// `volume` holds one.
    struct OnePlayer {
        playing: bool,
        commands: Sender<MediaCommand>,
        /// How many play commands it refuses before it obeys.
        refusals: u32,
        volume: Option<VolumeLevel>,
        /// Whether setting the volume fails, as on a disconnected device.
        unplugged: bool,
        input: Posts,
    }

    /// Input with no keyboard and no cursor, whose every window is 200 by
    /// 100 at (1000, 500) on the screen, has no child, takes every click in
    /// its client area, and keeps each message posted to it.
    #[derive(Default)]
    struct Posts(Vec<(u64, MouseEvent, (i16, i16))>);

    fn no_input<T>() -> io::Result<T> {
        Err(io::ErrorKind::Unsupported.into())
    }

    impl Input for Posts {
        fn focused_process(&mut self) -> io::Result<Option<ProcessId>> {
            Ok(None)
        }

        fn held_modifiers(&mut self) -> io::Result<Vec<Modifier>> {
            no_input()
        }

        fn send_strokes(&mut self, _strokes: &[Stroke]) -> io::Result<usize> {
            no_input()
        }

        fn front_window(&mut self) -> io::Result<Option<u64>> {
            no_input()
        }

        fn window_at(&mut self, _x: i32, _y: i32) -> io::Result<Option<u64>> {
            no_input()
        }

        fn bring_to_front(&mut self, _window: u64) -> io::Result<bool> {
            no_input()
        }

        fn cursor(&mut self) -> io::Result<(i32, i32)> {
            no_input()
        }

        fn move_cursor(&mut self, _x: i32, _y: i32) -> io::Result<()> {
            no_input()
        }

        fn buttons_held(&mut self) -> io::Result<bool> {
            no_input()
        }

        fn send_presses(&mut self, _presses: &[Press]) -> io::Result<usize> {
            no_input()
        }

        fn hold(&mut self, _time: Duration) {}

        fn own_place(&mut self, _window: u64, x: i32, y: i32) -> io::Result<(i32, i32)> {
            Ok((x, y))
        }

        fn client_point(&mut self, _window: u64, x: i32, y: i32) -> io::Result<(i32, i32)> {
            Ok((
                x.checked_sub(1000).expect("on the screen"),
                y.checked_sub(500).expect("on the screen"),
            ))
        }

        fn client_size(&mut self, _window: u64) -> io::Result<(i32, i32)> {
            Ok((200, 100))
        }

        fn top_child(&mut self, _window: u64) -> io::Result<Option<u64>> {
            Ok(None)
        }

        fn below(&mut self, _window: u64) -> io::Result<Option<u64>> {
            Ok(None)
        }

        fn style(&mut self, _window: u64) -> io::Result<u32> {
            // Visible, and not disabled.
            Ok(0x1000_0000)
        }

        fn bounds(&mut self, _window: u64) -> io::Result<(i32, i32, i32, i32)> {
            Ok((1000, 500, 1200, 600))
        }

        fn hit_test(
            &mut self,
            _window: u64,
            _at: (i16, i16),
            _wait: Duration,
        ) -> io::Result<usize> {
            // The place is in the window's client area.
            Ok(1)
        }

        fn now(&mut self) -> Instant {
            Instant::now()
        }

        fn class_style(&mut self, _window: u64) -> io::Result<u32> {
            Ok(0)
        }

        fn post(&mut self, window: u64, message: MouseMessage) -> io::Result<()> {
            self.0.push((window, message.event, message.at));
            Ok(())
        }
    }

    impl OnePlayer {
        fn new(commands: Sender<MediaCommand>) -> Self {
            Self {
                playing: true,
                commands,
                refusals: 0,
                volume: None,
                unplugged: false,
                input: Posts::default(),
            }
        }
    }

    impl Controls for OnePlayer {
        type Media = ();
        type Volume = ();
        type Input = Posts;

        fn input(&mut self) -> &mut Posts {
            &mut self.input
        }

        fn current_media(&mut self) -> io::Result<Option<MediaSession<()>>> {
            Ok(Some(MediaSession {
                key: (),
                app: "Player.exe".to_owned(),
                playing: self.playing,
            }))
        }

        fn media_sessions(&mut self) -> io::Result<Vec<MediaSession<()>>> {
            Ok(self.current_media()?.into_iter().collect())
        }

        fn media_command(&mut self, (): &(), command: MediaCommand) -> io::Result<bool> {
            self.commands.send(command).map_err(io::Error::other)?;
            if command == MediaCommand::Play
                && let Some(left) = self.refusals.checked_sub(1)
            {
                self.refusals = left;
                return Ok(false);
            }
            self.playing = command == MediaCommand::Play;
            Ok(true)
        }

        fn system_volume(&mut self) -> io::Result<Option<Volume<()>>> {
            Ok(self.volume.map(|level| Volume { key: (), level }))
        }

        fn app_volumes(&mut self) -> io::Result<Vec<(String, Volume<()>)>> {
            Ok(Vec::new())
        }

        fn set_volume(&mut self, (): &(), level: VolumeLevel) -> io::Result<bool> {
            if self.unplugged {
                return Err(io::Error::other("the device is unplugged"));
            }
            self.volume = Some(level);
            Ok(true)
        }

        fn open(&mut self, _target: &OpenTarget) -> io::Result<()> {
            Ok(())
        }

        fn play_sound(&mut self, _file: &Path) -> io::Result<bool> {
            Ok(true)
        }
    }

    const OWNER: Owner = (SessionId(1), RuleIndex(0));

    const AUTOMATION: &str = "Pause near the end";

    fn percent(percent: u8) -> VolumeLevel {
        VolumeLevel::from_percent(percent).expect("in range")
    }

    fn pause_then_mute() -> Box<[Action]> {
        Box::new([
            Action::Media {
                target: MediaTarget::Current,
                command: MediaCommand::Pause,
            },
            Action::SetVolume {
                target: VolumeTarget::System,
                level: percent(0),
            },
        ])
    }

    fn fire(actions: Box<[Action]>) -> Job {
        Job::Run {
            owner: OWNER,
            automation: AUTOMATION.to_owned(),
            watched: Watched {
                process: ProcessId::new(7),
                executable: "Example.exe".to_owned(),
            },
            actions,
            clicks: Arc::default(),
            keeps: Keeps::ForRelease,
            cause: None,
        }
    }

    fn watched() -> Watched {
        Watched {
            process: ProcessId::new(7),
            executable: "Example.exe".to_owned(),
        }
    }

    /// The undo of `owner`'s automation `automation`: `steps`, released by
    /// the reading that arrived at `cause`.
    fn undo(owner: Owner, automation: &str, steps: Box<[UndoStep]>, cause: Option<Instant>) -> Job {
        Job::Undo {
            owner,
            automation: automation.to_owned(),
            watched: watched(),
            steps,
            clicks: Arc::default(),
            cause,
        }
    }

    /// The undo that puts back what [`fire`] changed.
    fn release() -> Job {
        undo(OWNER, AUTOMATION, Box::new([UndoStep::PutBack]), None)
    }

    /// Makes `player` once; any later call fails.
    fn once(player: OnePlayer) -> impl FnMut() -> io::Result<OnePlayer> {
        let mut player = Some(player);
        move || player.take().ok_or_else(|| io::Error::other("made twice"))
    }

    #[test]
    fn jobs_run_in_order_and_failures_name_the_automation_and_action() {
        let (jobs, received) = mpsc::channel();
        let (failures, failed) = mpsc::channel::<ActionReport>();
        jobs.send(Control::Job(fire(pause_then_mute())))
            .expect("send");
        jobs.send(Control::Job(release())).expect("send");
        drop(jobs);
        let (commands, sent) = mpsc::channel();
        run(
            once(OnePlayer::new(commands)),
            &Unsupported,
            &received,
            &failures,
        );
        assert_eq!(
            sent.try_iter().collect::<Vec<_>>(),
            [MediaCommand::Pause, MediaCommand::Play],
            "the undo plays what the run paused"
        );
        assert_eq!(
            failed.try_iter().collect::<Vec<_>>(),
            [
                ActionReport::CanRun(true),
                ActionReport::Note(
                    "Pause near the end: action 2 failed: the volume target has no audio session"
                        .to_owned()
                )
            ]
        );
    }

    #[test]
    fn each_job_is_traced_when_it_starts_and_when_it_is_done() {
        let (trace, entries) = crate::trace::Trace::for_test(
            1,
            &[appytappy_config::settings_file::TraceCategory::Actions],
        );
        let fired_by = Instant::now();
        let released_by = fired_by
            .checked_add(Duration::from_millis(5))
            .expect("in range");
        let (jobs, received) = mpsc::channel();
        jobs.send(Control::Trace(trace)).expect("send");
        let mut run_job = fire(pause_then_mute());
        if let Job::Run { cause, .. } = &mut run_job {
            *cause = Some(fired_by);
        }
        jobs.send(Control::Job(run_job)).expect("send");
        jobs.send(Control::Job(undo(
            OWNER,
            AUTOMATION,
            Box::new([UndoStep::PutBack]),
            Some(released_by),
        )))
        .expect("send");
        drop(jobs);
        let (reports, _reported) = mpsc::channel::<ActionReport>();
        let (commands, _sent) = mpsc::channel();
        run(
            once(OnePlayer::new(commands)),
            &Unsupported,
            &received,
            &reports,
        );
        let rows: Vec<_> = crate::trace::sent(&entries)
            .into_iter()
            .map(|record| {
                (
                    record.what,
                    record.session,
                    record.item,
                    record.took.is_some(),
                    record.cause,
                    record.detail,
                )
            })
            .collect();
        let (session, rule) = (Some(OWNER.0), Some(OWNER.1.0));
        let (fired, released) = (Some(fired_by), Some(released_by));
        assert_eq!(
            rows,
            [
                (What::Started, session, rule, false, fired, Detail::None),
                (
                    What::Done,
                    session,
                    rule,
                    true,
                    fired,
                    Detail::Note("failed")
                ),
                (What::Undoing, session, rule, false, released, Detail::None),
                (
                    What::Undone,
                    session,
                    rule,
                    true,
                    released,
                    Detail::Note("ok")
                ),
            ],
            "the run's second action fails and the undo works"
        );
    }

    #[test]
    fn controls_that_cannot_start_are_made_again_after_a_growing_wait() {
        let (commands, sent) = mpsc::channel();
        let mut player = Some(OnePlayer::new(commands));
        let mut tries = Vec::new();
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let (mut worker, notes) = Worker::start(
            || {
                tries.push(());
                match tries.len() {
                    1..=3 => Err(io::Error::other("no audio")),
                    _ => player.take().ok_or_else(|| io::Error::other("made twice")),
                }
            },
            start,
        );
        assert_eq!(
            notes,
            [
                "actions cannot run yet, so the controls are made again, waiting longer after each failure: no audio"
            ]
        );
        assert!(!worker.can_run());
        assert_eq!(worker.retry_in(start), Some(Duration::from_secs(1)));
        let not_run = [
            "Pause near the end: its actions did not run, because the controls cannot be made: no audio",
        ];
        // The first wait is a second; each failure doubles it.
        for (seconds, expected) in [
            (0, &not_run[..]),
            (1, &not_run[..]),
            (2, &not_run[..]),
            (3, &not_run[..]),
            (6, &not_run[..]),
        ] {
            assert_eq!(
                worker
                    .job(fire(pause()), &Unsupported, || at(seconds))
                    .notes,
                expected,
                "at {seconds}s"
            );
        }
        assert_eq!(
            worker.job(release(), &Unsupported, || at(6)).notes,
            Vec::<String>::new(),
            "nothing to put back"
        );
        let play = Box::new([UndoStep::PutBack, UndoStep::Run(pause()[0].clone())]);
        assert_eq!(
            worker
                .job(undo(OWNER, AUTOMATION, play, None), &Unsupported, || at(6))
                .notes,
            [
                "Pause near the end: its undo's actions did not run, because the controls cannot be made: no audio"
            ]
        );
        assert_eq!(worker.retry_in(at(6)), Some(Duration::from_secs(1)));
        assert_eq!(worker.retry(|| at(6)), Vec::<String>::new(), "not due yet");
        assert_eq!(
            worker.job(fire(pause()), &Unsupported, || at(7)).notes,
            ["actions can run now"],
            "the fourth try works, at 1 + 2 + 4 seconds"
        );
        assert!(worker.can_run());
        assert_eq!(sent.try_iter().collect::<Vec<_>>(), [MediaCommand::Pause]);
        drop(worker);
        assert_eq!(tries.len(), 4, "made at 0, 1, 3 and 7 seconds");
    }

    #[test]
    fn the_owner_hears_when_actions_cannot_run_and_when_they_can_again() {
        let (jobs, received) = mpsc::channel::<Control>();
        let (reports, reported) = mpsc::channel::<ActionReport>();
        let (commands, _sent) = mpsc::channel();
        let mut player = Some(OnePlayer::new(commands));
        let mut tries = 0_u8;
        let make = move || {
            tries = tries.saturating_add(1);
            if tries == 1 {
                return Err(io::Error::other("no audio"));
            }
            player.take().ok_or_else(|| io::Error::other("made twice"))
        };
        let actor = std::thread::spawn(move || run(make, &Unsupported, &received, &reports));
        // No automation fires: the wait alone makes the controls again.
        let patience = Duration::from_secs(5);
        let heard: Vec<ActionReport> = (0..4)
            .map(|_| reported.recv_timeout(patience).expect("a report"))
            .collect();
        drop(jobs);
        actor.join().expect("the thread ends when the jobs stop");
        assert_eq!(
            heard,
            [
                ActionReport::Note(
                    "actions cannot run yet, so the controls are made again, waiting longer after each failure: no audio"
                        .to_owned()
                ),
                ActionReport::CanRun(false),
                ActionReport::Note("actions can run now".to_owned()),
                ActionReport::CanRun(true),
            ]
        );
        assert_eq!(reported.try_iter().count(), 0, "said once each");
    }

    fn pause() -> Box<[Action]> {
        Box::new([Action::Media {
            target: MediaTarget::Current,
            command: MediaCommand::Pause,
        }])
    }

    #[test]
    fn a_failed_media_restore_is_tried_once_more_after_its_wait() {
        let (commands, sent) = mpsc::channel();
        let mut player = OnePlayer::new(commands);
        player.refusals = 2;
        let start = Instant::now();
        let (mut worker, notes) = Worker::start(once(player), start);
        assert_eq!(notes, Vec::<String>::new());
        assert_eq!(
            worker.job(fire(pause()), &Unsupported, || start).notes,
            Vec::<String>::new()
        );
        // A blocked player takes longer to refuse than the entire retry delay.
        let failed_at = start + MEDIA_RETRY + Duration::from_secs(1);
        let mut commands_sent = Vec::new();
        let clock = || {
            commands_sent.extend(sent.try_iter());
            if commands_sent.contains(&MediaCommand::Play) {
                failed_at
            } else {
                start
            }
        };
        assert_eq!(
            worker.job(release(), &Unsupported, clock).notes,
            [
                "Pause near the end: undo step 1 failed: the media session did not take the command, so it is tried again"
            ]
        );
        assert_eq!(worker.retry_in(failed_at), Some(MEDIA_RETRY));
        let soon = failed_at + Duration::from_millis(500);
        assert_eq!(
            worker.retry_in(soon),
            Some(MEDIA_RETRY.saturating_sub(Duration::from_millis(500)))
        );
        assert_eq!(worker.retry(|| soon), Vec::<String>::new(), "not due yet");
        assert_eq!(
            worker.retry(|| failed_at + MEDIA_RETRY),
            [
                "a media restore failed again, so it is given up: the media session did not take the command"
            ]
        );
        assert_eq!(worker.retry_in(failed_at + MEDIA_RETRY), None);
        commands_sent.extend(sent.try_iter());
        assert_eq!(
            commands_sent,
            [MediaCommand::Pause, MediaCommand::Play, MediaCommand::Play]
        );
    }

    #[test]
    fn a_release_soon_after_leaves_a_failed_media_restore_to_its_wait() {
        let (commands, sent) = mpsc::channel();
        let mut player = OnePlayer::new(commands);
        player.refusals = 1;
        player.volume = Some(percent(80));
        let start = Instant::now();
        let (mut worker, _notes) = Worker::start(once(player), start);
        let other = (SessionId(2), RuleIndex(0));
        let mute = Box::new([Action::SetVolume {
            target: VolumeTarget::System,
            level: percent(0),
        }]);
        worker.job(fire(pause()), &Unsupported, || start);
        worker.job(
            Job::Run {
                owner: other,
                automation: "Mute".to_owned(),
                watched: Watched {
                    process: ProcessId::new(7),
                    executable: "Example.exe".to_owned(),
                },
                actions: mute,
                clicks: Arc::default(),
                keeps: Keeps::ForRelease,
                cause: None,
            },
            &Unsupported,
            || start,
        );
        assert_eq!(
            worker.job(release(), &Unsupported, || start).notes.len(),
            1,
            "the play is refused"
        );
        let soon = start + Duration::from_millis(10);
        let undo_other = undo(other, "Mute", Box::new([UndoStep::PutBack]), None);
        assert_eq!(
            worker.job(undo_other, &Unsupported, || soon).notes,
            Vec::<String>::new()
        );
        assert_eq!(
            sent.try_iter().collect::<Vec<_>>(),
            [MediaCommand::Pause, MediaCommand::Play],
            "the second release does not try the play again"
        );
        assert_eq!(
            worker.retry_in(soon),
            Some(MEDIA_RETRY.saturating_sub(Duration::from_millis(10)))
        );
        assert_eq!(worker.retry(|| start + MEDIA_RETRY), Vec::<String>::new());
        assert_eq!(sent.try_iter().collect::<Vec<_>>(), [MediaCommand::Play]);
        assert!(controls(&mut worker).playing, "the music plays again");
    }

    #[test]
    fn a_job_that_changes_a_pending_target_takes_its_restore_over() {
        let (commands, sent) = mpsc::channel();
        let mut player = OnePlayer::new(commands);
        player.refusals = 1;
        let start = Instant::now();
        let (mut worker, _notes) = Worker::start(once(player), start);
        worker.job(fire(pause()), &Unsupported, || start);
        assert_eq!(
            worker.job(release(), &Unsupported, || start).notes.len(),
            1,
            "the play is refused"
        );
        let due = start + MEDIA_RETRY;
        assert_eq!(
            worker.job(fire(pause()), &Unsupported, || due).notes,
            Vec::<String>::new()
        );
        assert_eq!(
            sent.try_iter().collect::<Vec<_>>(),
            [MediaCommand::Pause, MediaCommand::Play],
            "the pause that comes is not undone just before it"
        );
        assert_eq!(worker.retry_in(due), None, "the job took the restore over");
        assert_eq!(
            worker.job(release(), &Unsupported, || due).notes,
            Vec::<String>::new()
        );
        assert_eq!(sent.try_iter().collect::<Vec<_>>(), [MediaCommand::Play]);
    }

    #[test]
    fn restores_still_pending_when_the_jobs_stop_get_a_last_try() {
        let (jobs, received) = mpsc::channel();
        let (failures, failed) = mpsc::channel::<ActionReport>();
        let (commands, sent) = mpsc::channel();
        let mut player = OnePlayer::new(commands);
        player.refusals = 2;
        jobs.send(Control::Job(fire(pause()))).expect("send");
        jobs.send(Control::Job(release())).expect("send");
        drop(jobs);
        run(once(player), &Unsupported, &received, &failures);
        assert_eq!(
            sent.try_iter().collect::<Vec<_>>(),
            [MediaCommand::Pause, MediaCommand::Play, MediaCommand::Play],
            "the restore is tried before its wait is over"
        );
        assert_eq!(
            failed.try_iter().collect::<Vec<_>>(),
            [
                ActionReport::CanRun(true),
                ActionReport::Note(
                    "Pause near the end: undo step 1 failed: the media session did not take the command, so it is tried again".to_owned()
                ),
                ActionReport::Note(
                    "a restore failed on its last try, as actions stop: the media session did not take the command".to_owned()
                ),
            ]
        );
    }

    /// A click sent as messages to a spot 10 across and 5 down the window
    /// of the application `target`.
    fn posted_click() -> Click {
        Click::new(
            "target",
            ClickButton::Left,
            ClickDelivery::Message,
            ClickAt::Spot(Spot::new(Corner::TopLeft, 10, 5).expect("valid")),
        )
        .expect("valid")
    }

    #[test]
    fn a_click_sent_as_messages_is_logged_as_sent_not_as_done() {
        let (commands, _sent) = mpsc::channel();
        let (mut worker, _notes) = Worker::start(once(OnePlayer::new(commands)), Instant::now());
        let click = posted_click();
        let targets = crate::click::tests::targets(std::slice::from_ref(&click));
        let mut job = fire(Box::new([Action::Click(click)]));
        if let Job::Run { clicks, .. } = &mut job {
            *clicks = Arc::new(targets);
        }
        let done = worker.job(job, &crate::click::tests::Screen::new(), Instant::now);
        assert_eq!(
            done.notes,
            [format!(
                "{AUTOMATION}: action 1 sent its click to Target App's window; nothing tells \
                 AppyTappy whether Target App acted on it"
            )]
        );
        assert!(!done.failed, "a click that was sent did not fail");
        let (left, at) = (appytappy_actions::MouseButton::Left, (10, 5));
        assert_eq!(
            controls(&mut worker).input.0,
            [
                (9, MouseEvent::Move, at),
                (9, MouseEvent::Down(left), at),
                (9, MouseEvent::Up(left), at)
            ]
        );
        let cursor = PlacedClick {
            window: 9,
            process: ProcessId::new(8),
            app: "Target App".to_owned(),
            at: (0, 0),
            button: ClickButton::Left,
            delivery: ClickDelivery::Cursor { return_focus: true },
        };
        assert_eq!(sent(&cursor), None, "a click with the cursor needs no line");
    }

    #[test]
    fn a_click_is_placed_before_it_clicks_and_says_why_it_was_not() {
        let (commands, _sent) = mpsc::channel();
        let (mut worker, _notes) = Worker::start(once(OnePlayer::new(commands)), Instant::now());
        let steps = Box::new([Action::Click(posted_click()), pause()[0].clone()]);
        assert_eq!(
            worker.job(fire(steps), &Unsupported, Instant::now).notes,
            [format!(
                "{AUTOMATION}: action 1 failed: the application target it clicks in was not loaded"
            )],
            "the click is not placed, and the pause still runs"
        );
    }

    #[test]
    fn an_undo_runs_its_steps_in_order_and_what_its_actions_change_stays() {
        let (commands, _sent) = mpsc::channel();
        let mut player = OnePlayer::new(commands);
        player.volume = Some(percent(80));
        let (mut worker, _notes) = Worker::start(once(player), Instant::now());
        let volume = |level| Action::SetVolume {
            target: VolumeTarget::System,
            level: percent(level),
        };
        assert_eq!(
            worker
                .job(fire(Box::new([volume(0)])), &Unsupported, Instant::now)
                .notes,
            Vec::<String>::new()
        );
        // Putting back first sets 80 again, then the action sets 50.
        let steps = Box::new([UndoStep::PutBack, UndoStep::Run(volume(50))]);
        assert_eq!(
            worker
                .job(
                    undo(OWNER, AUTOMATION, steps, None),
                    &Unsupported,
                    Instant::now
                )
                .notes,
            Vec::<String>::new()
        );
        assert_eq!(controls(&mut worker).volume, Some(percent(50)));
        // A later automation that puts back finds the undo's change permanent.
        let later = (SessionId(1), RuleIndex(1));
        let job = Job::Run {
            owner: later,
            automation: "Later".to_owned(),
            watched: watched(),
            actions: Box::new([volume(10)]),
            clicks: Arc::default(),
            keeps: Keeps::ForRelease,
            cause: None,
        };
        worker.job(job, &Unsupported, Instant::now);
        let put_back = Box::new([UndoStep::PutBack]);
        worker.job(
            undo(later, "Later", put_back, None),
            &Unsupported,
            Instant::now,
        );
        assert_eq!(controls(&mut worker).volume, Some(percent(50)));
        // A failed undo action is logged by its step, and the rest still runs.
        let steps = Box::new([
            UndoStep::Run(Action::Click(posted_click())),
            UndoStep::Run(volume(30)),
        ]);
        let done = worker.job(
            undo(OWNER, AUTOMATION, steps, None),
            &Unsupported,
            Instant::now,
        );
        assert!(done.failed);
        assert_eq!(
            done.notes,
            [format!(
                "{AUTOMATION}: undo step 1 failed: the application target it clicks in was not loaded"
            )]
        );
        assert_eq!(controls(&mut worker).volume, Some(percent(30)));
    }

    /// The controls of a worker that made them.
    fn controls<F>(worker: &mut Worker<OnePlayer, F>) -> &mut OnePlayer {
        let Ok(actions) = worker.actions.get_mut() else {
            panic!("the controls were made");
        };
        actions.controls()
    }

    #[test]
    fn a_failed_volume_restore_is_tried_on_later_jobs_and_now_and_then() {
        let (commands, _sent) = mpsc::channel();
        let mut player = OnePlayer::new(commands);
        player.volume = Some(percent(80));
        let now = Instant::now();
        let (mut worker, _notes) = Worker::start(once(player), now);
        let mute = || {
            Box::new([Action::SetVolume {
                target: VolumeTarget::System,
                level: percent(0),
            }])
        };
        assert_eq!(
            worker.job(fire(mute()), &Unsupported, Instant::now).notes,
            Vec::<String>::new()
        );
        controls(&mut worker).unplugged = true;
        assert_eq!(
            worker.job(release(), &Unsupported, || now).notes.len(),
            1,
            "the failed undo is logged"
        );
        assert_eq!(worker.retry_in(now), Some(VOLUME_RETRY));
        assert_eq!(
            worker.retry(|| now),
            Vec::<String>::new(),
            "a volume restore is never given up"
        );
        assert_eq!(controls(&mut worker).volume, Some(percent(0)));
        controls(&mut worker).unplugged = false;
        let next = undo(
            (SessionId(2), RuleIndex(0)),
            "Another",
            Box::new([UndoStep::PutBack]),
            None,
        );
        assert_eq!(
            worker.job(next, &Unsupported, Instant::now).notes,
            Vec::<String>::new()
        );
        assert_eq!(
            controls(&mut worker).volume,
            Some(percent(80)),
            "a later job puts it back"
        );
        assert_eq!(worker.retry_in(now), None);
    }

    #[test]
    fn a_failed_media_restore_is_tried_again_when_no_job_comes() {
        let (jobs, received) = mpsc::channel();
        let (failures, failed) = mpsc::channel::<ActionReport>();
        let (commands, sent) = mpsc::channel();
        let mut player = OnePlayer::new(commands);
        player.refusals = 1;
        jobs.send(Control::Job(fire(pause()))).expect("send");
        jobs.send(Control::Job(release())).expect("send");
        let actor =
            std::thread::spawn(move || run(once(player), &Unsupported, &received, &failures));
        let patience = MEDIA_RETRY.saturating_mul(3);
        for expected in [MediaCommand::Pause, MediaCommand::Play, MediaCommand::Play] {
            assert_eq!(sent.recv_timeout(patience), Ok(expected));
        }
        drop(jobs);
        actor.join().expect("the thread ends when the jobs stop");
        assert_eq!(
            failed.try_iter().collect::<Vec<_>>(),
            [
                ActionReport::CanRun(true),
                ActionReport::Note(
                    "Pause near the end: undo step 1 failed: the media session did not take the command, so it is tried again".to_owned()
                ),
            ],
            "the retry worked, so only the first failure is logged"
        );
    }
}
