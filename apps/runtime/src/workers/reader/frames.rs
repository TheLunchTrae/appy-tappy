//! The capture's frame handler: reads each value from a frame and sends
//! what changed.

use std::borrow::Cow;
use std::fmt;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use appytappy_config::settings_file::TraceCategory;
use appytappy_config::signal::Value;
use appytappy_sources::schedule::{Activity, ReadSchedule};
use appytappy_sources::screen::check::{Check, CheckError};
use appytappy_sources::screen::digits::{DigitReader, ReadError};
use appytappy_sources::screen::saved::Unread;
use appytappy_sources::screen::{Frame, FrameMeaning, Image, NextFrame, Placed, Size};

use super::guesses::{Guesses, Start};
use super::{Control, Job, RESTART_AFTER, Reading, Recovery, send};
use crate::model::{ReaderNumber, SessionId};
use crate::plan::AppPlan;
use crate::trace::{Record, Trace, What};

/// The problems said for each value since it was last read, in the order of
/// its application's values: why it is not read at the window's size, or
/// the way its check failed, as [`unreadable`] words it.
pub(super) type Problems = Vec<Vec<String>>;

/// Why a value could not be read from a frame.
#[derive(Debug)]
enum Unreadable {
    /// It does not read at the window's size.
    NotRead(Unread),
    /// Its check failed on the region's pixels.
    Check {
        /// Why.
        error: CheckError,
        /// Whether the region is one the value was drawn at, at this window
        /// size, rather than scaled to it.
        drawn: bool,
    },
}

/// That a value's check failed and why, as a sentence fragment that
/// follows the value's name: `why` is the check's error, or the way it
/// failed alone, which stays the same while what the region shows changes.
/// A region that is not `drawn` at the window's size is scaled to it and
/// can lie beside the value, such as when the application lays its
/// interface out another way at that size, so the fragment says what to do
/// then.
fn unreadable(why: &dyn fmt::Display, drawn: bool) -> String {
    if drawn {
        format!("cannot be read: {why}")
    } else {
        format!(
            "cannot be read where its region scales to at the window's size now: {why}; if \
             the region is off the value there, fix the value at this size in AppyTappy Setup"
        )
    }
}

/// `problem` when it is not among those `said`, which it then joins. A
/// value has a handful of problems at most: one for each reason it is not
/// read at a size, and one for each way its check fails.
pub(super) fn newly(said: &mut Vec<String>, problem: String) -> Option<String> {
    (!said.contains(&problem)).then(|| {
        said.push(problem.clone());
        problem
    })
}

/// Why a value is not read at the window's size, as a sentence fragment
/// that follows the value's name. It leaves the size out, so the log says
/// it once for each reason, not once for each size a window passes.
pub(super) fn not_read(unread: Unread) -> String {
    let advice = match unread {
        Unread::NotDrawn => "resize the window, or fix the value at this size in AppyTappy Setup",
        Unread::Outside | Unread::TooSmall => "fix the value at this size in AppyTappy Setup",
    };
    format!("is not read at the window's size now: {unread}; {advice}")
}

/// The most pixels a [`LastCheck`] holds, 1 MB of them. A value with a
/// larger region is checked on every frame.
const LARGEST_KEPT: u64 = 1 << 18;

/// The pixels a value's region showed when it was last checked, and what
/// the check read from them. A check depends on its pixels and its reader
/// alone, so it reads the same from the same pixels.
struct LastCheck {
    pixels: Image,
    read: Result<Value, CheckError>,
}

/// How far a capture that the reader started again after the last one
/// ended has got toward telling the reader that it reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Restart {
    /// The capture was not started again, or it told the reader it reads.
    Done,
    /// No frame has come yet.
    Waiting,
    /// A frame came, and once it is handled without a panic, the handler
    /// sends [`Control::Recovered`].
    Read,
}

/// The capture's frame handler: reads each value that reads at one window
/// size from a frame and sends what changed.
pub(super) struct FrameReader<E> {
    session: SessionId,
    reader: ReaderNumber,
    plan: Arc<AppPlan>,
    /// Where each value reads at the window size it reads.
    placed: Placed,
    /// The other size it last told the reader frames show, until frames
    /// show the size it reads at again.
    told: Option<Size>,
    /// Each value's last reading.
    last: Vec<Option<Value>>,
    /// Each value's last check, unless its region is larger than
    /// [`LARGEST_KEPT`] or it waits for the text reader's answer.
    last_checks: Vec<Option<LastCheck>>,
    /// The problems said for each value since it was last read. They are
    /// handed to the reader when frames leave the size it reads at, since
    /// the reader says why values are not read at another size, and taken
    /// back when they show it again.
    problems: Problems,
    /// Where the reader gives `problems` back.
    heard: Receiver<Problems>,
    /// The last problem with a frame as a whole.
    frame_problem: Option<String>,
    /// How many frames in a row failed.
    failures: u32,
    /// Whether the reader started this capture again after the last one
    /// ended, and whether it has heard that this one reads.
    restart: Restart,
    /// Whether it sent a reading since it last sent [`Reading::Unseen`].
    seen: bool,
    schedule: ReadSchedule,
    /// Where it records each reading and change, when the trace is on.
    trace: Trace,
    /// Where the reader gives it a new `trace`.
    traces: Receiver<Trace>,
    /// What the text reader guessed of the characters each value's
    /// reference has not learned, for the references that guess.
    guesses: Guesses,
    events: Sender<E>,
    control: Sender<Control>,
}

impl<E: From<Reading>> FrameReader<E> {
    /// The handler for the values of `job` as `placed` places them. `heard`
    /// gives back each value's last problem as the reader said it while
    /// frames showed another size, and `traces` gives the trace to record
    /// to, before the first frame and whenever it changes. `text` starts
    /// the text reader's thread when a value's reference guesses at a
    /// character it has not learned.
    pub(super) fn new(
        job: &Job,
        placed: Placed,
        events: Sender<E>,
        control: Sender<Control>,
        heard: Receiver<Problems>,
        traces: Receiver<Trace>,
        text: Start,
    ) -> Self {
        let count = job.plan.runs.values.len();
        Self {
            session: job.session,
            reader: job.reader,
            plan: Arc::clone(&job.plan),
            placed,
            told: None,
            last: vec![None; count],
            last_checks: (0..count).map(|_| None).collect(),
            problems: vec![Vec::new(); count],
            heard,
            frame_problem: None,
            failures: 0,
            restart: Restart::Done,
            seen: false,
            schedule: ReadSchedule::new(job.interval),
            trace: Trace::OFF,
            traces,
            guesses: Guesses::new(count, text),
            events,
            control,
        }
    }

