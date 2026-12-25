//! Runs each action through [`Controls`] and keeps the journal that lets
//! releasing a rule whose undo puts back restore what its actions changed.

use std::time::{Duration, Instant};

use appytappy_config::action::{
    Action, KeyChord, MediaCommand, MediaTarget, OpenTarget, SoundFile, VolumeLevel, VolumeTarget,
};
use appytappy_config::click::Click;
use appytappy_config::process::ProcessId;

use crate::{ActionError, Controls, MediaSession, Volume, keys};

/// How long a failed media restore waits before its one more try.
pub const MEDIA_RETRY: Duration = Duration::from_secs(2);

/// How long a failed volume restore waits before it is tried again, unless
/// an action comes first.
pub const VOLUME_RETRY: Duration = Duration::from_secs(10);

/// An action that [`Actions::perform`] runs: every action but a click,
/// whose place on the screen its caller finds and which runs through
/// [`crate::click`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Performable<'a> {
    /// Controls a media session.
    Media {
        /// The session to control.
        target: &'a MediaTarget,
        /// What to do.
        command: MediaCommand,
    },
    /// Sets a volume.
    SetVolume {
        /// Whose volume to set.
        target: &'a VolumeTarget,
        /// The level to set.
        level: VolumeLevel,
    },
    /// Presses keys.
    PressKeys(&'a KeyChord),
    /// Opens a program, a file, or a web link.
    Open(&'a OpenTarget),
    /// Starts playing a WAV file.
    PlaySound(&'a SoundFile),
}

impl<'a> TryFrom<&'a Action> for Performable<'a> {
    /// The click, which its caller places and runs.
    type Error = &'a Click;

    fn try_from(action: &'a Action) -> Result<Self, &'a Click> {
        Ok(match action {
            Action::Media { target, command } => Self::Media {
                target,
                command: *command,
            },
            Action::SetVolume { target, level } => Self::SetVolume {
                target,
                level: *level,
            },
            Action::PressKeys(keys) => Self::PressKeys(keys),
            Action::Open(target) => Self::Open(target),
            Action::PlaySound(file) => Self::PlaySound(file),
            Action::Click(click) => return Err(click),
        })
    }
}

/// What the journal keeps of the changes one run of actions makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keeps {
    /// Each change, with the state before it, so [`Actions::release`] can
    /// undo it.
    ForRelease,
    /// Nothing, and the change is permanent: the journal forgets the
    /// targets it changed, so no earlier rule's release undoes it.
    Permanent,
    /// Nothing, and the journal stays as it is: a run that no rule fired,
    /// which no release follows. What earlier rules changed is still undone
    /// when they are released, to the state from before they changed it.
    Untouched,
}

/// The application whose automation runs an action: the process its session
/// follows, and that process's executable, such as `Example.exe`. A key
/// press presses keys only into that process's window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    /// The process.
    pub process: ProcessId,
    /// Its executable, for messages.
    pub executable: String,
}

/// What one restoring action changed: the target, its state before, and the
/// state the action left it in.
#[derive(Debug)]
enum Change<M, V> {
    /// Whether a media session plays.
    Media {
        session: M,
        before: bool,
        after: bool,
    },
    /// A volume control's level.
    Volume {
        control: V,
        before: VolumeLevel,
        after: VolumeLevel,
    },
}

impl<M, V> Change<M, V> {
    /// Whether a restore of it that failed is tried only once more. A media
    /// request that failed, such as one the player was too busy to answer in
    /// time, is worth one more try after a short wait, while a volume
    /// control can come back whenever its device does.
    const fn retried_once(&self) -> bool {
        matches!(self, Self::Media { .. })
    }
}

impl<M: PartialEq, V: PartialEq> Change<M, V> {
    fn same_target(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Media { session, .. }, Self::Media { session: other, .. }) => session == other,
            (Self::Volume { control, .. }, Self::Volume { control: other, .. }) => control == other,
            (Self::Media { .. }, Self::Volume { .. })
            | (Self::Volume { .. }, Self::Media { .. }) => false,
        }
    }

    /// Takes over the state `earlier` would have put back, because this
    /// change came after it on the same target.
    fn inherit(&mut self, earlier: Self) {
        match (self, earlier) {
            (
                Self::Media { before, .. },
                Self::Media {
                    before: original, ..
                },
            ) => *before = original,
            (
                Self::Volume { before, .. },
                Self::Volume {
                    before: original, ..
                },
            ) => {
                *before = original;
            },
            (Self::Media { .. }, Self::Volume { .. })
            | (Self::Volume { .. }, Self::Media { .. }) => {},
        }
    }
}

/// A released change whose restore failed.
#[derive(Debug)]
struct Pending<M, V> {
    change: Change<M, V>,
    retry: Retry,
}

/// When a pending restore is tried again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retry {
    /// Once more, at this time, and then given up: a media restore.
    Once(Instant),
    /// On every [`Actions::retry_restores`], and by this time at the latest,
    /// until it works: a volume restore.
    UntilItWorks(Instant),
}

impl Retry {
    /// The first retry of `change`, whose restore failed at `failed_at`.
    fn after<M, V>(change: &Change<M, V>, failed_at: Instant) -> Self {
        if change.retried_once() {
            Self::Once(failed_at.checked_add(MEDIA_RETRY).unwrap_or(failed_at))
        } else {
            Self::UntilItWorks(failed_at.checked_add(VOLUME_RETRY).unwrap_or(failed_at))
        }
    }

    /// When it is due.
    const fn due(self) -> Instant {
        match self {
            Self::Once(at) | Self::UntilItWorks(at) => at,
        }
    }
}

/// One entry of the restore journal.
#[derive(Debug)]
struct Entry<O, M, V> {
    owner: O,
    change: Change<M, V>,
}

/// Performs actions and restores what the rules whose undo puts back changed.
///
/// The journal records, for each action of a rule whose undo puts back, the
/// target it touched, that target's state just before, and the state it set.
/// Releasing a rule undoes its entries newest first. When a later entry by
/// another rule touched the same target, the release leaves the target alone
/// and hands its own "before" state to that entry, so the target goes back
/// to its original state only once the last rule that changed it is
/// released. An entry whose action changed nothing, such as pausing a
/// session that was already paused, still holds its target, but releasing
/// it sends nothing unless it took over another rule's "before" state.
///
/// A restore that fails is kept pending rather than forgotten:
/// [`Actions::retry_restores`] tries a volume restore again until it works,
/// such as once a disconnected headset returns, at least every
/// [`VOLUME_RETRY`], and a media restore once more, [`MEDIA_RETRY`] after it
/// failed. [`Actions::next_retry`] says when the next try is due. A volume restore of an audio
/// session that ended is dropped, because there is nothing left to put
/// back. A later change of the same target takes over a pending restore's
/// "before" state, as a later journal entry would, and a permanent change
/// drops it.
///
/// `O` names a rule: the runtime passes the watched app and the rule's
/// position.
#[derive(Debug)]
pub struct Actions<O, C: Controls> {
    journal: Vec<Entry<O, C::Media, C::Volume>>,
    /// Released changes whose restore failed, oldest first.
    pending: Vec<Pending<C::Media, C::Volume>>,
    // Fields drop in declaration order. The keys must release their COM
    // interfaces before the Windows controls uninitialize the apartment.
    controls: C,
}

impl<O: Copy + PartialEq, C: Controls> Actions<O, C> {
    /// Starts with an empty journal.
    #[must_use]
    pub const fn new(controls: C) -> Self {
        Self {
            controls,
            journal: Vec::new(),
            pending: Vec::new(),
        }
    }