    /// Acts on what `frame` means and returns what it wants next: the next
    /// frame once the read schedule's wait has passed, or none once it told
    /// the reader that its capture ended or that reading a frame panicked,
    /// so nothing it sends follows the reader's `Unseen`. It runs on the
    /// capture's thread, so a panic while it acts is caught here and told
    /// to the reader with [`Control::Panicked`]: unwound, it would end that
    /// thread, and the reader would hear of it only once it closed the
    /// capture.
    pub(super) fn handle(&mut self, frame: io::Result<Frame<'_>>) -> NextFrame {
        // Once it panicked, it reads no more frames. What it still reads of
        // its state is what a panic cannot leave half changed: a value
        // counts as seen once its reading was sent.
        match panic::catch_unwind(AssertUnwindSafe(|| self.act(frame))) {
            Ok(next) => {
                // Only a frame handled without a panic shows that a capture
                // started again reads.
                if self.restart == Restart::Read {
                    self.restart = Restart::Done;
                    self.tell(Control::Recovered);
                }
                next
            },
            Err(payload) => {
                let reason = crate::workers::panic_reason(payload.as_ref()).to_owned();
                self.unseen();
                self.tell(Control::Panicked(reason));
                NextFrame::Never
            },
        }
    }

    /// Acts on what `frame` means, as [`FrameReader::handle`] says.
    fn act(&mut self, frame: io::Result<Frame<'_>>) -> NextFrame {
        if let Some(trace) = self.traces.try_iter().last() {
            self.trace = trace;
        }
        match self.placed.meaning(frame) {
            Ok(FrameMeaning::Readable(frame)) => {
                self.captured();
                let wait = self.read_all(&frame);
                // A guess's answer comes whether or not the window shows
                // anything new, so the frame is read again for it.
                if self.guesses.asked() {
                    NextFrame::Again(wait)
                } else {
                    NextFrame::After(wait)
                }
            },
            Ok(FrameMeaning::Resized(size)) => {
                self.captured();
                self.resizing(size);
                NextFrame::After(Duration::ZERO)
            },
            // A new capture would fail the same way, so the frame does not
            // count toward starting one.
            Ok(FrameMeaning::Unreadable(outside)) => {
                NextFrame::After(self.frame_failed(&outside.to_string()))
            },
            Err(error) if error.kind() == io::ErrorKind::NotConnected => {
                self.unseen();
                self.tell(Control::Lost(format!("its capture ended: {error}")));
                NextFrame::Never
            },
            Err(error) => {
                let wait = self.frame_failed(&error.to_string());
                self.failures = self.failures.saturating_add(1);
                if self.failures < RESTART_AFTER {
                    return NextFrame::After(wait);
                }
                self.failures = 0;
                self.unseen();
                self.tell(Control::Failing(error.to_string()));
                NextFrame::Never
            },
        }
    }

    /// Notes that the capture handed over a frame: no frame problem
    /// stands, and a capture started again has recovered once the frame is
    /// handled.
    fn captured(&mut self) {
        self.frame_problem = None;
        self.failures = 0;
        if self.restart == Restart::Waiting {
            self.restart = Restart::Read;
        }
    }

    /// Reads nothing while frames show the window at `size`, another than
    /// the capture reads at, and tells the reader each such size once. The
    /// reader acts on it once it settled, and says why values are not read
    /// there.
    fn resizing(&mut self, size: Size) {
        self.unseen();
        if self.told != Some(size) {
            // Leaving its size, it hands the reader its problems.
            let problems = self.told.is_none().then(|| {
                self.heard.try_iter().for_each(drop);
                self.problems.clone()
            });
            self.told = Some(size);
            self.tell(Control::Resizing { size, problems });
        }
    }

    /// Reads each value from `frame`, which shows the window at the size
    /// the capture reads at, and returns how long to wait before the next
    /// frame.
    fn read_all(&mut self, frame: &Frame<'_>) -> Duration {
        if self.told.take().is_some() {
            if let Some(problems) = self.heard.try_iter().last()
                && problems.len() == self.problems.len()
            {
                self.problems = problems;
            }
            self.tell(Control::Resizing {
                size: self.placed.size(),
                problems: None,
            });
        }
        let mut changes = Vec::new();
        let mut problems = self.guessed(frame.received);
        // The clock is read only when each check is traced.
        let timed = self.trace.wants(TraceCategory::Readings);
        let session = self.session;
        for position in 0..self.plan.runs.values.len() {
            let checks = !self.still_shows_last_check(position, frame.image);
            let started = (timed && checks).then(Instant::now);
            let reading = match self.read(position, frame) {
                Some(Ok(value)) => {
                    if let Some(said) = self.problems.get_mut(position) {
                        said.clear();
                    }
                    let took = started.map(|started| started.elapsed());
                    self.trace.record(What::Read, |record| Record {
                        session: Some(session),
                        item: Some(position),
                        value: Some(value.clone()),
                        took,
                        cause: Some(frame.received),
                        ..record
                    });
                    Some(value)
                },
                Some(Err(problem)) => {
                    if let Some(problem) = self.new_problem(position, &problem) {
                        problems.push((position, problem));
                    }
                    None
                },
                None => None,
            };
            if let Some(last) = self.last.get_mut(position)
                && *last != reading
            {
                last.clone_from(&reading);
                if let Some(value) = &reading {
                    self.trace.record(What::Changed, |record| Record {
                        session: Some(session),
                        item: Some(position),
                        value: Some(value.clone()),
                        cause: Some(frame.received),
                        ..record
                    });
                }
                changes.push((position, reading));
            }
        }
        let activity = if changes.is_empty() {
            Activity::Steady
        } else {
            send(
                &self.events,
                Reading::Frame {
                    session,
                    reader: self.reader,
                    changes,
                    at: frame.received,
                },
            );
            // A panic before the send leaves only earlier frames for Unseen
            // to clear.
            self.seen = true;
            Activity::Changed
        };
        for (value, problem) in problems {
            send(
                &self.events,
                Reading::ValueProblem {
                    session,
                    value,
                    problem,
                },
            );
        }
        self.schedule.after_read(activity)
    }

    /// Notes whether the reader started this capture again after the last
    /// one failed, the frame error it logged already, and each value's last
    /// problem, which a capture started for a new size carries.
    pub(super) fn carry(&mut self, recovery: &Recovery, problems: Problems) {
        self.restart = if recovery.problem.is_some() {
            Restart::Waiting
        } else {
            Restart::Done
        };
        self.frame_problem = recovery.frame_error.as_deref().map(frame_problem);
        if problems.len() == self.problems.len() {
            self.problems = problems;
        }
    }

    /// Says once that frames cannot be read and why, until another problem
    /// or a good frame replaces it, and returns the wait before the next
    /// frame.
    fn frame_failed(&mut self, error: &str) -> Duration {
        let problem = frame_problem(error);
        if self.frame_problem.as_ref() != Some(&problem) {
            self.frame_problem = Some(problem.clone());
            self.problem(problem);
        }
        self.schedule.after_read(Activity::Steady)
    }

    /// Whether the value at `position` has a last check, and `image` shows
    /// the pixels it checked. A last check of other pixels is dropped.
    fn still_shows_last_check(&mut self, position: usize, image: &Image) -> bool {
        let Some(last) = self.last_checks.get_mut(position) else {
            return false;
        };
        last.take_if(|last| !self.placed.shows(position, image, &last.pixels));
        last.is_some()
    }

    /// Reads the value at `position` from `frame`, or says why it cannot
    /// be read. A value that has a last check still shows its pixels, so it
    /// is not checked again.
    fn read(&mut self, position: usize, frame: &Frame<'_>) -> Option<Result<Value, Unreadable>> {
        let value = self.plan.runs.values.get(position)?;
        let at = match self.placed.values().get(position)? {
            Ok(at) => at,
            Err(unread) => return Some(Err(Unreadable::NotRead(*unread))),
        };
        let check = value.check.check(at);
        let last = self.last_checks.get_mut(position)?;
        let (pixels, read) = if let Some(LastCheck { pixels, read }) = last.take() {
            (Cow::Owned(pixels), read)
        } else {
            let pixels = self.placed.cropped(position, frame.image)?;
            let read = match (check, self.guesses.reader(position)) {
                (Check::Number { whole, .. }, Some(guessed)) => guessed
                    .read(&pixels, *whole)
                    .map(Value::Number)
                    .map_err(CheckError::Number),
                (_, _) => check.read(&pixels),
            };
            (pixels, read)
        };
        if let (Check::Number { reader, .. }, Err(CheckError::Number(error))) = (check, &read)
            && matches!(error, ReadError::UnknownCharacter { .. })
        {
            self.guesses.ask(position, reader, &pixels, frame.received);
        }
        if pixels.size().pixels() <= LARGEST_KEPT && !self.guesses.awaits_answer(position) {
            *last = Some(LastCheck {
                pixels: pixels.into_owned(),
                read: read.clone(),
            });
        }
        Some(read.map_err(|error| {
            Unreadable::Check {
                error,
                drawn: value
                    .check
                    .drawn_sizes()
                    .any(|size| size == self.placed.size()),
            }
        }))
    }

    /// Takes the text reader's answers since the last frame, and returns
    /// each value's problem that the text reader could not answer, unless
    /// it was already reported since the value last read.
    fn guessed(&mut self, now: Instant) -> Vec<(usize, String)> {
        let (plan, placed) = (&self.plan, &self.placed);
        let failed = self
            .guesses
            .hear(now, |position| learned(plan, placed, position));
        let problems = &mut self.problems;
        let new = failed.into_iter().filter_map(|(position, why)| {
            Some((position, newly(problems.get_mut(position)?, why)?))
        });
        new.collect()
    }

    /// A value's next problem, unless it was already reported since the
    /// value last read. The reason identifies how the check fails, so
    /// changing pixels alone do not repeat the message.
    fn new_problem(&mut self, position: usize, problem: &Unreadable) -> Option<String> {
        let said = self.problems.get_mut(position)?;
        let (kind, check) = match problem {
            Unreadable::NotRead(unread) => (not_read(*unread), None),
            Unreadable::Check { error, drawn } => {
                (unreadable(&error.stage(), *drawn), Some((error, *drawn)))
            },
        };
        let kind = newly(said, kind)?;
        Some(check.map_or(kind, |(error, drawn)| unreadable(error, drawn)))
    }

    /// Says once that the values it read can no longer be seen.
    /// Every value then reads as new when it is seen again.
    fn unseen(&mut self) {
        if self.seen {
            self.last.fill(None);
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a failed send means the owner stopped this session"
            )]
            let _ = self.events.send(E::from(Reading::Unseen {
                session: self.session,
                reader: self.reader,
            }));
            self.seen = false;
        }
    }

    /// Tells the reader `control`.
    fn tell(&self, control: Control) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a failed send means the reader already stopped"
        )]
        let _ = self.control.send(control);
    }

    fn problem(&self, problem: String) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a failed send means the owner stopped this session"
        )]
        let _ = self.events.send(E::from(Reading::Problem {
            session: self.session,
            problem,
        }));
    }
}

/// The reader that the number at `position` reads with, as its reference
/// learned it.
fn learned<'plan>(
    plan: &'plan AppPlan,
    placed: &'plan Placed,
    position: usize,
) -> Option<&'plan DigitReader> {
    let at = placed.values().get(position)?.as_ref().ok()?;
    match plan.runs.values.get(position)?.check.check(at) {
        Check::Number { reader, .. } => Some(reader),
        Check::BarFill(_) | Check::Color(_) | Check::State(_) => None,
    }
}