    /// The controls, for reading state and for the input a click goes
    /// through.
    pub const fn controls(&mut self) -> &mut C {
        &mut self.controls
    }

    /// The input a click goes through.
    pub fn input(&mut self) -> &mut C::Input {
        self.controls.input()
    }

    /// Runs `action` for `owner`.
    ///
    /// `keeps` says what the journal keeps of what it changed, as [`Keeps`]
    /// describes.
    ///
    /// A media action on an app picks its sessions here: pause pauses every
    /// playing session of the app and holds every session, including those
    /// an earlier rule paused; play
    /// starts the first session unless one is already playing; and a skip
    /// goes to the first playing session, or else the first session. A volume action on an app sets every audio
    /// session of its executable.
    ///
    /// # Errors
    ///
    /// A key press presses its keys only while a window of `watched`'s
    /// process has the keyboard focus, because that is the application whose
    /// anti-cheat was checked. Otherwise it fails and presses nothing.
    ///
    /// # Errors
    ///
    /// Returns [`ActionError`] when the target is missing, refuses, or the
    /// operating system fails. An action on several sessions still reaches
    /// the others when one fails, and the journal keeps what it changed, so
    /// a release still undoes that.
    pub fn perform(
        &mut self,
        owner: O,
        action: Performable<'_>,
        keeps: Keeps,
        watched: &Watched,
    ) -> Result<(), ActionError> {
        match action {
            Performable::Media { target, command } => {
                self.command_media(owner, target, command, keeps)?;
            },
            Performable::SetVolume { target, level } => {
                self.set_volumes(owner, target, level, keeps)?;
            },
            // Pressed keys cannot be unpressed, and nothing opened or played
            // has a state to put back, so they leave no record.
            Performable::PressKeys(chord) => keys::press(self.controls.input(), chord, watched)?,
            Performable::Open(target) => self.controls.open(target)?,
            Performable::PlaySound(file) => {
                if !self.controls.play_sound(file.path())? {
                    return Err(ActionError::SoundNotPlayed);
                }
            },
        }
        Ok(())
    }