fn frame_problem(error: &str) -> String {
    format!("a frame cannot be read: {error}")
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::TryRecvError;

    use appytappy_config::app_file::SizeChangesDef;
    use appytappy_config::signal::Number;
    use appytappy_sources::screen::check::Check;
    use appytappy_sources::screen::digits::DigitReader;
    use appytappy_sources::screen::saved::SavedFix;
    use appytappy_sources::screen::settle::SETTLE;
    use appytappy_sources::screen::{Placement, Region};

    use super::*;

    use super::super::examples::*;
    use super::super::guesses::{Answer, Ask, FIRST_WAIT};
    use super::super::*;

    /// No text reader: its thread cannot start.
    fn no_text() -> Start {
        Box::new(|| None)
    }

    /// The frame handler for `job`'s values placed at `size`.
    fn frames_at(
        job: &Job,
        size: Size,
        events: Sender<Reading>,
        control: Sender<Control>,
    ) -> FrameReader<Reading> {
        frames_with(job, size, events, control).0
    }

    /// The frame handler for `job`'s values placed at `size`, and where the
    /// reader gives it back each value's last problem.
    fn frames_with(
        job: &Job,
        size: Size,
        events: Sender<Reading>,
        control: Sender<Control>,
    ) -> (FrameReader<Reading>, Sender<Problems>) {
        let (said, heard) = mpsc::channel();
        let placed = place(&job.plan, size);
        let frames = FrameReader::new(
            job,
            placed,
            events,
            control,
            heard,
            mpsc::channel().1,
            no_text(),
        );
        (frames, said)
    }

    /// The frame handler for `job`'s values placed at [`WINDOW`], and where
    /// the reader gives it a new trace.
    fn traced(job: &Job, events: Sender<Reading>) -> (FrameReader<Reading>, Sender<Trace>) {
        let (retrace, traces) = mpsc::channel();
        let placed = place(&job.plan, WINDOW);
        let frames = FrameReader::new(
            job,
            placed,
            events,
            mpsc::channel().0,
            mpsc::channel().1,
            traces,
            no_text(),
        );
        (frames, retrace)
    }

    /// The new values sent, by their position.
    fn flags(readings: &Receiver<Reading>) -> Vec<(usize, Value)> {
        readings
            .try_iter()
            .filter_map(|reading| match reading {
                Reading::Frame { changes, .. } => Some(changes),
                _ => None,
            })
            .flatten()
            .filter_map(|(position, value)| Some((position, value?)))
            .collect()
    }

    fn problems(readings: &Receiver<Reading>) -> Vec<String> {
        readings
            .try_iter()
            .filter_map(|reading| match reading {
                Reading::Problem { problem, .. } => Some(problem),
                Reading::ValueProblem { value, problem, .. } => {
                    Some(format!("value {value} {problem}"))
                },
                Reading::Frame { .. } | Reading::Unseen { .. } | Reading::Ended { .. } => None,
            })
            .collect()
    }

    #[test]
    fn the_capture_packs_every_value_and_reads_each_from_its_place() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, _control) = mpsc::channel();
        let job = job(vec![red_at("left", 10, 20), red_at("right", 16, 22)]);
        let mut frames = frames_at(&job, WINDOW, events, control);
        let region = |x, y| Region::new(x, y, 2, 2).expect("not empty");
        assert_eq!(
            frames.placed.layout().expect("values to read").copies(),
            [
                Placement {
                    from: region(10, 20),
                    y: 0
                },
                Placement {
                    from: region(16, 22),
                    y: 2
                },
            ],
            "the two squares are stacked, not the 8x4 box around them"
        );
        // Only the left value's square, at the top of the packed image, is red.
        let left_red = frame_image(2, 4, |_, y| y < 2);
        let wait = ReadInterval::DEFAULT.min();
        assert_eq!(
            frames.handle(Ok(frame(&left_red, WINDOW))),
            NextFrame::After(wait),
            "a change reads again soon"
        );
        let first = readings.try_recv().expect("one frame");
        assert!(matches!(first, Reading::Frame { changes, .. }
                if changes == [(0, Some(Value::Flag(true))), (1, Some(Value::Flag(false)))]),);
        assert_eq!(readings.try_recv(), Err(TryRecvError::Empty));
        let steady = frames.handle(Ok(frame(&left_red, WINDOW)));
        assert!(
            matches!(steady, NextFrame::After(steady) if steady > wait),
            "a steady read backs off"
        );
        assert_eq!(flags(&readings), [], "nothing changed, so nothing is sent");
        let right_red = frame_image(2, 4, |_, y| y >= 2);
        frames.handle(Ok(frame(&right_red, WINDOW)));
        assert_eq!(
            flags(&readings),
            [(0, Value::Flag(false)), (1, Value::Flag(true))]
        );
    }

    #[test]
    fn each_read_and_each_change_is_traced_with_its_value_and_its_frame() {
        let (events, _readings) = mpsc::channel::<Reading>();
        let (trace, entries) =
            Trace::for_test(1, &[TraceCategory::Readings, TraceCategory::Changes]);
        let job = job(vec![red_at("left", 10, 20), red_at("right", 16, 22)]);
        let (mut frames, retrace) = traced(&job, events);
        retrace.send(trace).expect("the handler listens");
        let left_red = frame_image(8, 4, |x, y| x < 2 && y < 2);
        let arrived = frame(&left_red, WINDOW);
        let received = arrived.received;
        frames.handle(Ok(arrived));
        let rows: Vec<_> = crate::trace::sent(&entries)
            .into_iter()
            .map(|record| {
                (
                    record.what,
                    record.session,
                    record.item,
                    record.value,
                    record.took.is_some(),
                    record.cause,
                )
            })
            .collect();
        let cause = Some(received);
        let session = Some(SessionId(3));
        let (on, off) = (Some(Value::Flag(true)), Some(Value::Flag(false)));
        assert_eq!(
            rows,
            [
                (What::Read, session, Some(0), on.clone(), true, cause),
                (What::Changed, session, Some(0), on, false, cause),
                (What::Read, session, Some(1), off.clone(), true, cause),
                (What::Changed, session, Some(1), off, false, cause),
            ],
            "a read says how long its check took; a change does not"
        );
        frames.handle(Ok(frame(&frame_image(8, 4, |x, y| x < 2 && y < 4), WINDOW)));
        let rows: Vec<_> = crate::trace::sent(&entries)
            .into_iter()
            .map(|record| (record.what, record.item, record.took.is_some()))
            .collect();
        assert_eq!(
            rows,
            [
                (What::Read, Some(0), false),
                (What::Read, Some(1), true),
                (What::Changed, Some(1), false),
            ],
            "a value whose pixels did not change is read without a check"
        );
        retrace.send(Trace::OFF).expect("the handler listens");
        frames.handle(Ok(frame(&frame_image(8, 4, |_, _| false), WINDOW)));
        assert_eq!(
            crate::trace::sent(&entries),
            [],
            "the handler records to the trace it was given last"
        );
    }

    #[test]
    fn a_value_is_checked_again_only_once_its_own_pixels_change() {
        let (events, readings) = mpsc::channel::<Reading>();
        let job = job(vec![red_at("left", 10, 20), red_at("right", 16, 22)]);
        let mut frames = frames_at(&job, WINDOW, events, mpsc::channel().0);
        let left_red = frame_image(2, 4, |_, y| y < 2);
        frames.handle(Ok(frame(&left_red, WINDOW)));
        assert_eq!(
            flags(&readings),
            [(0, Value::Flag(true)), (1, Value::Flag(false))]
        );
        // A reading no check would give shows which values are not checked.
        for last in frames.last_checks.iter_mut().flatten() {
            last.read = Err(CheckError::NoBar);
        }
        let both_red = frame_image(2, 4, |_, _| true);
        frames.handle(Ok(frame(&both_red, WINDOW)));
        let changes = readings.try_iter().find_map(|reading| match reading {
            Reading::Frame { changes, .. } => Some(changes),
            _ => None,
        });
        assert_eq!(
            changes,
            Some(vec![(0, None), (1, Some(Value::Flag(true)))]),
            "only the right square changed"
        );
        frames.handle(Ok(frame(&frame_image(2, 4, |_, _| false), WINDOW)));
        assert_eq!(
            flags(&readings),
            [(0, Value::Flag(false)), (1, Value::Flag(false))],
            "both squares changed"
        );
    }

    #[test]
    fn a_value_keeps_the_pixels_of_a_region_up_to_a_megabyte() {
        for (width, kept) in [(512, true), (513, false)] {
            let mut value = red_at("wide", 0, 0);
            value.check.drawn.region = Region::new(0, 0, width, 512).expect("not empty");
            let job = job(vec![value]);
            let mut frames = frames_at(&job, WINDOW, mpsc::channel().0, mpsc::channel().0);
            let red = frame_image(width, 512, |_, _| true);
            frames.handle(Ok(frame(&red, WINDOW)));
            assert_eq!(
                frames.last_checks.iter().flatten().count(),
                usize::from(kept),
                "{width} pixels wide"
            );
        }
    }

    #[test]
    fn a_window_of_another_size_is_read_only_once_it_settled_and_says_why_once() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, told) = mpsc::channel();
        let job = job(vec![red_at("icon", 0, 0)]);
        let (mut frames, said) = frames_with(&job, WINDOW, events.clone(), control);
        let image = frame_image(2, 2, |_, _| true);
        frames.handle(Ok(frame(&image, WINDOW)));
        assert_eq!(flags(&readings), [(0, Value::Flag(true))]);
        assert_eq!(
            frames.handle(Ok(frame(&image, SMALL))),
            NextFrame::After(Duration::ZERO)
        );
        frames.handle(outside(SMALL));
        frames.handle(Ok(frame(&image, SMALL)));
        assert_eq!(
            told.try_iter().collect::<Vec<_>>(),
            [Control::Resizing {
                size: SMALL,
                problems: Some(vec![Vec::new()])
            }],
            "the reader is told once, and gets the problems"
        );
        assert_eq!(
            readings.try_iter().collect::<Vec<_>>(),
            [Reading::Unseen {
                session: SessionId(3),
                reader: ReaderNumber(2),
            }],
            "nothing is read before the size settles"
        );
        // The reader found that nothing reads at the settled size and says
        // why, once, with no frame needed.
        let small = place(&job.plan, SMALL);
        let mut problems_now = vec![Vec::new()];
        say_unread(&small, &mut problems_now, job.session, &events);
        say_unread(&small, &mut problems_now, job.session, &events);
        assert_eq!(problems(&readings), [format!("value 0 {NOT_DRAWN}")]);
        said.send(problems_now).expect("the handler listens");
        frames.handle(outside(SMALL));
        frames.handle(Ok(frame(&image, SMALL)));
        assert_eq!(problems(&readings), Vec::<String>::new());
        assert_eq!(told.try_recv(), Err(TryRecvError::Empty));
        frames.handle(Ok(frame(&image, WINDOW)));
        assert_eq!(
            told.try_iter().collect::<Vec<_>>(),
            [Control::Resizing {
                size: WINDOW,
                problems: None
            }],
            "back at its own size, the reader is told"
        );
        assert_eq!(
            flags(&readings),
            [(0, Value::Flag(true))],
            "seen again, the same value is sent again"
        );
        frames.handle(outside(WINDOW));
        assert_eq!(
            problems(&readings),
            ["a frame cannot be read: the region lies outside the 800x600 window"]
        );
        frames.handle(Err(io::Error::other("the copy failed")));
        frames.handle(Err(io::Error::other("the copy failed")));
        assert_eq!(
            problems(&readings),
            ["a frame cannot be read: the copy failed"]
        );
    }

    #[test]
    fn the_handler_hands_its_problems_to_the_reader_and_takes_them_back() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, told) = mpsc::channel();
        let job = job(vec![red_at("large", 0, 0), drawn_at("small", 4, 6, SMALL)]);
        let (mut frames, said) = frames_with(&job, WINDOW, events, control);
        let red = frame_image(2, 2, |_, _| true);
        frames.handle(Ok(frame(&red, WINDOW)));
        assert_eq!(problems(&readings), [format!("value 1 {NOT_DRAWN}")]);
        // A give-back left from an earlier size is dropped when it leaves.
        said.send(vec![Vec::new(), Vec::new()])
            .expect("the handler listens");
        frames.handle(Ok(frame(&red, SMALL)));
        let other = Size {
            width: 320,
            height: 240,
        };
        frames.handle(Ok(frame(&red, other)));
        assert_eq!(
            told.try_iter().collect::<Vec<_>>(),
            [
                Control::Resizing {
                    size: SMALL,
                    problems: Some(vec![Vec::new(), vec![NOT_DRAWN.to_owned()]])
                },
                Control::Resizing {
                    size: other,
                    problems: None
                }
            ],
            "handed once"
        );
        // The reader said something else about the value meanwhile. Back at
        // its size the value keeps both as said, so its own reason is not
        // said again.
        let both = vec![NOT_DRAWN.to_owned(), OUTSIDE.to_owned()];
        said.send(vec![Vec::new(), both.clone()])
            .expect("the handler listens");
        frames.handle(Ok(frame(&red, WINDOW)));
        assert_eq!(problems(&readings), Vec::<String>::new());
        assert_eq!(frames.problems, [Vec::new(), both]);
    }

    #[test]
    fn a_size_settles_once_and_is_resolved_once_unless_the_capture_reads_at_it() {
        let job = job(vec![red_at("large", 0, 0), drawn_at("small", 4, 6, SMALL)]);
        let start = Instant::now();
        let later = start.checked_add(SETTLE).expect("in range");
        let mut settle = Settle::new(WINDOW);
        settle.saw(SMALL, start);
        assert_eq!(
            settled_elsewhere(&mut settle, start, &job.plan, WINDOW),
            None,
            "not settled yet"
        );
        assert_eq!(
            settled_elsewhere(&mut settle, later, &job.plan, WINDOW),
            Some(place(&job.plan, SMALL))
        );
        assert_eq!(
            settled_elsewhere(&mut settle, later, &job.plan, WINDOW),
            None,
            "resolved once"
        );
        settle.saw(WINDOW, later);
        assert_eq!(
            settled_elsewhere(
                &mut settle,
                later.checked_add(SETTLE).expect("in range"),
                &job.plan,
                WINDOW
            ),
            None,
            "back at the size the capture reads at"
        );
        assert_eq!(settle.at(), WINDOW);
    }

    #[test]
    fn values_drawn_at_another_size_are_read_when_the_window_has_it() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, told) = mpsc::channel();
        let job = job(vec![red_at("large", 0, 0), drawn_at("small", 4, 6, SMALL)]);
        let mut frames = frames_at(&job, WINDOW, events.clone(), control.clone());
        let copied = |frames: &FrameReader<Reading>| {
            frames
                .placed
                .layout()
                .expect("a value to read")
                .copies()
                .iter()
                .map(|copy| copy.from)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            copied(&frames),
            [Region::new(0, 0, 2, 2).expect("not empty")]
        );
        let red = frame_image(2, 2, |_, _| true);
        frames.handle(Ok(frame(&red, WINDOW)));
        assert_eq!(flags(&readings), [(0, Value::Flag(true))]);
        assert_eq!(told.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(
            frames.handle(outside(SMALL)),
            NextFrame::After(Duration::ZERO)
        );
        assert_eq!(
            told.try_recv(),
            Ok(Control::Resizing {
                size: SMALL,
                problems: Some(vec![Vec::new(), vec![NOT_DRAWN.to_owned()]])
            })
        );
        readings.try_iter().for_each(drop);
        // Once SMALL settles, the capture for it carries the problems, so
        // the value drawn only at the old size says nothing new.
        let mut small = frames_at(&job, SMALL, events, control);
        assert_eq!(
            copied(&small),
            [Region::new(4, 6, 2, 2).expect("not empty")]
        );
        small.carry(
            &Recovery::new(),
            vec![vec![NOT_DRAWN.to_owned()], Vec::new()],
        );
        small.handle(Ok(frame(&red, SMALL)));
        assert_eq!(problems(&readings), Vec::<String>::new());
        let mut fresh = frames_at(&job, SMALL, mpsc::channel().0, mpsc::channel().0);
        fresh.carry(&Recovery::new(), vec![Vec::new()]);
        assert_eq!(
            fresh.problems,
            [Vec::<String>::new(), Vec::new()],
            "a list for other values is left out"
        );
        let (said, heard) = mpsc::channel::<Reading>();
        let mut uncarried = frames_at(&job, SMALL, said, mpsc::channel().0);
        uncarried.handle(Ok(frame(&red, SMALL)));
        assert_eq!(problems(&heard), [format!("value 0 {NOT_DRAWN}")]);
    }

    #[test]
    fn a_value_that_scales_reads_at_each_size_from_its_scaled_region() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, told) = mpsc::channel();
        let mut fixed = scaling("fixed", 0, 0, WINDOW, SizeChangesDef::Rarely);
        fixed.check.fixes.push(SavedFix {
            window_size: SMALL,
            region: Region::new(10, 12, 2, 2).expect("not empty"),
            check: None,
        });
        let job = job(vec![
            scaling("scaled", 4, 6, WINDOW, SizeChangesDef::Often),
            fixed,
            // Pinned left at 798 of 800, it scales to 638 of 640 and fits.
            scaling("edge", 798, 0, WINDOW, SizeChangesDef::Often),
        ]);
        let mut frames = frames_at(&job, WINDOW, events.clone(), control.clone());
        let red = frame_image(16, 16, |_, _| true);
        frames.handle(Ok(frame(&red, SMALL)));
        let placed = place(&job.plan, SMALL);
        assert!(placed.layout().is_some());
        assert!(matches!(
            told.try_recv(),
            Ok(Control::Resizing { size: SMALL, .. })
        ));
        // Its edges at 4 and 6 across scale to 3.2 and 4.8, so 3 to 5, and
        // at 6 and 8 down to 4.8 and 6.4, so 5 to 6: one row. The fix is
        // read exactly where it was drawn.
        let small = FrameReader::new(
            &job,
            placed,
            events,
            control,
            mpsc::channel().1,
            mpsc::channel().1,
            no_text(),
        );
        assert_eq!(
            small
                .placed
                .layout()
                .expect("values to read")
                .copies()
                .iter()
                .map(|copy| copy.from)
                .collect::<Vec<_>>(),
            [
                Region::new(3, 5, 2, 1).expect("not empty"),
                Region::new(10, 12, 2, 2).expect("not empty"),
                Region::new(638, 0, 2, 2).expect("not empty"),
            ]
        );
        readings.try_iter().for_each(drop);
    }

    #[test]
    fn a_size_where_nothing_reads_is_said_once_the_reader_resolved_it() {
        let (events, readings) = mpsc::channel::<Reading>();
        // Pinned left at the right edge, it scales past a narrower window.
        let job = job(vec![scaling("edge", 798, 0, WINDOW, SizeChangesDef::Often)]);
        let mut problems_now = vec![Vec::new()];
        let narrow = Size {
            width: 400,
            height: 600,
        };
        let placed = place(&job.plan, narrow);
        assert!(placed.layout().is_none());
        say_unread(&placed, &mut problems_now, job.session, &events);
        assert_eq!(problems(&readings), [format!("value 0 {OUTSIDE}")]);
        // Narrower still, it is not read for the same reason, and the log
        // says nothing new.
        let narrower = Size {
            width: 300,
            height: 600,
        };
        say_unread(
            &place(&job.plan, narrower),
            &mut problems_now,
            job.session,
            &events,
        );
        assert_eq!(problems(&readings), Vec::<String>::new(), "said once");
        assert_eq!(problems_now, [vec![OUTSIDE.to_owned()]]);
        // A value that reads says nothing.
        say_unread(
            &place(&plan(vec![red_at("icon", 0, 0)]), WINDOW),
            &mut problems_now,
            job.session,
            &events,
        );
        assert_eq!(problems(&readings), Vec::<String>::new());
    }

    #[test]
    fn a_value_that_cannot_be_read_says_why() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, _control) = mpsc::channel();
        let mut value = red_at("count", 1, 1);
        value.check.drawn.check = Check::Number {
            reader: DigitReader::new(),
            whole: false,
        };
        let job = job(vec![value]);
        let mut frames = frames_at(&job, WINDOW, events, control);
        let black = frame_image(4, 4, |_, _| false);
        frames.handle(Ok(frame(&black, WINDOW)));
        frames.handle(Ok(frame(&black, WINDOW)));
        assert_eq!(
            problems(&readings),
            ["value 0 cannot be read: nothing in the region stands out from its background"]
        );
    }

    #[test]
    fn a_value_unreadable_where_its_region_scales_to_says_to_fix_it_there() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, _control) = mpsc::channel();
        let mut value = scaling("count", 4, 6, WINDOW, SizeChangesDef::Often);
        value.check.drawn.check = Check::Number {
            reader: DigitReader::new(),
            whole: false,
        };
        let job = job(vec![value]);
        let mut frames = frames_at(&job, SMALL, events, control);
        let black = frame_image(16, 16, |_, _| false);
        frames.handle(Ok(frame(&black, SMALL)));
        assert_eq!(
            problems(&readings),
            [
                "value 0 cannot be read where its region scales to at the window's size now: \
                 nothing in the region stands out from its background; if the region is off \
                 the value there, fix the value at this size in AppyTappy Setup"
            ]
        );
    }

    #[test]
    fn a_number_that_stays_unreadable_one_way_is_said_once_with_what_it_first_read() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, _control) = mpsc::channel();
        let mut value = red_at("count", 1, 1);
        value.check.drawn.region = Region::new(1, 1, 3, 2).expect("not empty");
        value.check.drawn.check = Check::Number {
            reader: DigitReader::new(),
            whole: false,
        };
        let job = job(vec![value]);
        let mut frames = frames_at(&job, WINDOW, events, control);
        // One character, then two, of a reference that learned none.
        let within = |y: u32| (1..3).contains(&y);
        let one = frame_image(5, 4, |x, y| x == 1 && within(y));
        let two = frame_image(5, 4, |x, y| (x == 1 || x == 3) && within(y));
        let none = frame_image(5, 4, |_, _| false);
        frames.handle(Ok(frame(&one, WINDOW)));
        frames.handle(Ok(frame(&two, WINDOW)));
        assert_eq!(
            problems(&readings),
            [
                "value 0 cannot be read: a character has a shape the reference has not \
                 learned: it read `?`, and character 1 is unlike any, since it has learned \
                 none"
            ]
        );
        // Another way to fail is another problem, said once however the
        // region flickers between the two.
        for _ in 0..2 {
            frames.handle(Ok(frame(&none, WINDOW)));
            frames.handle(Ok(frame(&two, WINDOW)));
        }
        assert_eq!(
            problems(&readings),
            ["value 0 cannot be read: nothing in the region stands out from its background"]
        );
    }

    /// The frame handler for one number at [`WINDOW`] that reads with
    /// `reader`, what it sends, and the questions its text reader gets.
    fn guessing(reader: DigitReader) -> (FrameReader<Reading>, Receiver<Reading>, Receiver<Ask>) {
        let (events, readings) = mpsc::channel::<Reading>();
        let mut value = red_at("count", 1, 1);
        value.check.drawn.region = Region::new(1, 1, 10, 5).expect("not empty");
        value.check.drawn.check = Check::Number {
            reader,
            whole: false,
        };
        let job = job(vec![value]);
        let (asks, asked) = mpsc::channel();
        let frames = FrameReader::new(
            &job,
            place(&job.plan, WINDOW),
            events,
            mpsc::channel().0,
            mpsc::channel().1,
            mpsc::channel().1,
            Box::new(move || Some(asks.clone())),
        );
        (frames, readings, asked)
    }

    /// A bar, and beside it, when `hooked`, a hook, a shape unlike the bar.
    fn bar(hooked: bool) -> appytappy_sources::screen::Image {
        frame_image(12, 7, |x, y| {
            let hook = hooked && (x == 6 || (y == 5 && (6..10).contains(&x)));
            (1..6).contains(&y) && ((1..3).contains(&x) || hook)
        })
    }

    /// A reader that knows the bar as a 1.
    fn knows_the_bar() -> DigitReader {
        let mut reader = DigitReader::new();
        reader.learn(&bar(false), "1").expect("one character");
        reader
    }

    /// Answers `ask` with `said`.
    fn reply(ask: Ask, said: Result<&str, &str>) {
        ask.reply
            .send(Answer {
                value: ask.value,
                since: ask.since,
                image: ask.image,
                said: said.map(str::to_owned).map_err(str::to_owned),
            })
            .expect("the frame reader listens");
    }

    #[test]
    fn a_number_whose_reference_guesses_reads_once_the_text_reader_says_what_it_shows() {
        let (mut frames, readings, asked) = guessing(knows_the_bar().with_guesses(None, None));
        let hooked = bar(true);
        let again = |next: NextFrame| matches!(next, NextFrame::Again(_));
        // While it waits for the answer, it asks for its frame again,
        // since a window that holds still shows no new one.
        assert!(again(frames.handle(Ok(frame(&hooked, WINDOW)))));
        assert_eq!(problems(&readings).len(), 1, "it cannot be read yet");
        let ask = asked.try_recv().expect("it asks what the region says");
        assert_eq!(ask.value, 0);
        // One question is enough.
        assert!(again(frames.handle(Ok(frame(&hooked, WINDOW)))));
        assert_eq!(asked.try_iter().count(), 0);
        reply(ask, Ok("17"));
        assert!(!again(frames.handle(Ok(frame(&hooked, WINDOW)))));
        assert_eq!(
            flags(&readings),
            [(0, Value::Number(Number::new(17.0).expect("finite")))]
        );
        assert_eq!(asked.try_iter().count(), 0);
    }

    #[test]
    fn a_number_asks_the_text_reader_only_about_a_shape_its_guessing_reference_has_not_learned() {
        // A reference that does not guess.
        let (mut frames, readings, asked) = guessing(knows_the_bar());
        let next = frames.handle(Ok(frame(&bar(true), WINDOW)));
        assert!(matches!(next, NextFrame::After(_)));
        assert_eq!(problems(&readings).len(), 1);
        assert_eq!(asked.try_iter().count(), 0);
        // A read that fails another way: the region shows nothing.
        let (mut frames, readings, asked) = guessing(knows_the_bar().with_guesses(None, None));
        frames.handle(Ok(frame(&frame_image(12, 7, |_, _| false), WINDOW)));
        assert_eq!(problems(&readings).len(), 1);
        assert_eq!(asked.try_iter().count(), 0);
        // And another: the region shows a sign the reference knows, and
        // no number.
        let mut sign = DigitReader::new();
        sign.learn(&bar(false), "%").expect("one character");
        let (mut frames, readings, asked) = guessing(sign.with_guesses(None, None));
        frames.handle(Ok(frame(&bar(false), WINDOW)));
        assert_eq!(problems(&readings).len(), 1);
        assert_eq!(asked.try_iter().count(), 0);
    }

    #[test]
    fn a_text_reader_that_cannot_answer_is_a_problem_of_the_value_said_once() {
        let (mut frames, readings, asked) = guessing(knows_the_bar().with_guesses(None, None));
        let hooked = bar(true);
        let start = Instant::now();
        let at = |after: Duration| Frame {
            received: start + after,
            ..frame(&hooked, WINDOW)
        };
        frames.handle(Ok(at(Duration::ZERO)));
        assert_eq!(problems(&readings).len(), 1);
        reply(
            asked.try_recv().expect("it asks"),
            Err("cannot guess: no model"),
        );
        frames.handle(Ok(at(Duration::ZERO)));
        assert_eq!(problems(&readings), ["value 0 cannot guess: no model"]);
        assert_eq!(asked.try_iter().count(), 0, "it waits before it asks again");
        // The same failure again is not said again.
        frames.handle(Ok(at(FIRST_WAIT)));
        reply(
            asked.try_recv().expect("it asks again"),
            Err("cannot guess: no model"),
        );
        frames.handle(Ok(at(FIRST_WAIT)));
        assert_eq!(problems(&readings), [] as [&str; 0]);
    }

    #[test]
    fn a_value_says_a_problem_again_once_it_was_read_in_between() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, _control) = mpsc::channel();
        let mut value = red_at("count", 1, 1);
        value.check.drawn.region = Region::new(1, 1, 2, 1).expect("not empty");
        // A reader that knows a red pixel as a 1.
        let mut reader = DigitReader::new();
        reader
            .learn(&frame_image(3, 3, |x, y| (x, y) == (1, 1)), "1")
            .expect("one character");
        value.check.drawn.check = Check::Number {
            reader,
            whole: false,
        };
        let job = job(vec![value]);
        let mut frames = frames_at(&job, WINDOW, events, control);
        let none = frame_image(4, 3, |_, _| false);
        let one = frame_image(4, 3, |x, y| (x, y) == (1, 1));
        let no_ink = "value 0 cannot be read: nothing in the region stands out from its background";
        frames.handle(Ok(frame(&none, WINDOW)));
        frames.handle(Ok(frame(&none, WINDOW)));
        assert_eq!(problems(&readings), [no_ink]);
        frames.handle(Ok(frame(&one, WINDOW)));
        assert_eq!(
            flags(&readings),
            [(0, Value::Number(Number::new(1.0).expect("finite")))]
        );
        frames.handle(Ok(frame(&none, WINDOW)));
        let lost = readings.try_recv().expect("the value stopped reading");
        assert!(matches!(lost, Reading::Frame { changes, .. } if changes == [(0, None)]));
        assert_eq!(problems(&readings), [no_ink]);
        frames.handle(Ok(frame(&none, WINDOW)));
        assert_eq!(readings.try_recv(), Err(TryRecvError::Empty));
        frames.handle(Ok(frame(&one, WINDOW)));
        assert_eq!(
            flags(&readings),
            [(0, Value::Number(Number::new(1.0).expect("finite")))],
            "the same number must be sent after an unreadable frame"
        );
    }

    #[test]
    fn a_closed_window_tells_the_reader_to_look_again() {
        let (events, _readings) = mpsc::channel::<Reading>();
        let (control, told) = mpsc::channel();
        let icon = job(vec![red_at("icon", 0, 0)]);
        let mut frames = frames_at(&icon, WINDOW, events, control);
        let closed = io::Error::new(io::ErrorKind::NotConnected, "the captured window closed");
        assert_eq!(frames.handle(Err(closed)), NextFrame::Never);
        assert_eq!(
            told.try_recv(),
            Ok(Control::Lost(
                "its capture ended: the captured window closed".to_owned()
            ))
        );
    }

    #[test]
    fn frames_that_keep_failing_restart_the_capture() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, told) = mpsc::channel();
        let icon = job(vec![red_at("icon", 0, 0)]);
        let mut frames = frames_at(&icon, WINDOW, events, control);
        let red = frame_image(2, 2, |_, _| true);
        let failed = || Err(io::Error::other("the copy failed"));
        frames.handle(Ok(frame(&red, WINDOW)));
        for _ in 1..RESTART_AFTER {
            frames.handle(failed());
        }
        frames.handle(Ok(frame(&red, WINDOW)));
        for _ in 1..RESTART_AFTER {
            frames.handle(failed());
        }
        // A saved region that does not fit its own window size fails every
        // capture alike, so it does not count.
        frames.handle(outside(WINDOW));
        assert_eq!(
            told.try_recv(),
            Err(TryRecvError::Empty),
            "a good frame starts the count again"
        );
        readings.try_iter().for_each(drop);
        assert_eq!(
            frames.handle(failed()),
            NextFrame::Never,
            "it wants no frame the capture would hand it until it closes"
        );
        assert_eq!(
            told.try_recv(),
            Ok(Control::Failing("the copy failed".to_owned()))
        );
        let restart: Vec<Reading> = readings.try_iter().collect();
        assert_eq!(
            restart,
            [
                Reading::Problem {
                    session: SessionId(3),
                    problem: "a frame cannot be read: the copy failed".to_owned()
                },
                Reading::Unseen {
                    session: SessionId(3),
                    reader: ReaderNumber(2),
                },
            ]
        );
    }

    #[test]
    fn a_frame_whose_reading_panics_tells_the_reader_and_wants_no_more_frames() {
        let (events, readings) = mpsc::channel::<Tripwire>();
        let (control, told) = mpsc::channel();
        let job = job(vec![red_at("icon", 0, 0)]);
        let placed = place(&job.plan, WINDOW);
        let mut frames = FrameReader::new(
            &job,
            placed,
            events,
            control,
            mpsc::channel().1,
            mpsc::channel().1,
            no_text(),
        );
        let red = frame_image(2, 2, |_, _| true);
        assert_eq!(frames.handle(Ok(frame(&red, WINDOW))), NextFrame::Never);
        assert_eq!(told.try_recv(), Ok(Control::Panicked("broke".to_owned())));
        assert_eq!(readings.try_recv(), Err(TryRecvError::Empty));
        assert_eq!(told.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn a_restarted_capture_whose_first_frame_panics_has_not_recovered() {
        let (events, _readings) = mpsc::channel::<Tripwire>();
        let (control, told) = mpsc::channel();
        let job = job(vec![red_at("icon", 0, 0)]);
        let placed = place(&job.plan, WINDOW);
        let mut frames = FrameReader::new(
            &job,
            placed,
            events,
            control,
            mpsc::channel().1,
            mpsc::channel().1,
            no_text(),
        );
        let mut recovery = Recovery::new();
        recovery.failed("reading a frame panicked".to_owned(), None, Instant::now());
        frames.carry(&recovery, Vec::new());
        let red = frame_image(2, 2, |_, _| true);
        frames.handle(Ok(frame(&red, WINDOW)));
        assert_eq!(
            told.try_iter().collect::<Vec<_>>(),
            [Control::Panicked("broke".to_owned())]
        );
    }

    #[test]
    fn a_restarted_capture_logs_the_same_failure_once_and_says_when_it_reads() {
        let (events, readings) = mpsc::channel::<Reading>();
        let (control, told) = mpsc::channel();
        let icon = job(vec![red_at("icon", 0, 0)]);
        let mut frames = frames_at(&icon, WINDOW, events, control);
        let mut recovery = Recovery::new();
        recovery.failed(
            "the capture starts again".to_owned(),
            Some("the copy failed".to_owned()),
            Instant::now(),
        );
        frames.carry(&recovery, Vec::new());
        frames.handle(Err(io::Error::other("the copy failed")));
        assert_eq!(problems(&readings), Vec::<String>::new(), "logged already");
        let red = frame_image(2, 2, |_, _| true);
        frames.handle(Ok(frame(&red, WINDOW)));
        frames.handle(Ok(frame(&red, WINDOW)));
        assert_eq!(told.try_iter().collect::<Vec<_>>(), [Control::Recovered]);
    }
}