    /// Sends `command` to every session `target` picks, and answers the
    /// first failure once each had its turn.
    fn command_media(
        &mut self,
        owner: O,
        target: &MediaTarget,
        command: MediaCommand,
        keeps: Keeps,
    ) -> Result<(), ActionError> {
        let mut failure = None;
        for session in self.pick_sessions(target, command)? {
            let after = match command {
                MediaCommand::Pause => Some(false),
                MediaCommand::Play => Some(true),
                MediaCommand::Next | MediaCommand::Previous => None,
            };
            if after != Some(session.playing)
                && let Err(error) = send(&mut self.controls, &session.key, command)
            {
                failure.get_or_insert(error);
                continue;
            }
            if let Some(after) = after {
                let change = Change::Media {
                    session: session.key,
                    before: session.playing,
                    after,
                };
                self.record(owner, change, keeps);
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// Sets every volume `target` picks to `level`, and answers the first
    /// failure once each had its turn. An audio session that ended since it
    /// was listed has nothing to set, which fails only when no other one
    /// was set.
    fn set_volumes(
        &mut self,
        owner: O,
        target: &VolumeTarget,
        level: VolumeLevel,
        keeps: Keeps,
    ) -> Result<(), ActionError> {
        let mut result = Err(ActionError::NoAudio);
        let mut failure = None;
        for volume in self.pick_volumes(target)? {
            match self.controls.set_volume(&volume.key, level) {
                Ok(true) => {
                    let change = Change::Volume {
                        control: volume.key,
                        before: volume.level,
                        after: level,
                    };
                    self.record(owner, change, keeps);
                    result = Ok(());
                },
                Ok(false) => {},
                Err(error) => {
                    failure.get_or_insert(error);
                },
            }
        }
        failure.map_or(result, |error| Err(error.into()))
    }

    /// Undoes what `owner` changed, newest first, and forgets it.
    /// A restore that fails is kept pending for [`Actions::retry_restores`].
    /// Undoing a target merges in its pending restore, which a newer rule's
    /// failed release left: the undo puts back this rule's earlier state
    /// from the state the newer rule left, so the pending restore is not
    /// sent after it.
    ///
    /// # Errors
    ///
    /// Returns the first [`ActionError`] after trying every entry, because one
    /// failed restore should not keep the others from running.
    pub fn release(
        &mut self,
        owner: O,
        mut now: impl FnMut() -> Instant,
    ) -> Result<(), ActionError> {
        let mut failure = None;
        while let Some(position) = self.journal.iter().rposition(|entry| entry.owner == owner) {
            let entry = self.journal.remove(position);
            let later = self.journal.get_mut(position..).and_then(|rest| {
                rest.iter_mut()
                    .find(|later| later.change.same_target(&entry.change))
            });
            if let Some(later) = later {
                later.change.inherit(entry.change);
                continue;
            }
            // A pending restore of this target came from a newer change, so
            // it knows the state the target was left in, and this entry
            // knows the state to put back: the undo merges the two.
            let change = match self
                .pending
                .iter()
                .position(|pending| pending.change.same_target(&entry.change))
            {
                Some(position) => {
                    let mut newer = self.pending.remove(position).change;
                    newer.inherit(entry.change);
                    newer
                },
                None => entry.change,
            };
            if let Err(error) = self.undo(&change) {
                failure.get_or_insert(error);
                let retry = Retry::after(&change, now());
                self.pending.push(Pending { change, retry });
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// Tries each pending restore again that is due at `now`: every volume
    /// restore, and each media restore whose wait is over. One that works
    /// is done; a volume restore that fails stays pending, due again
    /// [`VOLUME_RETRY`] later, and a media restore is given up after this
    /// try.
    ///
    /// # Errors
    ///
    /// Returns the first error of a restore given up, after trying every
    /// due restore.
    pub fn retry_restores(&mut self, now: Instant) -> Result<(), ActionError> {
        let mut given_up = None;
        for mut pending in std::mem::take(&mut self.pending) {
            match pending.retry {
                Retry::Once(at) if now < at => self.pending.push(pending),
                Retry::Once(_) => {
                    if let Err(error) = self.undo(&pending.change) {
                        given_up.get_or_insert(error);
                    }
                },
                Retry::UntilItWorks(_) => {
                    if self.undo(&pending.change).is_err() {
                        pending.retry = Retry::after(&pending.change, now);
                        self.pending.push(pending);
                    }
                },
            }
        }
        given_up.map_or(Ok(()), Err)
    }

    /// Tries every pending restore one last time, due or not, and forgets
    /// them all, for when no later try will come.
    ///
    /// # Errors
    ///
    /// Returns the first error, after trying every pending restore.
    pub fn last_try(&mut self) -> Result<(), ActionError> {
        let mut failure = None;
        for pending in std::mem::take(&mut self.pending) {
            if let Err(error) = self.undo(&pending.change) {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// When the next pending restore is due, so the caller calls
    /// [`Actions::retry_restores`] then rather than wait for its next
    /// action, or `None` when no restore is pending.
    #[must_use]
    pub fn next_retry(&self) -> Option<Instant> {
        self.pending.iter().map(|pending| pending.retry.due()).min()
    }

    fn record(&mut self, owner: O, mut change: Change<C::Media, C::Volume>, keeps: Keeps) {
        if keeps == Keeps::Untouched {
            return;
        }
        let pending = self
            .pending
            .iter()
            .position(|pending| pending.change.same_target(&change))
            .map(|position| self.pending.remove(position));
        if keeps == Keeps::ForRelease {
            if let Some(pending) = pending {
                change.inherit(pending.change);
            }
            self.journal.push(Entry { owner, change });
        } else {
            self.journal
                .retain(|entry| !entry.change.same_target(&change));
        }
    }

    fn undo(&mut self, change: &Change<C::Media, C::Volume>) -> Result<(), ActionError> {
        match *change {
            Change::Media {
                ref session,
                before,
                after,
            } if before != after => {
                let command = if before {
                    MediaCommand::Play
                } else {
                    MediaCommand::Pause
                };
                send(&mut self.controls, session, command)
            },
            Change::Volume {
                ref control,
                before,
                after,
            } if before != after => {
                // A control that is gone, such as the audio session of an
                // app that closed, has nothing left to put back.
                self.controls.set_volume(control, before)?;
                Ok(())
            },
            Change::Media { .. } | Change::Volume { .. } => Ok(()),
        }
    }

    fn pick_sessions(
        &mut self,
        target: &MediaTarget,
        command: MediaCommand,
    ) -> Result<Vec<MediaSession<C::Media>>, ActionError> {
        let mut sessions = match target {
            MediaTarget::Current => self.controls.current_media()?.into_iter().collect(),
            MediaTarget::App(app) => {
                let mut sessions = self.controls.media_sessions()?;
                sessions.retain(|session| app.matches(&session.app));
                sessions
            },
        };
        let first_playing = sessions.iter().position(|session| session.playing);
        match (command, first_playing) {
            (MediaCommand::Play, Some(_)) => {
                sessions.retain(|session| session.playing);
            },
            // A pause holds every target, including one an earlier rule
            // paused, so releasing that rule cannot resume it.
            (MediaCommand::Pause, _) => {},
            (MediaCommand::Next | MediaCommand::Previous, Some(first)) => {
                sessions.drain(..first);
                sessions.truncate(1);
            },
            (MediaCommand::Play | MediaCommand::Next | MediaCommand::Previous, None) => {
                sessions.truncate(1);
            },
        }
        if sessions.is_empty() {
            return Err(ActionError::NoMediaSession);
        }
        Ok(sessions)
    }

    fn pick_volumes(
        &mut self,
        target: &VolumeTarget,
    ) -> Result<Vec<Volume<C::Volume>>, ActionError> {
        let volumes: Vec<_> = match target {
            VolumeTarget::System => self.controls.system_volume()?.into_iter().collect(),
            VolumeTarget::App(app) => self
                .controls
                .app_volumes()?
                .into_iter()
                .filter_map(|(executable, volume)| app.matches(&executable).then_some(volume))
                .collect(),
        };
        if volumes.is_empty() {
            return Err(ActionError::NoAudio);
        }
        Ok(volumes)
    }
}

fn send<C: Controls>(
    controls: &mut C,
    session: &C::Media,
    command: MediaCommand,
) -> Result<(), ActionError> {
    if controls.media_command(session, command)? {
        Ok(())
    } else {
        Err(ActionError::Refused)
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::Path;
    use std::time::Duration;

    use appytappy_config::action::{AppName, Modifier, OpenTarget, SoundFile};
    use appytappy_config::click::{Click, ClickAt, ClickButton, ClickDelivery, Corner, Spot};

    use super::*;
    use crate::{Input, MouseMessage, Press, Stroke};

    /// Controls over a few media sessions and volume controls that apply every
    /// command, and log each one.
    #[derive(Default)]
    struct Fake {
        sessions: Vec<MediaSession<u32>>,
        current: Option<u32>,
        refuse: bool,
        /// The one session that refuses, when not all do.
        refuses: Option<u32>,
        system: Option<Volume<&'static str>>,
        apps: Vec<(String, Volume<&'static str>)>,
        broken: Option<&'static str>,
        /// An audio session that ended after it was listed.
        ended: Option<&'static str>,
        focused: Option<u32>,
        held: Vec<Modifier>,
        /// How many strokes each next send takes, first first; once it runs
        /// out, a send takes them all.
        takes: Vec<usize>,
        log: Vec<String>,
    }

    impl Controls for Fake {
        type Media = u32;
        type Volume = &'static str;
        type Input = Self;

        fn input(&mut self) -> &mut Self {
            self
        }

        fn current_media(&mut self) -> io::Result<Option<MediaSession<u32>>> {
            let current = self.current;
            Ok(self
                .sessions
                .iter()
                .find(|session| Some(session.key) == current)
                .cloned())
        }

        fn media_sessions(&mut self) -> io::Result<Vec<MediaSession<u32>>> {
            Ok(self.sessions.clone())
        }

        fn media_command(&mut self, session: &u32, command: MediaCommand) -> io::Result<bool> {
            self.log.push(format!("{command:?} {session}"));
            if self.refuse || self.refuses == Some(*session) {
                return Ok(false);
            }
            let found = self
                .sessions
                .iter_mut()
                .find(|known| known.key == *session)
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
            match command {
                MediaCommand::Play => found.playing = true,
                MediaCommand::Pause => found.playing = false,
                MediaCommand::Next | MediaCommand::Previous => {},
            }
            Ok(true)
        }

        fn system_volume(&mut self) -> io::Result<Option<Volume<&'static str>>> {
            Ok(self.system.clone())
        }

        fn app_volumes(&mut self) -> io::Result<Vec<(String, Volume<&'static str>)>> {
            Ok(self.apps.clone())
        }

        fn set_volume(&mut self, control: &&'static str, level: VolumeLevel) -> io::Result<bool> {
            if self.broken == Some(*control) {
                return Err(io::Error::other("device unplugged"));
            }
            if self.ended == Some(*control) {
                return Ok(false);
            }
            self.log.push(format!("{control} {}", level.scalar()));
            let found = self
                .system
                .iter_mut()
                .chain(self.apps.iter_mut().map(|(_, volume)| volume))
                .find(|volume| volume.key == *control);
            Ok(found.map(|found| found.level = level).is_some())
        }

        fn open(&mut self, target: &OpenTarget) -> io::Result<()> {
            if self.broken == Some("shell") {
                return Err(io::Error::from(io::ErrorKind::NotFound));
            }
            self.log.push(format!("open {}", target.as_str()));
            Ok(())
        }

        fn play_sound(&mut self, file: &Path) -> io::Result<bool> {
            self.log.push(format!("sound {}", file.display()));
            Ok(self.broken != Some("sound"))
        }
    }

    /// The journal presses keys and leaves clicks to [`crate::click`], so
    /// these controls have no mouse.
    fn no_mouse<T>() -> io::Result<T> {
        Err(io::ErrorKind::Unsupported.into())
    }

    impl Input for Fake {
        fn focused_process(&mut self) -> io::Result<Option<ProcessId>> {
            Ok(self.focused.map(ProcessId::new))
        }

        fn held_modifiers(&mut self) -> io::Result<Vec<Modifier>> {
            Ok(self.held.clone())
        }

        fn send_strokes(&mut self, strokes: &[Stroke]) -> io::Result<usize> {
            if self.broken == Some("keyboard") {
                return Err(io::Error::other("input blocked"));
            }
            let sent = if self.takes.is_empty() {
                strokes.len()
            } else {
                self.takes.remove(0).min(strokes.len())
            };
            let words: Vec<String> = strokes
                .iter()
                .take(sent)
                .map(|stroke| match stroke {
                    Stroke::Modifier(modifier, down) => format!("{modifier}{}", arrow(*down)),
                    Stroke::Key(key, down) => format!("{key}{}", arrow(*down)),
                })
                .collect();
            self.log.push(format!("keys {}", words.join(" ")));
            Ok(sent)
        }

        fn front_window(&mut self) -> io::Result<Option<u64>> {
            no_mouse()
        }

        fn window_at(&mut self, _x: i32, _y: i32) -> io::Result<Option<u64>> {
            no_mouse()
        }

        fn bring_to_front(&mut self, _window: u64) -> io::Result<bool> {
            no_mouse()
        }

        fn cursor(&mut self) -> io::Result<(i32, i32)> {
            no_mouse()
        }

        fn move_cursor(&mut self, _x: i32, _y: i32) -> io::Result<()> {
            no_mouse()
        }

        fn buttons_held(&mut self) -> io::Result<bool> {
            no_mouse()
        }

        fn send_presses(&mut self, _presses: &[Press]) -> io::Result<usize> {
            no_mouse()
        }

        fn own_place(&mut self, _window: u64, _x: i32, _y: i32) -> io::Result<(i32, i32)> {
            no_mouse()
        }

        fn client_point(&mut self, _window: u64, _x: i32, _y: i32) -> io::Result<(i32, i32)> {
            no_mouse()
        }

        fn client_size(&mut self, _window: u64) -> io::Result<(i32, i32)> {
            no_mouse()
        }

        fn top_child(&mut self, _window: u64) -> io::Result<Option<u64>> {
            no_mouse()
        }

        fn below(&mut self, _window: u64) -> io::Result<Option<u64>> {
            no_mouse()
        }

        fn style(&mut self, _window: u64) -> io::Result<u32> {
            no_mouse()
        }

        fn bounds(&mut self, _window: u64) -> io::Result<(i32, i32, i32, i32)> {
            no_mouse()
        }

        fn hit_test(
            &mut self,
            _window: u64,
            _at: (i16, i16),
            _wait: Duration,
        ) -> io::Result<usize> {
            no_mouse()
        }

        fn now(&mut self) -> Instant {
            Instant::now()
        }

        fn class_style(&mut self, _window: u64) -> io::Result<u32> {
            no_mouse()
        }

        fn post(&mut self, _window: u64, _message: MouseMessage) -> io::Result<()> {
            no_mouse()
        }

        fn hold(&mut self, time: Duration) {
            self.log.push(format!("hold {}ms", time.as_millis()));
        }
    }

    const fn arrow(down: bool) -> &'static str {
        if down { "↓" } else { "↑" }
    }

    impl Fake {
        fn playing(&self, key: u32) -> bool {
            self.sessions
                .iter()
                .any(|session| session.key == key && session.playing)
        }

        fn level(&self, control: &str) -> Option<VolumeLevel> {
            self.system
                .iter()
                .chain(self.apps.iter().map(|(_, volume)| volume))
                .find(|volume| volume.key == control)
                .map(|volume| volume.level)
        }
    }

    fn session(key: u32, app: &str, playing: bool) -> MediaSession<u32> {
        MediaSession {
            key,
            app: app.to_owned(),
            playing,
        }
    }

    /// `action`, which is not a click.
    fn step(action: &Action) -> Performable<'_> {
        Performable::try_from(action).expect("not a click")
    }

    /// A media player as session 1, current, and playing or not.
    fn watched() -> Watched {
        Watched {
            process: ProcessId::new(7),
            executable: "Example.exe".to_owned(),
        }
    }

    fn player(playing: bool) -> Actions<char, Fake> {
        Actions::new(Fake {
            sessions: vec![session(1, "Player.exe", playing)],
            current: Some(1),
            ..Fake::default()
        })
    }

    fn percent(level: u8) -> VolumeLevel {
        VolumeLevel::from_percent(level).expect("at most 100")
    }

    fn app(name: &str) -> AppName {
        AppName::new(name).expect("valid")
    }

    fn media(target: MediaTarget, command: MediaCommand) -> Action {
        Action::Media { target, command }
    }

    fn current(command: MediaCommand) -> Action {
        media(MediaTarget::Current, command)
    }

    fn volume(target: VolumeTarget, level: u8) -> Action {
        Action::SetVolume {
            target,
            level: percent(level),
        }
    }

    /// Speakers at 80% as the system volume.
    fn speakers() -> Actions<char, Fake> {
        Actions::new(Fake {
            system: Some(Volume {
                key: "speakers",
                level: percent(80),
            }),
            ..Fake::default()
        })
    }

    #[test]
    fn an_app_pause_holds_sessions_paused_by_an_earlier_rule() {
        for keeps in [Keeps::ForRelease, Keeps::Permanent] {
            let mut actions = Actions::new(Fake {
                sessions: vec![session(1, "Browser", true), session(2, "Browser", true)],
                current: Some(1),
                ..Fake::default()
            });
            actions
                .perform(
                    'a',
                    step(&current(MediaCommand::Pause)),
                    Keeps::ForRelease,
                    &watched(),
                )
                .expect("first session paused");
            let pause_all = media(MediaTarget::App(app("Browser")), MediaCommand::Pause);
            actions
                .perform('b', step(&pause_all), keeps, &watched())
                .expect("app paused");
            actions
                .release('a', Instant::now)
                .expect("first rule released");
            assert!(
                !actions.controls().playing(1),
                "the later app pause still holds session 1: {keeps:?}"
            );
            assert!(!actions.controls().playing(2));
            actions
                .release('b', Instant::now)
                .expect("app rule released");
            assert_eq!(actions.controls().playing(1), keeps == Keeps::ForRelease);
            assert_eq!(actions.controls().playing(2), keeps == Keeps::ForRelease);
        }
    }

    #[test]
    fn a_pause_is_undone_by_playing_and_a_play_by_pausing() {
        let mut actions = player(true);
        let pause = current(MediaCommand::Pause);
        actions
            .perform('a', step(&pause), Keeps::ForRelease, &watched())
            .expect("paused");
        assert!(!actions.controls().playing(1));
        actions.release('a', Instant::now).expect("resumed");
        assert!(actions.controls().playing(1));

        let mut actions = player(false);
        let play = current(MediaCommand::Play);
        actions
            .perform('a', step(&play), Keeps::ForRelease, &watched())
            .expect("played");
        assert!(actions.controls().playing(1));
        actions.release('a', Instant::now).expect("paused");
        assert!(!actions.controls().playing(1));
        assert_eq!(actions.controls().log, ["Play 1", "Pause 1"]);
    }

    #[test]
    fn a_session_already_in_the_wanted_state_is_left_alone() {
        let mut actions = player(false);
        let pause = current(MediaCommand::Pause);
        actions
            .perform('a', step(&pause), Keeps::ForRelease, &watched())
            .expect("nothing to do");
        actions.release('a', Instant::now).expect("nothing to undo");
        assert_eq!(actions.controls().log, [] as [String; 0]);
    }

    #[test]
    fn overlapping_pauses_resume_only_after_the_last_release() {
        let pause = current(MediaCommand::Pause);
        for order in [['a', 'b'], ['b', 'a']] {
            let mut actions = player(true);
            actions
                .perform('a', step(&pause), Keeps::ForRelease, &watched())
                .expect("paused");
            actions
                .perform('b', step(&pause), Keeps::ForRelease, &watched())
                .expect("already paused");
            actions
                .release(order[0], Instant::now)
                .expect("first release");
            assert!(!actions.controls().playing(1), "{order:?}");
            actions
                .release(order[1], Instant::now)
                .expect("last release");
            assert!(actions.controls().playing(1), "{order:?}");
        }
    }

    #[test]
    fn overlapping_volumes_unwind_to_the_original_level() {
        for order in [['a', 'b'], ['b', 'a']] {
            let mut actions = speakers();
            let system = || volume(VolumeTarget::System, 0);
            actions
                .perform(
                    'a',
                    step(&volume(VolumeTarget::System, 20)),
                    Keeps::ForRelease,
                    &watched(),
                )
                .expect("set");
            actions
                .perform('b', step(&system()), Keeps::ForRelease, &watched())
                .expect("set");
            actions
                .release(order[0], Instant::now)
                .expect("first release");
            let held = if order[0] == 'a' { 0 } else { 20 };
            assert_eq!(
                actions.controls().level("speakers"),
                Some(percent(held)),
                "{order:?}"
            );
            actions
                .release(order[1], Instant::now)
                .expect("last release");
            assert_eq!(actions.controls().level("speakers"), Some(percent(80)));
        }
    }

    #[test]
    fn rules_on_different_targets_restore_independently() {
        let mut actions = Actions::new(Fake {
            sessions: vec![session(1, "Player.exe", true)],
            current: Some(1),
            system: Some(Volume {
                key: "speakers",
                level: percent(80),
            }),
            apps: vec![(
                "Player.exe".to_owned(),
                Volume {
                    key: "music",
                    level: percent(70),
                },
            )],
            ..Fake::default()
        });
        actions
            .perform(
                'a',
                step(&volume(VolumeTarget::System, 20)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        actions
            .perform(
                'a',
                step(&current(MediaCommand::Pause)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("paused");
        let player = VolumeTarget::App(app("Player.exe"));
        actions
            .perform(
                'b',
                step(&volume(player, 10)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        actions.release('a', Instant::now).expect("released");
        assert_eq!(actions.controls().level("speakers"), Some(percent(80)));
        assert!(actions.controls().playing(1));
        assert_eq!(actions.controls().level("music"), Some(percent(10)));
    }

    #[test]
    fn a_volume_already_at_its_level_is_not_set_again_on_release() {
        let mut actions = speakers();
        actions
            .perform(
                'a',
                step(&volume(VolumeTarget::System, 80)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        actions.release('a', Instant::now).expect("nothing to undo");
        assert_eq!(actions.controls().log, ["speakers 0.8"]);
    }

    #[test]
    fn one_rule_undoes_its_actions_newest_first() {
        let mut actions = speakers();
        for level in [20, 10] {
            actions
                .perform(
                    'a',
                    step(&volume(VolumeTarget::System, level)),
                    Keeps::ForRelease,
                    &watched(),
                )
                .expect("set");
        }
        actions.release('a', Instant::now).expect("released");
        assert_eq!(actions.controls().level("speakers"), Some(percent(80)));
        assert_eq!(
            actions.controls().log,
            [
                "speakers 0.2",
                "speakers 0.1",
                "speakers 0.2",
                "speakers 0.8"
            ]
        );
    }

    #[test]
    fn a_permanent_change_is_not_undone_by_an_earlier_rule() {
        let mut actions = speakers();
        actions
            .perform(
                'a',
                step(&volume(VolumeTarget::System, 20)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        actions
            .perform(
                'n',
                step(&volume(VolumeTarget::System, 50)),
                Keeps::Permanent,
                &watched(),
            )
            .expect("set");
        actions.release('a', Instant::now).expect("nothing to undo");
        assert_eq!(actions.controls().level("speakers"), Some(percent(50)));
    }

    #[test]
    fn a_run_that_leaves_the_journal_untouched_keeps_an_earlier_rules_undo() {
        let mut actions = speakers();
        let quiet = volume(VolumeTarget::System, 20);
        actions
            .perform('a', step(&quiet), Keeps::ForRelease, &watched())
            .expect("set");
        actions
            .perform(
                'a',
                step(&volume(VolumeTarget::System, 50)),
                Keeps::Untouched,
                &watched(),
            )
            .expect("set");
        assert_eq!(actions.controls().level("speakers"), Some(percent(50)));
        actions.release('a', Instant::now).expect("undone");
        assert_eq!(
            actions.controls().level("speakers"),
            Some(percent(80)),
            "the release puts back what the rule found"
        );
        actions
            .perform('a', step(&quiet), Keeps::Untouched, &watched())
            .expect("set");
        actions.release('a', Instant::now).expect("nothing to undo");
        assert_eq!(
            actions.controls().level("speakers"),
            Some(percent(20)),
            "the run left no record of its own"
        );
    }

    #[test]
    fn an_app_target_picks_its_sessions_among_others() {
        let tabs = || Fake {
            sessions: vec![
                session(1, "Player.exe", true),
                session(2, "Browser", false),
                session(3, "Browser", true),
                session(4, "Browser", true),
            ],
            current: Some(1),
            ..Fake::default()
        };
        let browser = || MediaTarget::App(app("browser"));
        let mut actions = Actions::new(tabs());
        actions
            .perform(
                'a',
                step(&media(browser(), MediaCommand::Pause)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("paused");
        assert_eq!(actions.controls().log, ["Pause 3", "Pause 4"]);
        assert!(actions.controls().playing(1));
        actions.release('a', Instant::now).expect("resumed");
        assert_eq!(
            actions.controls().log,
            ["Pause 3", "Pause 4", "Play 4", "Play 3"]
        );
        assert!(!actions.controls().playing(2));

        // Play leaves the app alone while a session plays, and starts the first otherwise.
        let mut actions = Actions::new(tabs());
        actions
            .perform(
                'a',
                step(&media(browser(), MediaCommand::Play)),
                Keeps::Permanent,
                &watched(),
            )
            .expect("already playing");
        assert_eq!(actions.controls().log, [] as [String; 0]);
        actions
            .controls()
            .sessions
            .retain(|session| !session.playing);
        actions
            .perform(
                'a',
                step(&media(browser(), MediaCommand::Play)),
                Keeps::Permanent,
                &watched(),
            )
            .expect("played");
        assert_eq!(actions.controls().log, ["Play 2"]);
    }

    #[test]
    fn a_pause_that_changes_nothing_still_holds_every_session_of_the_app() {
        let mut actions = Actions::new(Fake {
            sessions: vec![session(1, "Browser", false), session(2, "Browser", true)],
            ..Fake::default()
        });
        let pause = media(MediaTarget::App(app("Browser")), MediaCommand::Pause);
        actions
            .perform('a', step(&pause), Keeps::ForRelease, &watched())
            .expect("paused");
        actions
            .perform('b', step(&pause), Keeps::ForRelease, &watched())
            .expect("already paused");
        actions.release('a', Instant::now).expect("released");
        assert!(!actions.controls().playing(2));
        actions.release('b', Instant::now).expect("released");
        assert!(actions.controls().playing(2));
        assert!(!actions.controls().playing(1));
        assert_eq!(actions.controls().log, ["Pause 2", "Play 2"]);
    }

    #[test]
    fn skipping_goes_to_the_first_playing_session_and_is_never_undone() {
        let mut actions = Actions::new(Fake {
            sessions: vec![session(1, "Browser", false), session(2, "Browser", true)],
            ..Fake::default()
        });
        let next = media(MediaTarget::App(app("Browser")), MediaCommand::Next);
        actions
            .perform('a', step(&next), Keeps::ForRelease, &watched())
            .expect("skipped");
        actions
            .controls()
            .sessions
            .iter_mut()
            .for_each(|session| session.playing = false);
        let previous = media(MediaTarget::App(app("Browser")), MediaCommand::Previous);
        actions
            .perform('a', step(&previous), Keeps::ForRelease, &watched())
            .expect("skipped");
        actions.release('a', Instant::now).expect("nothing to undo");
        assert_eq!(actions.controls().log, ["Next 2", "Previous 1"]);
    }

    #[test]
    fn media_actions_fail_without_a_session_or_when_refused() {
        let mut actions = Actions::<char, _>::new(Fake::default());
        for target in [MediaTarget::Current, MediaTarget::App(app("Player.exe"))] {
            assert!(matches!(
                actions.perform(
                    'a',
                    step(&media(target, MediaCommand::Pause)),
                    Keeps::Permanent,
                    &watched()
                ),
                Err(ActionError::NoMediaSession)
            ));
        }
        let mut actions = player(true);
        actions.controls().refuse = true;
        assert!(matches!(
            actions.perform(
                'a',
                step(&current(MediaCommand::Pause)),
                Keeps::ForRelease,
                &watched()
            ),
            Err(ActionError::Refused)
        ));
    }

    #[test]
    fn an_app_volume_restores_each_session_to_its_own_level() {
        let mut actions = Actions::new(Fake {
            apps: vec![
                (
                    "Chat.exe".to_owned(),
                    Volume {
                        key: "call",
                        level: percent(100),
                    },
                ),
                (
                    "Player.exe".to_owned(),
                    Volume {
                        key: "music",
                        level: percent(70),
                    },
                ),
                (
                    "chat.EXE".to_owned(),
                    Volume {
                        key: "ping",
                        level: percent(40),
                    },
                ),
            ],
            ..Fake::default()
        });
        let chat = || VolumeTarget::App(app("Chat.exe"));
        actions
            .perform(
                'a',
                step(&volume(chat(), 20)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        assert_eq!(actions.controls().level("call"), Some(percent(20)));
        assert_eq!(actions.controls().level("ping"), Some(percent(20)));
        assert_eq!(actions.controls().level("music"), Some(percent(70)));
        actions.release('a', Instant::now).expect("restored");
        assert_eq!(actions.controls().level("call"), Some(percent(100)));
        assert_eq!(actions.controls().level("ping"), Some(percent(40)));
    }

    #[test]
    fn changes_made_before_a_failure_are_still_restored() {
        let mut actions = Actions::new(Fake {
            apps: vec![
                (
                    "Chat.exe".to_owned(),
                    Volume {
                        key: "call",
                        level: percent(100),
                    },
                ),
                (
                    "Chat.exe".to_owned(),
                    Volume {
                        key: "ping",
                        level: percent(40),
                    },
                ),
            ],
            broken: Some("ping"),
            ..Fake::default()
        });
        let chat = VolumeTarget::App(app("Chat.exe"));
        assert!(matches!(
            actions.perform('a', step(&volume(chat, 20)), Keeps::ForRelease, &watched()),
            Err(ActionError::Os(_))
        ));
        actions.release('a', Instant::now).expect("restored");
        assert_eq!(actions.controls().level("call"), Some(percent(100)));
    }

    #[test]
    fn a_session_that_refuses_does_not_stop_the_others() {
        let mut actions = Actions::new(Fake {
            sessions: vec![session(1, "Browser", true), session(2, "Browser", true)],
            refuses: Some(1),
            ..Fake::default()
        });
        let pause = media(MediaTarget::App(app("Browser")), MediaCommand::Pause);
        assert!(matches!(
            actions.perform('a', step(&pause), Keeps::ForRelease, &watched()),
            Err(ActionError::Refused)
        ));
        actions.release('a', Instant::now).expect("resumed");
        assert_eq!(
            actions.controls().log,
            ["Pause 1", "Pause 2", "Play 2"],
            "only the session that paused is resumed"
        );
    }

    #[test]
    fn an_audio_session_that_ended_or_fails_does_not_stop_the_others() {
        let chat = |key, level| {
            let level = percent(level);
            ("Chat.exe".to_owned(), Volume { key, level })
        };
        let quiet = volume(VolumeTarget::App(app("Chat.exe")), 20);
        let mut actions = Actions::new(Fake {
            apps: vec![chat("call", 100), chat("ping", 40)],
            ended: Some("call"),
            ..Fake::default()
        });
        actions
            .perform('a', step(&quiet), Keeps::ForRelease, &watched())
            .expect("one was set");
        assert_eq!(actions.controls().level("ping"), Some(percent(20)));

        actions.controls().ended = None;
        actions.controls().broken = Some("call");
        assert!(matches!(
            actions.perform('b', step(&quiet), Keeps::ForRelease, &watched()),
            Err(ActionError::Os(_))
        ));
        assert_eq!(actions.controls().log, ["ping 0.2", "ping 0.2"]);

        actions.controls().apps.truncate(1);
        actions.controls().broken = None;
        actions.controls().ended = Some("call");
        assert!(matches!(
            actions.perform('c', step(&quiet), Keeps::ForRelease, &watched()),
            Err(ActionError::NoAudio)
        ));
    }

    #[test]
    fn a_failed_restore_does_not_stop_the_others() {
        let mut actions = Actions::new(Fake {
            system: Some(Volume {
                key: "speakers",
                level: percent(80),
            }),
            apps: vec![(
                "Player.exe".to_owned(),
                Volume {
                    key: "music",
                    level: percent(70),
                },
            )],
            ..Fake::default()
        });
        actions
            .perform(
                'a',
                step(&volume(VolumeTarget::System, 20)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        let player = VolumeTarget::App(app("Player.exe"));
        actions
            .perform(
                'a',
                step(&volume(player, 10)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        actions.controls().broken = Some("music");
        assert!(matches!(
            actions.release('a', Instant::now),
            Err(ActionError::Os(_))
        ));
        assert_eq!(actions.controls().level("speakers"), Some(percent(80)));
        // The rule is released, so releasing it again does nothing.
        actions.controls().broken = None;
        actions.release('a', Instant::now).expect("nothing left");
        assert_eq!(actions.controls().level("music"), Some(percent(10)));
    }

    #[test]
    fn a_failed_volume_restore_is_tried_again_until_it_works() {
        let mut actions = speakers();
        let now = Instant::now();
        actions
            .perform(
                'a',
                step(&volume(VolumeTarget::System, 20)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        actions.controls().broken = Some("speakers");
        assert!(matches!(
            actions.release('a', || now),
            Err(ActionError::Os(_))
        ));
        assert_eq!(actions.next_retry(), Some(now + VOLUME_RETRY));
        let soon = now + Duration::from_secs(1);
        actions
            .retry_restores(soon)
            .expect("still pending, not given up");
        assert_eq!(actions.controls().level("speakers"), Some(percent(20)));
        assert_eq!(
            actions.next_retry(),
            Some(soon + VOLUME_RETRY),
            "each failed try waits again"
        );
        actions.controls().broken = None;
        actions.retry_restores(soon).expect("restored");
        assert_eq!(actions.next_retry(), None);
        assert_eq!(actions.controls().level("speakers"), Some(percent(80)));
        actions.retry_restores(now).expect("nothing left");
        assert_eq!(
            actions.controls().log,
            ["speakers 0.2", "speakers 0.8"],
            "a restore that worked is not sent again"
        );
    }

    #[test]
    fn a_volume_restore_of_an_audio_session_that_ended_is_dropped() {
        let mut actions = Actions::new(Fake {
            apps: vec![(
                "Player.exe".to_owned(),
                Volume {
                    key: "music",
                    level: percent(70),
                },
            )],
            ..Fake::default()
        });
        let quiet = volume(VolumeTarget::App(app("Player.exe")), 10);
        actions
            .perform('a', step(&quiet), Keeps::ForRelease, &watched())
            .expect("set");
        actions.controls().apps.clear();
        actions
            .release('a', Instant::now)
            .expect("nothing left to put back");
        assert_eq!(actions.next_retry(), None);
    }

    #[test]
    fn a_failed_media_restore_is_tried_once_more_after_its_wait() {
        let start = Instant::now();
        let mut actions = player(true);
        let pause = current(MediaCommand::Pause);
        actions
            .perform('a', step(&pause), Keeps::ForRelease, &watched())
            .expect("paused");
        actions.controls().refuse = true;
        assert!(matches!(
            actions.release('a', || start),
            Err(ActionError::Refused)
        ));
        let due = start + MEDIA_RETRY;
        assert_eq!(actions.next_retry(), Some(due));
        actions
            .retry_restores(start + MEDIA_RETRY.saturating_sub(Duration::from_millis(1)))
            .expect("not due yet");
        assert_eq!(actions.controls().log, ["Pause 1", "Play 1"]);
        assert!(matches!(
            actions.retry_restores(due),
            Err(ActionError::Refused)
        ));
        assert_eq!(actions.next_retry(), None, "it was given up");
        actions.controls().refuse = false;
        actions.retry_restores(due).expect("nothing left");
        assert!(!actions.controls().playing(1));
        assert_eq!(actions.controls().log, ["Pause 1", "Play 1", "Play 1"]);

        let mut actions = player(true);
        actions
            .perform('a', step(&pause), Keeps::ForRelease, &watched())
            .expect("paused");
        actions.controls().refuse = true;
        assert!(actions.release('a', || start).is_err());
        actions.controls().refuse = false;
        actions.retry_restores(due).expect("resumed");
        assert!(actions.controls().playing(1));
    }

    #[test]
    fn a_release_soon_after_does_not_retry_an_earlier_media_restore() {
        let start = Instant::now();
        let mut actions = Actions::new(Fake {
            sessions: vec![session(1, "Player.exe", true)],
            current: Some(1),
            system: Some(Volume {
                key: "speakers",
                level: percent(80),
            }),
            ..Fake::default()
        });
        actions
            .perform(
                'a',
                step(&current(MediaCommand::Pause)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("paused");
        actions
            .perform(
                'b',
                step(&volume(VolumeTarget::System, 20)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("set");
        actions.controls().refuse = true;
        assert!(actions.release('a', || start).is_err());
        let soon = start + Duration::from_millis(10);
        actions.release('b', || soon).expect("volume restored");
        actions
            .retry_restores(soon)
            .expect("the media restore waits");
        assert_eq!(actions.next_retry(), Some(start + MEDIA_RETRY));
        assert_eq!(
            actions.controls().log,
            ["Pause 1", "speakers 0.2", "Play 1", "speakers 0.8"]
        );
    }

    #[test]
    fn the_last_try_tries_every_pending_restore_and_forgets_them() {
        let start = Instant::now();
        let mut actions = Actions::new(Fake {
            sessions: vec![session(1, "Player.exe", true)],
            current: Some(1),
            system: Some(Volume {
                key: "speakers",
                level: percent(80),
            }),
            ..Fake::default()
        });
        let pause = current(MediaCommand::Pause);
        let lower = volume(VolumeTarget::System, 20);
        for (owner, action) in [('a', &pause), ('b', &lower)] {
            actions
                .perform(owner, step(action), Keeps::ForRelease, &watched())
                .expect("changed");
        }
        actions.controls().refuse = true;
        actions.controls().broken = Some("speakers");
        assert!(actions.release('a', || start).is_err());
        assert!(actions.release('b', || start).is_err());
        actions.controls().refuse = false;
        assert!(
            matches!(actions.last_try(), Err(ActionError::Os(_))),
            "the volume restore still fails"
        );
        assert!(actions.controls().playing(1), "not due yet, but tried");
        assert_eq!(actions.next_retry(), None, "every restore is forgotten");
        actions.controls().broken = None;
        actions.last_try().expect("nothing left");
        assert_eq!(actions.controls().level("speakers"), Some(percent(20)));
    }

    #[test]
    fn an_older_rule_released_after_a_failed_restore_puts_its_own_state_back() {
        let start = Instant::now();
        let mut actions = speakers();
        let lower = |level| volume(VolumeTarget::System, level);
        for (owner, level) in [('x', 50), ('a', 20)] {
            actions
                .perform(owner, step(&lower(level)), Keeps::ForRelease, &watched())
                .expect("set");
        }
        actions.controls().broken = Some("speakers");
        assert!(actions.release('a', || start).is_err());
        actions.controls().broken = None;
        actions.release('x', || start).expect("restored");
        actions.retry_restores(start).expect("nothing pending");
        assert_eq!(actions.next_retry(), None);
        assert_eq!(
            actions.controls().level("speakers"),
            Some(percent(80)),
            "the level from before both rules, not the one between them"
        );

        let mut actions = player(true);
        actions
            .perform(
                'x',
                step(&current(MediaCommand::Pause)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("paused");
        actions
            .perform(
                'a',
                step(&current(MediaCommand::Play)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("played");
        actions.controls().refuse = true;
        assert!(actions.release('a', || start).is_err());
        actions.controls().refuse = false;
        actions.release('x', || start).expect("resumed");
        actions
            .retry_restores(start + MEDIA_RETRY)
            .expect("nothing pending");
        assert_eq!(actions.next_retry(), None);
        assert!(
            actions.controls().playing(1),
            "playing, as before both rules"
        );
        // An older rule whose change changed nothing still puts back its
        // state over the newer rule's.
        let mut actions = speakers();
        for (owner, level) in [('x', 80), ('a', 20)] {
            actions
                .perform(owner, step(&lower(level)), Keeps::ForRelease, &watched())
                .expect("set");
        }
        actions.controls().broken = Some("speakers");
        assert!(actions.release('a', || start).is_err());
        actions.controls().broken = None;
        actions.release('x', || start).expect("restored");
        assert_eq!(actions.next_retry(), None);
        assert_eq!(actions.controls().level("speakers"), Some(percent(80)));

        let mut actions = player(false);
        actions
            .perform(
                'x',
                step(&current(MediaCommand::Pause)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("already paused");
        actions
            .perform(
                'a',
                step(&current(MediaCommand::Play)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("played");
        actions.controls().refuse = true;
        assert!(actions.release('a', || start).is_err());
        actions.controls().refuse = false;
        actions.release('x', || start).expect("paused");
        assert_eq!(actions.next_retry(), None);
        assert!(
            !actions.controls().playing(1),
            "paused, as before both rules"
        );
    }

    #[test]
    fn a_pending_restore_waits_while_an_older_rule_still_holds_the_target() {
        let start = Instant::now();
        let mut actions = speakers();
        let lower = |level| volume(VolumeTarget::System, level);
        for (owner, level) in [('x', 50), ('y', 30), ('a', 20)] {
            actions
                .perform(owner, step(&lower(level)), Keeps::ForRelease, &watched())
                .expect("set");
        }
        actions.controls().broken = Some("speakers");
        assert!(actions.release('a', || start).is_err());
        actions.controls().broken = None;
        actions.release('x', || start).expect("handed to y");
        actions.retry_restores(start).expect("restored");
        assert_eq!(
            actions.controls().level("speakers"),
            Some(percent(30)),
            "y still holds the level it set"
        );
        actions.release('y', || start).expect("restored");
        assert_eq!(actions.controls().level("speakers"), Some(percent(80)));
    }

    #[test]
    fn a_later_change_takes_over_a_pending_restore() {
        let mut actions = speakers();
        let lower = |level| volume(VolumeTarget::System, level);
        actions
            .perform('a', step(&lower(20)), Keeps::ForRelease, &watched())
            .expect("set");
        actions.controls().broken = Some("speakers");
        assert!(actions.release('a', Instant::now).is_err());
        actions.controls().broken = None;
        actions
            .perform('b', step(&lower(10)), Keeps::ForRelease, &watched())
            .expect("set");
        actions
            .retry_restores(Instant::now())
            .expect("nothing pending");
        assert_eq!(actions.controls().level("speakers"), Some(percent(10)));
        actions.release('b', Instant::now).expect("restored");
        assert_eq!(
            actions.controls().level("speakers"),
            Some(percent(80)),
            "back to the level before the first change"
        );

        let mut actions = speakers();
        actions
            .perform('a', step(&lower(20)), Keeps::ForRelease, &watched())
            .expect("set");
        actions.controls().broken = Some("speakers");
        assert!(actions.release('a', Instant::now).is_err());
        actions.controls().broken = None;
        actions
            .perform('n', step(&lower(50)), Keeps::Permanent, &watched())
            .expect("set");
        actions
            .retry_restores(Instant::now())
            .expect("nothing pending");
        assert_eq!(
            actions.controls().level("speakers"),
            Some(percent(50)),
            "a permanent change drops the pending restore"
        );
    }

    #[test]
    fn keys_are_held_then_let_go_and_leave_nothing_to_restore() {
        let mut actions = player(true);
        actions.controls().focused = Some(7);
        let keys = Action::PressKeys(KeyChord::parse("Ctrl+M").expect("valid"));
        actions
            .perform(
                'a',
                step(&current(MediaCommand::Pause)),
                Keeps::ForRelease,
                &watched(),
            )
            .expect("paused");
        actions
            .perform('a', step(&keys), Keeps::ForRelease, &watched())
            .expect("pressed");
        actions.release('a', Instant::now).expect("released");
        assert_eq!(
            actions.controls().log,
            [
                "Pause 1",
                "keys Ctrl↓ M↓",
                "hold 40ms",
                "keys M↑ Ctrl↑",
                "Play 1"
            ],
            "the release undoes the pause and presses nothing"
        );
        actions.controls().broken = Some("keyboard");
        assert!(matches!(
            actions.perform('a', step(&keys), Keeps::Permanent, &watched()),
            Err(ActionError::Os(_))
        ));
    }

    #[test]
    fn keys_go_only_to_the_watched_application_in_front() {
        let mut actions = Actions::<char, _>::new(Fake::default());
        let keys = Action::PressKeys(KeyChord::parse("Ctrl+M").expect("valid"));
        // Another process counts as another application, even one with the
        // same executable name.
        for focused in [None, Some(8), Some(0)] {
            actions.controls().focused = focused;
            let pressed = actions.perform('a', step(&keys), Keeps::Permanent, &watched());
            assert!(
                matches!(&pressed, Err(ActionError::NotInFront(watched)) if watched == "Example.exe"),
                "{focused:?}: {pressed:?}"
            );
        }
        assert_eq!(
            actions.controls().log,
            Vec::<String>::new(),
            "nothing pressed"
        );
        assert_eq!(
            ActionError::NotInFront("Example.exe".to_owned()).to_string(),
            "the keys were not pressed, because Example.exe was not the window in front"
        );
    }

    #[test]
    fn a_modifier_the_shortcut_leaves_out_stops_the_press() {
        let mut actions = Actions::<char, _>::new(Fake {
            focused: Some(7),
            held: vec![Modifier::Ctrl, Modifier::Shift],
            ..Fake::default()
        });
        let keys = Action::PressKeys(KeyChord::parse("Ctrl+M").expect("valid"));
        let pressed = actions.perform('a', step(&keys), Keeps::Permanent, &watched());
        assert!(
            matches!(pressed, Err(ActionError::OtherModifierHeld)),
            "{pressed:?}"
        );
        assert_eq!(
            actions.controls().log,
            Vec::<String>::new(),
            "Ctrl+Shift+M would be another shortcut"
        );
    }

    #[test]
    fn keys_that_went_down_come_up_when_windows_drops_some() {
        let mut actions = Actions::<char, _>::new(Fake {
            focused: Some(7),
            held: vec![Modifier::Alt],
            takes: vec![1],
            ..Fake::default()
        });
        let keys = Action::PressKeys(KeyChord::parse("Ctrl+Alt+Shift+M").expect("valid"));
        let pressed = actions.perform('a', step(&keys), Keeps::Permanent, &watched());
        assert!(
            matches!(pressed, Err(ActionError::KeysDropped { sent: 1, of: 3 })),
            "{pressed:?}"
        );
        assert_eq!(
            actions.controls().log,
            ["keys Ctrl↓", "keys Ctrl↑"],
            "only Ctrl went down, so only Ctrl comes up, and the held Alt is left alone"
        );
        assert_eq!(
            ActionError::KeysDropped { sent: 1, of: 3 }.to_string(),
            "Windows took only 1 of 3 key events"
        );
        actions.controls().takes = vec![0];
        assert!(matches!(
            actions.perform('a', step(&keys), Keeps::Permanent, &watched()),
            Err(ActionError::KeysDropped { sent: 0, of: 3 })
        ));
        assert_eq!(
            actions.controls().log,
            ["keys Ctrl↓", "keys Ctrl↑", "keys "],
            "nothing went down, so nothing is let go"
        );
    }

    #[test]
    fn keys_left_down_get_one_more_try_to_come_up() {
        let mut actions = Actions::<char, _>::new(Fake {
            focused: Some(7),
            takes: vec![2, 1],
            ..Fake::default()
        });
        let keys = Action::PressKeys(KeyChord::parse("Ctrl+M").expect("valid"));
        assert!(matches!(
            actions.perform('a', step(&keys), Keeps::Permanent, &watched()),
            Err(ActionError::KeysDropped { sent: 1, of: 2 })
        ));
        assert_eq!(
            actions.controls().log,
            ["keys Ctrl↓ M↓", "hold 40ms", "keys M↑", "keys Ctrl↑"]
        );
    }

    #[test]
    fn opening_and_playing_run_in_order_and_leave_nothing_to_undo() {
        let mut actions = Actions::<char, _>::new(Fake {
            sessions: vec![session(1, "Player.exe", true)],
            current: Some(1),
            ..Fake::default()
        });
        let open = Action::Open(OpenTarget::parse("https://example.com").expect("valid"));
        let sound = Action::PlaySound(SoundFile::parse(r"C:\Ding.wav").expect("valid"));
        for action in [&current(MediaCommand::Pause), &open, &sound] {
            actions
                .perform('a', step(action), Keeps::ForRelease, &watched())
                .expect("ran");
        }
        actions.release('a', Instant::now).expect("released");
        assert_eq!(
            actions.controls().log,
            [
                "Pause 1",
                "open https://example.com",
                r"sound C:\Ding.wav",
                "Play 1"
            ],
            "the release undoes only the pause"
        );
        actions.controls().broken = Some("sound");
        assert!(matches!(
            actions.perform('a', step(&sound), Keeps::Permanent, &watched()),
            Err(ActionError::SoundNotPlayed)
        ));
        actions.controls().broken = Some("shell");
        assert!(matches!(
            actions.perform('a', step(&open), Keeps::Permanent, &watched()),
            Err(ActionError::Os(error)) if error.kind() == io::ErrorKind::NotFound
        ));
    }

    #[test]
    fn volume_actions_fail_without_audio() {
        let mut actions = Actions::<char, _>::new(Fake::default());
        for target in [VolumeTarget::System, VolumeTarget::App(app("Player.exe"))] {
            assert!(matches!(
                actions.perform(
                    'a',
                    step(&volume(target, 20)),
                    Keeps::ForRelease,
                    &watched()
                ),
                Err(ActionError::NoAudio)
            ));
        }
    }

    #[test]
    fn a_click_is_left_to_its_caller_to_place() {
        let click = Click::new(
            "target_app",
            ClickButton::Left,
            ClickDelivery::Message,
            ClickAt::Spot(Spot::new(Corner::TopLeft, 1, 1).expect("valid")),
        )
        .expect("valid");
        let action = Action::Click(click.clone());
        assert_eq!(Performable::try_from(&action), Err(&click));
    }
}
