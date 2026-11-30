//! The authoring file for automations: when a value becomes true, run
//! actions in order.
//!
//! The setup app keeps every automation in one `automations.json`, apart
//! from the applications' files, because an automation is its own thing: it
//! names a value by its application's ID and the value's ID, and any number
//! of automations can use the same value. The file is JSON, so a person can
//! read it and a text diff shows a change.
//!
//! [`AutomationsFile::parse`] checks the file as a whole, and
//! [`AutomationDef::compile`] one automation against the saved applications,
//! so one broken automation leaves the others usable. Both the setup app's
//! save and the runtime ask `appytappy_sources::automation::Runnable`, which
//! calls `compile` and also reads the value and the click pictures, so an
//! automation that saves is one the runtime can run, as long as its
//! application's files do not change.

use std::error::Error;
use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::action::{
    Action, AppName, KeyChord, MediaCommand, MediaTarget, OpenTarget, SoundFile, VolumeLevel,
    VolumeTarget,
};
use crate::anti_cheat::allows_input;
use crate::app_file::{AppFile, RegionDef, SizeDef, ValueDef, ValueKind};
use crate::click::{
    Click, ClickAt, ClickButton, ClickDelivery, ClickPicture, Corner, InvalidClick, Spot,
};
use crate::rule::{Comparison, Condition, MAX_RELEASE, MIN_RELEASE, Rule, RuleError, UndoStep};
use crate::signal::{Number, SignalName, StateName, Value};

/// The format version this build writes and reads.
pub const FORMAT: u32 = 1;

/// The longest cooldown, in milliseconds: a day.
pub const MAX_COOLDOWN_MS: u32 = 86_400_000;

/// What an ID must look like, as a sentence.
const ID_RULES: &str = "must start with a lowercase letter and use only lowercase letters, \
                        digits and underscores";

/// Every automation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AutomationsFile {
    /// The format version, [`FORMAT`].
    pub format: u32,
    /// The automations, in the order the user sees them.
    pub automations: Vec<AutomationDef>,
}

impl Default for AutomationsFile {
    fn default() -> Self {
        Self {
            format: FORMAT,
            automations: Vec::new(),
        }
    }
}

/// An automation that fits the saved applications, from
/// [`AutomationDef::compile`]: its rule, the value it watches, and the
/// applications its clicks click in.
#[derive(Debug)]
pub struct Compiled<'apps> {
    /// The rule to run, reading the value as [`Compiled::signal`].
    pub rule: Rule,
    /// The signal the rule reads: the value's ID, which is unique within its
    /// application.
    pub signal: SignalName,
    /// The ID of the value's application, which is its folder's name.
    pub app_id: &'apps str,
    /// The value's application.
    pub app: &'apps AppFile,
    /// The value the rule reads.
    pub value: &'apps ValueDef,
    /// The application each of the rule's clicks clicks in, by ID, in the
    /// order of its clicks, its undo's last.
    pub targets: Vec<(&'apps str, &'apps AppFile)>,
}

/// One automation: a condition on a value, the actions to run in order when
/// it becomes true, and the undo to run in order when it stops being true.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AutomationDef {
    /// The automation's ID, unique within the file, such as `pause_music`.
    pub id: String,
    /// The automation's name as the user sees it, such as `Pause music`.
    pub name: String,
    /// Whether the runtime runs it.
    pub enabled: bool,
    /// The condition that makes it run.
    pub when: WhenDef,
    /// The actions, run in order.
    pub actions: Vec<ActionDef>,
    /// What to do, in order, when the condition stops being true; empty for
    /// nothing.
    pub undo: Vec<UndoDef>,
    /// How long after running it cannot run again, in milliseconds.
    #[serde(default)]
    pub cooldown_ms: u32,
    /// How long the condition must stay false, in milliseconds, before the
    /// undo runs and the automation can run again.
    pub release_ms: u32,
}

/// A comparison of one saved value with a target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WhenDef {
    /// The ID of the value's application, such as `example`.
    pub app: String,
    /// The value's ID within that application, such as `progress`.
    pub value: String,
    /// How the value relates to the target.
    pub is: Comparison,
    /// What the value is compared with.
    pub target: TargetDef,
}

impl WhenDef {
    /// The condition, comparing `signal` with the target.
    ///
    /// # Errors
    ///
    /// Returns the problem as a sentence the setup app can show: a target
    /// that is not a finite number or a valid state name, or a yes-or-no or
    /// state target compared by order.
    pub fn condition(&self, signal: SignalName) -> Result<Condition, String> {
        let target = match &self.target {
            TargetDef::Number(number) => Value::Number(
                Number::new(*number)
                    .ok_or_else(|| "the number to compare with is not finite".to_owned())?,
            ),
            TargetDef::Flag(flag) => Value::Flag(*flag),
            TargetDef::State(name) => {
                Value::State(StateName::target(name).map_err(|error| error.to_string())?)
            },
        };
        let kind = if matches!(target, Value::State(_)) {
            "a state"
        } else {
            "a yes-or-no value"
        };
        Condition::compare(signal, self.is, target)
            .map_err(|_ordered| format!("{kind} can only be compared with \"is\" or \"is not\""))
    }
}

/// What a value is compared with: a number, yes or no, or a state's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(untagged)]
pub enum TargetDef {
    /// A number, for a value a number or bar fill check reads.
    Number(f64),
    /// Yes or no, for a value a color check reads.
    Flag(bool),
    /// The name of a state, or [`crate::signal::NO_STATE`], for a value a
    /// state check reads.
    State(String),
}

impl TargetDef {
    /// Checks that a condition can compare `value` with this target: a
    /// number with a number, yes or no with yes or no, and a state with one
    /// of the value's states or `none`.
    ///
    /// # Errors
    ///
    /// Returns why it cannot, as a sentence the setup app can show.
    pub fn suits(&self, value: &ValueDef) -> Result<(), String> {
        let check = &value.screen.check;
        match (check.reads(), self) {
            (ValueKind::Number, Self::Number(_)) | (ValueKind::Flag, Self::Flag(_)) => Ok(()),
            (ValueKind::State, Self::State(name)) if check.reads_state(name) => Ok(()),
            (ValueKind::State, Self::State(name)) => {
                Err(format!("{} has no state named {name:?}", value.name))
            },
            (ValueKind::Number, Self::Flag(_) | Self::State(_)) => Err(format!(
                "{} reads a number, so compare it with a number",
                value.name
            )),
            (ValueKind::Flag, Self::Number(_) | Self::State(_)) => Err(format!(
                "{} reads yes or no, so compare it with yes or no",
                value.name
            )),
            (ValueKind::State, Self::Number(_) | Self::Flag(_)) => Err(format!(
                "{} reads a state, so compare it with one of its states",
                value.name
            )),
        }
    }
}

/// One step of an automation's undo, as the file spells it: `"putBack"`,
/// or `{"action": ...}` with an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum UndoDef {
    /// Put back what the automation's actions changed that can be put back.
    PutBack,
    /// Run an action.
    Action(ActionDef),
}

/// One action, as the file spells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ActionDef {
    /// Controls media playback.
    Media {
        /// What to do.
        command: MediaCommand,
        /// The executable whose media session to control, such as
        /// `Player.exe`, or `None` for the session Windows considers current.
        #[serde(default)]
        app: Option<String>,
    },
    /// Sets a volume.
    Volume {
        /// The level, from 0 to 100.
        percent: u8,
        /// The executable whose volume to set, such as `Player.exe`, or
        /// `None` for the whole system.
        #[serde(default)]
        app: Option<String>,
    },
    /// Presses keys, which go to whichever window has the keyboard focus.
    Keys {
        /// The keys, such as `Ctrl+Shift+M`; [`KeyChord::parse`] reads them.
        keys: String,
    },
    /// Opens a program, a file, or a web link.
    Open {
        /// A full path or an `http` or `https` link; [`OpenTarget::parse`]
        /// reads it.
        target: String,
    },
    /// Plays a WAV file.
    Sound {
        /// The file's full path; [`SoundFile::parse`] reads it.
        file: String,
    },
    /// Clicks in a window of another saved application.
    #[serde(rename_all = "camelCase")]
    Click {
        /// The ID of the saved application it clicks in.
        app: String,
        /// Which button, and how many times.
        button: ClickButtonDef,
        /// How it reaches the window: with the cursor when left out.
        #[serde(default)]
        delivery: ClickDeliveryDef,
        /// Whether the window that was in front gets the focus back after a
        /// click with the cursor. A click sent as messages moves no focus
        /// and does not read this.
        #[serde(default = "yes")]
        return_focus: bool,
        /// Where it clicks.
        at: ClickAtDef,
    },
}

/// The default of [`ActionDef::Click`]'s `return_focus`.
const fn yes() -> bool {
    true
}

/// [`ClickButton`] as the file spells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ClickButtonDef {
    /// [`ClickButton::Left`].
    Left,
    /// [`ClickButton::Right`].
    Right,
    /// [`ClickButton::Double`].
    Double,
}

impl From<ClickButtonDef> for ClickButton {
    fn from(button: ClickButtonDef) -> Self {
        match button {
            ClickButtonDef::Left => Self::Left,
            ClickButtonDef::Right => Self::Right,
            ClickButtonDef::Double => Self::Double,
        }
    }
}

/// How a click reaches its window, as the file spells it: with the cursor
/// when the file names none. A cursor click's return of the focus is the
/// action's own field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ClickDeliveryDef {
    /// [`ClickDelivery::Cursor`].
    #[default]
    Cursor,
    /// [`ClickDelivery::Message`].
    Message,
}

impl ClickDeliveryDef {
    /// The delivery this names. Only a cursor click keeps `return_focus`.
    #[must_use]
    pub const fn to_delivery(self, return_focus: bool) -> ClickDelivery {
        match self {
            Self::Cursor => ClickDelivery::Cursor { return_focus },
            Self::Message => ClickDelivery::Message,
        }
    }
}

/// [`Corner`] as the file spells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CornerDef {
    /// [`Corner::TopLeft`].
    TopLeft,
    /// [`Corner::TopRight`].
    TopRight,
    /// [`Corner::BottomLeft`].
    BottomLeft,
    /// [`Corner::BottomRight`].
    BottomRight,
}

impl From<CornerDef> for Corner {
    fn from(corner: CornerDef) -> Self {
        match corner {
            CornerDef::TopLeft => Self::TopLeft,
            CornerDef::TopRight => Self::TopRight,
            CornerDef::BottomLeft => Self::BottomLeft,
            CornerDef::BottomRight => Self::BottomRight,
        }
    }
}

/// A point in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PointDef {
    /// Across.
    pub x: u32,
    /// Down.
    pub y: u32,
}

/// Where a click lands, as the file spells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ClickAtDef {
    /// The same place every time, measured from a corner of the window.
    #[serde(rename_all = "camelCase")]
    Spot {
        /// The corner it is measured from.
        corner: CornerDef,
        /// How far across from the corner, in pixels.
        x: u32,
        /// How far up or down from the corner, in pixels.
        y: u32,
    },
    /// A place on a picture, wherever it is found in an area of the window.
    #[serde(rename_all = "camelCase")]
    Picture {
        /// The picture's file name among the click pictures.
        image: String,
        /// The window's size when the picture was taken.
        window_size: SizeDef,
        /// The area of the window the picture is looked for in.
        search: RegionDef,
        /// Where on the picture to press, from its top-left corner.
        press: PointDef,
        /// How far, on average, each compared pixel's red, green, and blue
        /// may be from the picture's.
        tolerance: u8,
    },
}

impl ClickAtDef {
    /// Where this says to click.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidClick`] when a spot is too far from its corner, or a
    /// picture's name or area is not usable.
    pub fn to_at(&self) -> Result<ClickAt, InvalidClick> {
        Ok(match self {
            Self::Spot { corner, x, y } => ClickAt::Spot(Spot::new((*corner).into(), *x, *y)?),
            Self::Picture {
                image,
                window_size,
                search,
                press,
                tolerance,
            } => ClickAt::Picture(ClickPicture::new(
                image,
                (window_size.width, window_size.height),
                *search,
                (press.x, press.y),
                *tolerance,
            )?),
        })
    }

    /// The picture's file name, for a click on a picture.
    #[must_use]
    pub fn image(&self) -> Option<&str> {
        match self {
            Self::Spot { .. } => None,
            Self::Picture { image, .. } => Some(image),
        }
    }

    /// The picture's file name, to change in place, for a click on a
    /// picture.
    pub const fn image_mut(&mut self) -> Option<&mut String> {
        match self {
            Self::Spot { .. } => None,
            Self::Picture { image, .. } => Some(image),
        }
    }
}

impl ActionDef {
    /// The action this describes.
    ///
    /// # Errors
    ///
    /// Returns the problem as a sentence: an executable name that is empty or
    /// too long, a volume over 100, keys that do not read as a key press, a
    /// target to open that is not a full path or a web link, or a sound that
    /// is not a full path to a WAV file, or a click whose application ID,
    /// spot, or picture cannot be used.
    pub fn to_action(&self) -> Result<Action, String> {
        let app = |name: &Option<String>| {
            name.as_deref()
                .map(|name| {
                    AppName::new(name.trim()).map_err(|_invalid| {
                        "an action's application must be an executable name, such as Player.exe"
                            .to_owned()
                    })
                })
                .transpose()
        };
        Ok(match self {
            Self::Media { command, app: name } => Action::Media {
                target: app(name)?.map_or(MediaTarget::Current, MediaTarget::App),
                command: *command,
            },
            Self::Volume { percent, app: name } => Action::SetVolume {
                target: app(name)?.map_or(VolumeTarget::System, VolumeTarget::App),
                level: VolumeLevel::from_percent(*percent)
                    .ok_or_else(|| "a volume runs from 0 to 100 percent".to_owned())?,
            },
            Self::Keys { keys } => {
                Action::PressKeys(KeyChord::parse(keys).map_err(|invalid| invalid.to_string())?)
            },
            Self::Open { target } => {
                Action::Open(OpenTarget::parse(target).map_err(|invalid| invalid.to_string())?)
            },
            Self::Sound { file } => {
                Action::PlaySound(SoundFile::parse(file).map_err(|invalid| invalid.to_string())?)
            },
            Self::Click {
                app,
                button,
                delivery,
                return_focus,
                at,
            } => Action::Click(
                at.to_at()
                    .and_then(|at| {
                        let delivery = delivery.to_delivery(*return_focus);
                        Click::new(app, (*button).into(), delivery, at)
                    })
                    .map_err(|invalid| invalid.to_string())?,
            ),
        })
    }
}

impl AutomationDef {
    /// Checks the automation against the saved applications `apps`, those
    /// whose files read, by ID, and makes the rule the runtime runs for it.
    /// These are the file's rules for whether an automation can run;
    /// `appytappy_sources::automation::Runnable` adds the value's check and
    /// the click pictures, and the setup app's save and the runtime both ask
    /// it, so an application whose files change stops running an automation
    /// that does not fit them.
    ///
    /// The automation needs a name, a valid rule, a value that is still
    /// saved, and a target of the kind that value reads. It may press keys
    /// or click only when its application's anti-cheat class is none, as the
    /// policy in [`allows_input`] says, and a click also needs the
    /// application it clicks in among `apps` with the class none. Its own ID
    /// is not checked: the runtime never reads it, and the setup app keeps
    /// it as its own key. An application whose file does not read is not
    /// among `apps`, and whoever read it says why.
    ///
    /// The rule reads the value as the signal named by the value's ID, which
    /// is unique within its application.
    ///
    /// # Errors
    ///
    /// Returns the first problem as a sentence the setup app can show.
    pub fn compile<'apps>(
        &self,
        apps: &[(&'apps str, &'apps AppFile)],
    ) -> Result<Compiled<'apps>, String> {
        if self.name.trim().is_empty() {
            return Err("it has no name".to_owned());
        }
        let signal = SignalName::new(&self.when.value)
            .map_err(|_invalid| format!("the ID of the value it watches {ID_RULES}"))?;
        let rule = self.to_rule(signal.clone())?;
        let find = |id: &str| apps.iter().find(|(app, _)| *app == id).copied();
        let Some((app_id, app)) = find(&self.when.app) else {
            return Err(format!(
                "its application {} is no longer saved or cannot be read",
                self.when.app
            ));
        };
        let Some(value) = app.values.iter().find(|value| value.id == self.when.value) else {
            return Err(format!("{} no longer has the value it watches", app.name));
        };
        // Read from the rule's actions, so a new kind of action that sends
        // input is covered as soon as `Action::input_sent` names it.
        if let Some(what) = rule.every_action().find_map(Action::input_sent)
            && !allows_input(app.anti_cheat)
        {
            return Err(format!(
                "it {what}, which anti-cheat can treat as cheating, so it can run only once \
                 {}'s anti-cheat is set to none",
                app.name
            ));
        }
        // A click also needs the application it clicks in saved with the
        // class none, since its anti-cheat sees the click too.
        let mut targets = Vec::new();
        for action in rule.every_action() {
            let Action::Click(click) = action else {
                continue;
            };
            let Some((target_id, target)) = find(&click.app) else {
                return Err(format!(
                    "the application {} it clicks in is no longer saved or cannot be read",
                    click.app
                ));
            };
            if !allows_input(target.anti_cheat) {
                return Err(format!(
                    "it clicks in {}, which anti-cheat can treat as cheating, so it can run \
                     only once {}'s anti-cheat is set to none",
                    target.name, target.name
                ));
            }
            targets.push((target_id, target));
        }
        self.when.target.suits(value)?;
        Ok(Compiled {
            rule,
            signal,
            app_id,
            app,
            value,
            targets,
        })
    }

    /// The rule for this automation, reading the watched value as the signal
    /// `signal`. It runs its actions when the condition becomes true, and may
    /// run again once the condition stopped being true, when it runs its
    /// undo.
    fn to_rule(&self, signal: SignalName) -> Result<Rule, String> {
        if self.cooldown_ms > MAX_COOLDOWN_MS {
            return Err("the wait before it can run again is longer than a day".to_owned());
        }
        let condition = self.when.condition(signal)?;
        if self.actions.is_empty() {
            return Err("add an action".to_owned());
        }
        let actions = self
            .actions
            .iter()
            .map(ActionDef::to_action)
            .collect::<Result<Box<[Action]>, String>>()?;
        let undo = self
            .undo
            .iter()
            .map(|step| match step {
                UndoDef::PutBack => Ok(UndoStep::PutBack),
                UndoDef::Action(action) => action.to_action().map(UndoStep::Run),
            })
            .collect::<Result<Box<[UndoStep]>, String>>()?;
        Rule::new(
            condition,
            actions,
            Duration::from_millis(self.cooldown_ms.into()),
            Duration::from_millis(self.release_ms.into()),
            undo,
        )
        .map_err(|error| match error {
            RuleError::NothingToPutBack => "none of its actions can be put back, because only \
                                            pausing, playing, and setting a volume can be; take \
                                            putting back out of its undo or add one of those"
                .to_owned(),
            RuleError::Release => format!(
                "the wait after it stops being true must be from {} to {} seconds",
                MIN_RELEASE.as_secs_f64(),
                MAX_RELEASE.as_secs_f64()
            ),
            other => other.to_string(),
        })
    }

    /// Every action the automation names: its actions, then its undo's.
    pub fn every_action(&self) -> impl Iterator<Item = &ActionDef> {
        self.actions
            .iter()
            .chain(self.undo.iter().filter_map(|step| match step {
                UndoDef::PutBack => None,
                UndoDef::Action(action) => Some(action),
            }))
    }

    /// Every action the automation names, to change in place: its actions,
    /// then its undo's.
    pub fn every_action_mut(&mut self) -> impl Iterator<Item = &mut ActionDef> {
        self.actions
            .iter_mut()
            .chain(self.undo.iter_mut().filter_map(|step| match step {
                UndoDef::PutBack => None,
                UndoDef::Action(action) => Some(action),
            }))
    }

    /// Whether the automation watches the value `value` of the application
    /// `app`.
    #[must_use]
    pub fn watches(&self, app: &str, value: &str) -> bool {
        self.when.app == app && self.when.value == value
    }
}

impl AutomationsFile {
    /// Reads a file's JSON and checks its format version. An automation that
    /// breaks a rule is kept, and [`AutomationDef::compile`] says why.
    ///
    /// # Errors
    ///
    /// Returns an [`AutomationsError`] naming the problem: JSON that does not
    /// fit the format, or another format version.
    pub fn parse(json: &str) -> Result<Self, AutomationsError> {
        let mut file: Self = serde_json::from_str(json)
            .map_err(|error| AutomationsError::Json(error.to_string()))?;
        file.check()?;
        file.unique_ids();
        Ok(file)
    }

    /// Give each automation a stable ID before either program filters disabled or broken rules.
    /// The first occurrence keeps its ID. The next save writes any repairs.
    fn unique_ids(&mut self) {
        let mut ids = crate::names::AutomationIds::default();
        let mut repair = Vec::new();
        for automation in &mut self.automations {
            if SignalName::new(&automation.id).is_err() || !ids.reserve(&automation.id) {
                repair.push(automation);
            }
        }
        for automation in repair {
            automation.id = ids.assign(&automation.name);
        }
    }

    /// The file as pretty JSON, ending with a newline.
    #[must_use]
    pub fn to_json(&self) -> String {
        // The format holds only strings, numbers, booleans, and lists, and
        // [`AutomationsFile::check`] keeps every number finite, so
        // serializing cannot fail; an empty object stands in should that
        // ever change.
        let mut json = serde_json::to_string_pretty(self).unwrap_or_else(|_error| "{}".to_owned());
        json.push('\n');
        json
    }

    /// The file names of every picture the automations' clicks look for.
    #[must_use]
    pub fn images(&self) -> Vec<&str> {
        self.automations
            .iter()
            .flat_map(AutomationDef::every_action)
            .filter_map(|action| match action {
                ActionDef::Click { at, .. } => at.image(),
                _ => None,
            })
            .collect()
    }

    /// Checks the format version, which decides how the whole file reads.
    ///
    /// # Errors
    ///
    /// Returns [`AutomationsError::Format`] for another version.
    pub fn check(&self) -> Result<(), AutomationsError> {
        if self.format == FORMAT {
            Ok(())
        } else {
            Err(AutomationsError::Format(self.format))
        }
    }

    /// The automations that watch the value `value` of the application
    /// `app`.
    pub fn watching<'file>(
        &'file self,
        app: &'file str,
        value: &'file str,
    ) -> impl Iterator<Item = &'file AutomationDef> {
        self.automations
            .iter()
            .filter(move |automation| automation.watches(app, value))
    }
}

/// The automations file cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomationsError {
    /// The JSON does not fit the format.
    Json(String),
    /// The file has a format version this build does not know.
    Format(u32),
}

impl fmt::Display for AutomationsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(formatter, "the automations file is not valid: {error}"),
            Self::Format(format) => write!(
                formatter,
                "the automations file has format {format}, but this version of AppyTappy reads \
                 format {FORMAT}"
            ),
        }
    }
}

impl Error for AutomationsError {}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::anti_cheat::AntiCheatClass;
    use crate::app_file::{
        CheckDef, ColorDef, FORMAT as APP_FORMAT, OriginDef, ReferenceDef, RegionDef, SampleDef,
        ScreenDef, SizeChangesDef, SizeDef, StateDef, ValueDef, WindowDef,
    };
    use crate::names::sample_name;
    use crate::window_match::WindowFacts;

    fn value(id: &str, name: &str, check: CheckDef) -> ValueDef {
        ValueDef {
            id: id.to_owned(),
            name: name.to_owned(),
            origin: OriginDef::ByHand,
            screen: ScreenDef {
                window_size: SizeDef {
                    width: 100,
                    height: 50,
                },
                region: RegionDef {
                    x: 0,
                    y: 0,
                    width: 10,
                    height: 10,
                },
                check,
                pin: None,
                reading_area: false,
                fixes: Vec::new(),
            },
        }
    }

    fn app() -> AppFile {
        let white = ColorDef {
            red: 255,
            green: 255,
            blue: 255,
        };
        AppFile {
            format: APP_FORMAT,
            name: "Example App".to_owned(),
            window: WindowDef::exact(WindowFacts {
                title: "Example App",
                class: "ExampleWindow",
                executable: "Example.exe",
            }),
            size_changes: SizeChangesDef::Often,
            anti_cheat: AntiCheatClass::Unknown,
            overlay: None,
            checked: None,
            values: vec![
                value(
                    "progress",
                    "Progress",
                    CheckDef::Number {
                        reference: "percent".to_owned(),
                        whole: false,
                        characters: None,
                    },
                ),
                value(
                    "health",
                    "Health",
                    CheckDef::BarFill {
                        filled: white,
                        empty: ColorDef {
                            red: 0,
                            green: 0,
                            blue: 0,
                        },
                    },
                ),
                value(
                    "icon_visible",
                    "Icon visible",
                    CheckDef::Color {
                        color: white,
                        tolerance: 10,
                    },
                ),
                value(
                    "status",
                    "Status",
                    CheckDef::State {
                        states: ["Paused", "Live"]
                            .iter()
                            .zip(1_u8..)
                            .map(|(name, number)| StateDef {
                                name: (*name).to_owned(),
                                image: format!("status-{number}.png"),
                            })
                            .collect(),
                        tolerance: 10,
                    },
                ),
            ],
            references: vec![ReferenceDef {
                id: "percent".to_owned(),
                name: "Percent".to_owned(),
                origin: OriginDef::ByHand,
                samples: vec![SampleDef {
                    image: sample_name("percent", 1),
                    text: "12%".to_owned(),
                }],
                characters: None,
                guesses: false,
            }],
        }
    }

    fn progress() -> SignalName {
        SignalName::new("example_progress").expect("valid")
    }

    fn pause_music() -> AutomationDef {
        AutomationDef {
            id: "pause_music".to_owned(),
            name: "Pause music".to_owned(),
            enabled: true,
            when: WhenDef {
                app: "example".to_owned(),
                value: "progress".to_owned(),
                is: Comparison::AtLeast,
                target: TargetDef::Number(90.0),
            },
            actions: vec![
                ActionDef::Media {
                    command: MediaCommand::Pause,
                    app: Some("Player.exe".to_owned()),
                },
                ActionDef::Volume {
                    percent: 20,
                    app: None,
                },
            ],
            undo: vec![UndoDef::PutBack],
            cooldown_ms: 0,
            release_ms: 1000,
        }
    }

    fn file(automations: Vec<AutomationDef>) -> AutomationsFile {
        AutomationsFile {
            format: FORMAT,
            automations,
        }
    }

    /// Whether `automation` can run with the example application.
    fn check(automation: &AutomationDef) -> Result<(), String> {
        automation.compile(&[("example", &app())]).map(drop)
    }

    fn problem(automation: AutomationDef) -> String {
        check(&automation).expect_err("broken")
    }

    #[test]
    fn a_file_reads_back_what_it_wrote() {
        let mut flag = pause_music();
        flag.id = "lower_volume".to_owned();
        flag.when.value = "icon_visible".to_owned();
        flag.when.is = Comparison::Equals;
        flag.when.target = TargetDef::Flag(true);
        flag.enabled = false;
        flag.cooldown_ms = 1500;
        let mut state = pause_music();
        state.id = "paused".to_owned();
        state.when.value = "status".to_owned();
        state.when.is = Comparison::Equals;
        state.when.target = TargetDef::State("Paused".to_owned());
        let written = file(vec![pause_music(), flag, state]);
        let json = written.to_json();
        assert!(json.ends_with("}\n"));
        assert!(json.contains("\"is\": \"atLeast\""));
        assert!(json.contains("\"target\": 90.0"));
        assert!(json.contains("\"target\": true"));
        assert!(json.contains("\"target\": \"Paused\""));
        assert!(json.contains("\"cooldownMs\": 1500"));
        assert!(json.contains("\"kind\": \"volume\""));
        assert!(json.contains("\"putBack\""));
        assert_eq!(AutomationsFile::parse(&json), Ok(written));
        assert_eq!(AutomationsFile::default(), file(Vec::new()));
    }

    #[test]
    fn parsing_repairs_ids_for_every_reader_without_taking_a_later_id() {
        let mut duplicate = pause_music();
        duplicate.name = "Lower volume".to_owned();
        let mut reserved = pause_music();
        reserved.id = "lower_volume".to_owned();
        let mut invalid = pause_music();
        invalid.id = "not an id".to_owned();
        invalid.name = "Skip ahead".to_owned();
        let json = file(vec![pause_music(), duplicate, reserved, invalid]).to_json();
        let parsed = AutomationsFile::parse(&json).expect("loads");
        assert_eq!(
            parsed
                .automations
                .iter()
                .map(|automation| automation.id.as_str())
                .collect::<Vec<_>>(),
            [
                "pause_music",
                "lower_volume_2",
                "lower_volume",
                "skip_ahead"
            ]
        );
        assert_eq!(
            AutomationsFile::parse(&parsed.to_json()).expect("reloads"),
            parsed
        );
    }

    #[test]
    fn short_spellings_fill_in_their_defaults() {
        let json = r#"{"format":1,"automations":[{"id":"skip","name":"Skip","enabled":true,
            "when":{"app":"example","value":"progress","is":"below","target":5},
            "actions":[{"kind":"media","command":"next"}],"undo":[],"releaseMs":1000}]}"#;
        let parsed = AutomationsFile::parse(json).expect("valid");
        let [automation] = parsed.automations.as_slice() else {
            panic!("one automation");
        };
        assert_eq!(automation.cooldown_ms, 0);
        assert_eq!(automation.when.target, TargetDef::Number(5.0));
        assert_eq!(
            automation.actions,
            [ActionDef::Media {
                command: MediaCommand::Next,
                app: None
            }]
        );
    }

    #[test]
    fn an_automation_becomes_a_rule_that_runs_when_its_condition_starts_to_hold() {
        let rule = pause_music().to_rule(progress()).expect("valid");
        let condition = rule.condition();
        // The rule reads the signal it was given, not the value's bare ID.
        let signal = progress();
        let reading = |raw| {
            BTreeMap::from([(
                signal.clone(),
                Value::Number(Number::new(raw).expect("finite")),
            )])
        };
        assert!(condition.holds(&reading(90.0)));
        assert!(!condition.holds(&reading(89.0)));
        assert_eq!(
            rule.actions(),
            [
                Action::Media {
                    target: MediaTarget::App(AppName::new("Player.exe").expect("valid")),
                    command: MediaCommand::Pause,
                },
                Action::SetVolume {
                    target: VolumeTarget::System,
                    level: VolumeLevel::from_percent(20).expect("valid"),
                },
            ]
        );
        assert_eq!(rule.undo(), [UndoStep::PutBack]);
        assert_eq!(rule.cooldown(), Duration::ZERO);

        let mut kept = pause_music();
        kept.undo = vec![UndoDef::Action(ActionDef::Media {
            command: MediaCommand::Pause,
            app: None,
        })];
        kept.cooldown_ms = 2500;
        kept.actions = vec![ActionDef::Media {
            command: MediaCommand::Play,
            app: None,
        }];
        let rule = kept.to_rule(progress()).expect("valid");
        assert_eq!(
            rule.undo(),
            [UndoStep::Run(Action::Media {
                target: MediaTarget::Current,
                command: MediaCommand::Pause,
            })]
        );
        assert_eq!(rule.cooldown(), Duration::from_millis(2500));
        assert_eq!(
            rule.actions(),
            [Action::Media {
                target: MediaTarget::Current,
                command: MediaCommand::Play,
            }]
        );
        let mut app_volume = pause_music();
        app_volume.actions = vec![ActionDef::Volume {
            percent: 0,
            app: Some(" Player.exe ".to_owned()),
        }];
        assert_eq!(
            app_volume.to_rule(progress()).expect("valid").actions(),
            [Action::SetVolume {
                target: VolumeTarget::App(AppName::new("Player.exe").expect("valid")),
                level: VolumeLevel::from_percent(0).expect("valid"),
            }]
        );
    }

    /// The file spells each with no copy of its own between them, so the
    /// derived spelling is the file's.
    #[test]
    fn comparisons_and_media_commands_keep_their_file_spelling() {
        fn spelled<T>(value: T, text: &str)
        where
            T: Serialize + for<'de> Deserialize<'de> + PartialEq + fmt::Debug,
        {
            let json = format!("\"{text}\"");
            assert_eq!(serde_json::to_string(&value).expect("writes"), json);
            assert_eq!(serde_json::from_str::<T>(&json).expect("reads"), value);
        }
        for (comparison, text) in [
            (Comparison::Below, "below"),
            (Comparison::AtMost, "atMost"),
            (Comparison::Equals, "equals"),
            (Comparison::NotEquals, "notEquals"),
            (Comparison::AtLeast, "atLeast"),
            (Comparison::Above, "above"),
        ] {
            spelled(comparison, text);
        }
        for (command, text) in [
            (MediaCommand::Play, "play"),
            (MediaCommand::Pause, "pause"),
            (MediaCommand::Next, "next"),
            (MediaCommand::Previous, "previous"),
        ] {
            spelled(command, text);
        }
    }

    #[test]
    fn mistakes_come_back_as_sentences() {
        let mut no_actions = pause_music();
        no_actions.actions.clear();
        assert_eq!(problem(no_actions), "add an action");

        let mut ordered_flag = pause_music();
        ordered_flag.when.target = TargetDef::Flag(true);
        assert!(problem(ordered_flag).contains("yes-or-no"));

        let mut infinite = pause_music();
        infinite.when.target = TargetDef::Number(f64::INFINITY);
        assert!(problem(infinite).contains("not finite"));

        let mut ordered_state = pause_music();
        ordered_state.when.target = TargetDef::State("Paused".to_owned());
        assert_eq!(
            problem(ordered_state),
            "a state can only be compared with \"is\" or \"is not\""
        );
        let mut bad_state = pause_music();
        bad_state.when.is = Comparison::Equals;
        bad_state.when.target = TargetDef::State(" Paused".to_owned());
        assert!(problem(bad_state).contains("starts or ends with a space"));
        let mut no_state = pause_music();
        no_state.when.value = "status".to_owned();
        no_state.when.is = Comparison::NotEquals;
        no_state.when.target = TargetDef::State("none".to_owned());
        assert_eq!(check(&no_state), Ok(()));

        let mut loud = pause_music();
        loud.actions = vec![ActionDef::Volume {
            percent: 101,
            app: None,
        }];
        assert!(problem(loud).contains("0 to 100"));

        for name in ["", "   ", "Player\n.exe"] {
            let mut unnamed = pause_music();
            unnamed.actions = vec![ActionDef::Media {
                command: MediaCommand::Pause,
                app: Some(name.to_owned()),
            }];
            assert!(problem(unnamed).contains("executable name"), "{name:?}");
        }

        let mut skip_only = pause_music();
        skip_only.actions = vec![ActionDef::Media {
            command: MediaCommand::Next,
            app: None,
        }];
        assert!(problem(skip_only).contains("none of its actions can be put back"));

        let mut keys_only = pause_music();
        keys_only.actions = vec![ActionDef::Keys {
            keys: "F9".to_owned(),
        }];
        assert!(problem(keys_only).contains("none of its actions can be put back"));

        for (kind, action) in [
            (
                "open",
                ActionDef::Open {
                    target: "https://example.com".to_owned(),
                },
            ),
            (
                "sound",
                ActionDef::Sound {
                    file: r"C:\Ding.wav".to_owned(),
                },
            ),
        ] {
            let mut only = pause_music();
            only.actions = vec![action];
            assert!(
                problem(only).contains("none of its actions can be put back"),
                "{kind}"
            );
        }

        let mut bad_open = pause_music();
        bad_open.undo.clear();
        bad_open.actions = vec![ActionDef::Open {
            target: "Timer.exe".to_owned(),
        }];
        assert!(problem(bad_open).contains("full path"));

        let mut bad_sound = pause_music();
        bad_sound.undo.clear();
        bad_sound.actions = vec![ActionDef::Sound {
            file: r"C:\Ding.mp3".to_owned(),
        }];
        assert!(problem(bad_sound).contains("WAV"));

        let mut bad_keys = pause_music();
        bad_keys.undo.clear();
        bad_keys.actions = vec![ActionDef::Keys {
            keys: "Ctrl+".to_owned(),
        }];
        assert!(problem(bad_keys).contains("Ctrl+Shift+M"));

        let mut bad_undo = pause_music();
        bad_undo.undo.push(UndoDef::Action(ActionDef::Volume {
            percent: 101,
            app: None,
        }));
        assert!(problem(bad_undo).contains("0 to 100"));
    }

    #[test]
    fn the_pictures_include_those_the_undo_clicks_on() {
        let picture = |image: &str| ActionDef::Click {
            app: "streaming_app".to_owned(),
            button: ClickButtonDef::Left,
            delivery: ClickDeliveryDef::Cursor,
            return_focus: true,
            at: ClickAtDef::Picture {
                image: image.to_owned(),
                window_size: SizeDef {
                    width: 100,
                    height: 100,
                },
                search: RegionDef {
                    x: 0,
                    y: 0,
                    width: 10,
                    height: 10,
                },
                press: PointDef { x: 1, y: 1 },
                tolerance: 20,
            },
        };
        let mut clicking = pause_music();
        clicking.actions = vec![picture("click-1.png")];
        clicking.undo = vec![UndoDef::PutBack, UndoDef::Action(picture("click-2.png"))];
        assert_eq!(
            file(vec![clicking]).images(),
            ["click-1.png", "click-2.png"]
        );
    }

    #[test]
    fn undo_is_spelled_as_put_back_or_an_action() {
        let json = r#"["putBack",{"action":{"kind":"media","command":"play","app":null}}]"#;
        let undo: Vec<UndoDef> = serde_json::from_str(json).expect("valid");
        assert_eq!(
            undo,
            [
                UndoDef::PutBack,
                UndoDef::Action(ActionDef::Media {
                    command: MediaCommand::Play,
                    app: None,
                }),
            ]
        );
        assert_eq!(serde_json::to_string(&undo).expect("writes"), json);
    }

    #[test]
    fn keys_are_spelled_as_text_and_read_as_a_key_press() {
        let json = r#"{"kind":"keys","keys":"ctrl+shift+m"}"#;
        let keys: ActionDef = serde_json::from_str(json).expect("valid");
        assert_eq!(
            keys.to_action(),
            Ok(Action::PressKeys(
                KeyChord::parse("Ctrl+Shift+M").expect("valid")
            ))
        );
        assert_eq!(
            serde_json::to_string(&keys).expect("serializes"),
            json,
            "the file keeps the keys as written"
        );
    }

    #[test]
    fn open_and_sound_actions_are_saved_as_written_and_read_as_actions() {
        for (json, action) in [
            (
                r#"{"kind":"open","target":"https://example.com/timer"}"#,
                Action::Open(OpenTarget::parse("https://example.com/timer").expect("valid")),
            ),
            (
                r#"{"kind":"sound","file":"C:\\Sounds\\Ding.wav"}"#,
                Action::PlaySound(SoundFile::parse(r"C:\Sounds\Ding.wav").expect("valid")),
            ),
        ] {
            let def: ActionDef = serde_json::from_str(json).expect("valid");
            assert_eq!(def.to_action(), Ok(action), "{json}");
            assert_eq!(serde_json::to_string(&def).expect("serializes"), json);
        }
    }

    #[test]
    fn keys_are_pressed_only_for_an_application_without_anti_cheat() {
        let mut press = pause_music();
        press.actions.push(ActionDef::Keys {
            keys: "F9".to_owned(),
        });
        let blocked = |class: AntiCheatClass| {
            let mut app = app();
            app.anti_cheat = class;
            press.compile(&[("example", &app)]).map(drop)
        };
        assert_eq!(blocked(AntiCheatClass::None), Ok(()));
        for class in [
            AntiCheatClass::Unknown,
            AntiCheatClass::UserMode,
            AntiCheatClass::KernelLevel,
        ] {
            assert_eq!(
                blocked(class),
                Err(
                    "it presses keys, which anti-cheat can treat as cheating, so it can run only \
                     once Example App's anti-cheat is set to none"
                        .to_owned()
                ),
                "{class:?}"
            );
        }
        assert_eq!(
            check(&pause_music()),
            Ok(()),
            "other actions run whatever the class"
        );
    }

    fn click_on(app: &str) -> ActionDef {
        ActionDef::Click {
            app: app.to_owned(),
            button: ClickButtonDef::Left,
            delivery: ClickDeliveryDef::Cursor,
            return_focus: true,
            at: ClickAtDef::Spot {
                corner: CornerDef::TopRight,
                x: 120,
                y: 40,
            },
        }
    }

    #[test]
    fn clicks_are_saved_as_written_and_read_as_actions() {
        let spot = r#"{"kind":"click","app":"streaming_app","button":"left","delivery":"cursor","returnFocus":true,"at":{"kind":"spot","corner":"topRight","x":120,"y":40}}"#;
        let picture = r#"{"kind":"click","app":"streaming_app","button":"double","delivery":"cursor","returnFocus":false,"at":{"kind":"picture","image":"click-1.png","windowSize":{"width":1920,"height":1080},"search":{"x":1500,"y":60,"width":180,"height":120},"press":{"x":40,"y":20},"tolerance":20}}"#;
        let spot_action = Action::Click(
            Click::new(
                "streaming_app",
                ClickButton::Left,
                ClickDelivery::Cursor { return_focus: true },
                ClickAt::Spot(Spot::new(Corner::TopRight, 120, 40).expect("valid")),
            )
            .expect("valid"),
        );
        let picture_action = Action::Click(
            Click::new(
                "streaming_app",
                ClickButton::Double,
                ClickDelivery::Cursor {
                    return_focus: false,
                },
                ClickAt::Picture(
                    ClickPicture::new(
                        "click-1.png",
                        (1920, 1080),
                        RegionDef {
                            x: 1500,
                            y: 60,
                            width: 180,
                            height: 120,
                        },
                        (40, 20),
                        20,
                    )
                    .expect("valid"),
                ),
            )
            .expect("valid"),
        );
        for (json, action, image) in [
            (spot, spot_action, None),
            (picture, picture_action, Some("click-1.png")),
        ] {
            let def: ActionDef = serde_json::from_str(json).expect("valid");
            assert_eq!(def.to_action(), Ok(action), "{json}");
            assert_eq!(serde_json::to_string(&def).expect("serializes"), json);
            let ActionDef::Click { at, .. } = &def else {
                panic!("a click");
            };
            assert_eq!(at.image(), image);
        }
        let right: ActionDef = serde_json::from_str(
            r#"{"kind":"click","app":"a","button":"right","at":{"kind":"spot","corner":"bottomLeft","x":1,"y":2}}"#,
        )
        .expect("valid");
        assert_eq!(
            right,
            ActionDef::Click {
                app: "a".to_owned(),
                button: ClickButtonDef::Right,
                delivery: ClickDeliveryDef::Cursor,
                return_focus: true,
                at: ClickAtDef::Spot {
                    corner: CornerDef::BottomLeft,
                    x: 1,
                    y: 2
                },
            },
            "it clicks with the cursor and the focus goes back unless the file says otherwise"
        );
        for (corner, read) in [
            ("topLeft", Corner::TopLeft),
            ("bottomRight", Corner::BottomRight),
        ] {
            let def: ActionDef = serde_json::from_str(&format!(
                r#"{{"kind":"click","app":"a","button":"left","at":{{"kind":"spot","corner":"{corner}","x":1,"y":2}}}}"#
            ))
            .expect("valid");
            let Ok(Action::Click(click)) = def.to_action() else {
                panic!("a click");
            };
            assert_eq!(
                click.at,
                ClickAt::Spot(Spot::new(read, 1, 2).expect("valid"))
            );
        }
    }

    #[test]
    fn a_click_sent_as_messages_keeps_no_return_of_the_focus() {
        for return_focus in ["", r#""returnFocus":false,"#, r#""returnFocus":true,"#] {
            let def: ActionDef = serde_json::from_str(&format!(
                r#"{{"kind":"click","app":"a","button":"left","delivery":"message",{return_focus}"at":{{"kind":"spot","corner":"topLeft","x":1,"y":2}}}}"#
            ))
            .expect("valid");
            let Ok(Action::Click(click)) = def.to_action() else {
                panic!("a click");
            };
            assert_eq!(click.delivery, ClickDelivery::Message, "{return_focus}");
        }
        assert!(
            serde_json::from_str::<ActionDef>(
                r#"{"kind":"click","app":"a","button":"left","delivery":"posted","at":{"kind":"spot","corner":"topLeft","x":1,"y":2}}"#
            )
            .is_err(),
            "a delivery the file does not know is refused"
        );
    }

    #[test]
    fn a_click_that_cannot_be_used_says_why() {
        let mut bad_app = click_on("Streaming App");
        assert_eq!(
            bad_app.to_action(),
            Err("a click needs the application it clicks in".to_owned())
        );
        bad_app = click_on("streaming_app");
        if let ActionDef::Click { at, .. } = &mut bad_app {
            *at = ClickAtDef::Picture {
                image: "click-1.png".to_owned(),
                window_size: SizeDef {
                    width: 100,
                    height: 100,
                },
                search: RegionDef {
                    x: 90,
                    y: 0,
                    width: 20,
                    height: 10,
                },
                press: PointDef { x: 0, y: 0 },
                tolerance: 20,
            };
        }
        assert!(
            bad_app
                .to_action()
                .is_err_and(|problem| problem.contains("inside the window"))
        );
    }

    /// Whether `click` can run for a watched application of the class
    /// `watched` that clicks in `Streaming App` of the class `target`, or
    /// with that application not saved.
    fn check_classes(
        click: &AutomationDef,
        watched: AntiCheatClass,
        target: Option<AntiCheatClass>,
    ) -> Result<(), String> {
        let mut app = app();
        app.anti_cheat = watched;
        let mut other = app.clone();
        other.name = "Streaming App".to_owned();
        other.anti_cheat = target.unwrap_or(AntiCheatClass::None);
        let both = [("example", &app), ("streaming_app", &other)];
        let apps = if target.is_some() {
            &both[..]
        } else {
            &both[..1]
        };
        click.compile(apps).map(drop)
    }

    #[test]
    fn a_click_sent_as_messages_needs_both_applications_without_anti_cheat_too() {
        let mut click = pause_music();
        let mut action = click_on("streaming_app");
        if let ActionDef::Click { delivery, .. } = &mut action {
            *delivery = ClickDeliveryDef::Message;
        }
        click.actions = vec![action];
        click.undo.clear();
        assert_eq!(
            check_classes(&click, AntiCheatClass::None, Some(AntiCheatClass::None)),
            Ok(())
        );
        for class in [
            AntiCheatClass::Unknown,
            AntiCheatClass::UserMode,
            AntiCheatClass::KernelLevel,
        ] {
            assert!(
                check_classes(&click, class, Some(AntiCheatClass::None))
                    .is_err_and(|problem| problem.starts_with("it clicks, which anti-cheat")),
                "watched {class:?}"
            );
            assert!(
                check_classes(&click, AntiCheatClass::None, Some(class))
                    .is_err_and(|problem| problem.starts_with("it clicks in Streaming App")),
                "clicked in {class:?}"
            );
        }
    }

    #[test]
    fn the_undo_s_clicks_need_both_applications_without_anti_cheat_too() {
        let mut click = pause_music();
        click.undo = vec![UndoDef::Action(click_on("streaming_app"))];
        assert_eq!(
            check_classes(&click, AntiCheatClass::None, Some(AntiCheatClass::None)),
            Ok(())
        );
        assert!(
            check_classes(&click, AntiCheatClass::UserMode, Some(AntiCheatClass::None))
                .is_err_and(|problem| problem.starts_with("it clicks, which anti-cheat"))
        );
        assert!(
            check_classes(&click, AntiCheatClass::None, Some(AntiCheatClass::UserMode))
                .is_err_and(|problem| problem.starts_with("it clicks in Streaming App"))
        );
        let mut example = app();
        example.anti_cheat = AntiCheatClass::None;
        let apps = [("example", &example), ("streaming_app", &example)];
        let compiled = click.compile(&apps).expect("runs");
        assert_eq!(
            compiled
                .targets
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
            ["streaming_app"]
        );
    }

    #[test]
    fn a_click_needs_both_applications_without_anti_cheat() {
        let mut click = pause_music();
        click.actions = vec![click_on("streaming_app")];
        click.undo.clear();
        let check = check_classes;
        assert_eq!(
            check(&click, AntiCheatClass::None, Some(AntiCheatClass::None)),
            Ok(())
        );
        assert_eq!(
            check(&click, AntiCheatClass::UserMode, Some(AntiCheatClass::None)),
            Err(
                "it clicks, which anti-cheat can treat as cheating, so it can run only once \
                 Example App's anti-cheat is set to none"
                    .to_owned()
            )
        );
        for class in [
            AntiCheatClass::Unknown,
            AntiCheatClass::UserMode,
            AntiCheatClass::KernelLevel,
        ] {
            assert_eq!(
                check(&click, AntiCheatClass::None, Some(class)),
                Err(
                    "it clicks in Streaming App, which anti-cheat can treat as cheating, so it \
                     can run only once Streaming App's anti-cheat is set to none"
                        .to_owned()
                ),
                "{class:?}"
            );
        }
        assert_eq!(
            check(&click, AntiCheatClass::None, None),
            Err(
                "the application streaming_app it clicks in is no longer saved or cannot be read"
                    .to_owned()
            )
        );
        let mut target = app();
        target.anti_cheat = AntiCheatClass::None;
        let compiled = click
            .compile(&[("example", &target), ("streaming_app", &target)])
            .expect("runs");
        assert_eq!(
            compiled
                .targets
                .iter()
                .map(|(id, _)| *id)
                .collect::<Vec<_>>(),
            ["streaming_app"],
            "the application it clicks in comes back with the rule"
        );
        click.actions.push(ActionDef::Keys {
            keys: "F9".to_owned(),
        });
        assert!(
            check(&click, AntiCheatClass::Unknown, Some(AntiCheatClass::None))
                .is_err_and(|problem| problem.starts_with("it clicks,")),
            "the first action that sends input is named"
        );
        click.actions.reverse();
        assert!(
            check(&click, AntiCheatClass::Unknown, Some(AntiCheatClass::None))
                .is_err_and(|problem| problem.starts_with("it presses keys,")),
            "the first action that sends input is named"
        );
    }

    #[test]
    fn parsed_ids_identify_the_same_rule_before_and_after_filtering() {
        let mut first = pause_music();
        first.enabled = false;
        let mut other = first.clone();
        other.enabled = true;
        let mut reserved = first.clone();
        reserved.id = "pause_music_2".to_owned();
        let mut also_named = other.clone();
        also_named.name = "Pause music 3".to_owned();
        let raw = file(vec![first, other.clone(), reserved, also_named, other]).to_json();
        let read = AutomationsFile::parse(&raw).expect("reads");
        let ids: Vec<_> = read
            .automations
            .iter()
            .map(|rule| rule.id.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "pause_music",
                "pause_music_3",
                "pause_music_2",
                "pause_music_3_2",
                "pause_music_4"
            ]
        );
        assert_eq!(
            AutomationsFile::parse(&read.to_json()).expect("reads"),
            read
        );
    }

    #[test]
    fn a_file_names_the_automation_that_breaks_a_rule() {
        let other_format = AutomationsFile {
            format: 2,
            automations: Vec::new(),
        };
        assert_eq!(other_format.check(), Err(AutomationsError::Format(2)));
        assert!(
            AutomationsError::Format(2)
                .to_string()
                .contains("reads format 1")
        );

        // A rule compiles independently of the ID the file reader assigns it.
        let mut bad_id = pause_music();
        bad_id.id = "Pause music".to_owned();
        assert_eq!(check(&bad_id), Ok(()));

        let mut unnamed = pause_music();
        unnamed.name = " ".to_owned();
        assert_eq!(problem(unnamed), "it has no name");

        let mut bad_value = pause_music();
        bad_value.when.value = "Progress".to_owned();
        assert_eq!(
            problem(bad_value),
            format!("the ID of the value it watches {ID_RULES}")
        );

        let mut slow = pause_music();
        slow.cooldown_ms = MAX_COOLDOWN_MS;
        assert_eq!(check(&slow), Ok(()));
        slow.cooldown_ms = MAX_COOLDOWN_MS + 1;
        assert_eq!(
            problem(slow),
            "the wait before it can run again is longer than a day"
        );

        for (release_ms, fits) in [(99, false), (100, true), (3000, true), (3001, false)] {
            let mut held = pause_music();
            held.release_ms = release_ms;
            if fits {
                assert_eq!(check(&held), Ok(()), "{release_ms}");
            } else {
                assert_eq!(
                    problem(held),
                    "the wait after it stops being true must be from 0.1 to 3 seconds",
                    "{release_ms}"
                );
            }
        }

        let json = AutomationsFile::parse("{\"format\":1}").expect_err("no list");
        assert!(
            json.to_string()
                .starts_with("the automations file is not valid")
        );
        let unknown = r#"{"format":1,"automations":[],"extra":true}"#;
        assert!(matches!(
            AutomationsFile::parse(unknown),
            Err(AutomationsError::Json(_))
        ));
        let mut broken_json = file(vec![pause_music()]).to_json();
        broken_json = broken_json.replace("\"cooldownMs\": 0", "\"cooldownMs\": 0, \"when2\": 1");
        assert!(AutomationsFile::parse(&broken_json).is_err());
        assert_eq!(
            AutomationsFile::parse(r#"{"format":2,"automations":[]}"#),
            Err(AutomationsError::Format(2))
        );
    }

    #[test]
    fn a_broken_automation_leaves_the_others_usable() {
        let mut broken = pause_music();
        broken.id = "broken".to_owned();
        broken.actions.clear();
        let parsed = AutomationsFile::parse(&file(vec![broken, pause_music()]).to_json())
            .expect("the file as a whole reads");
        assert_eq!(
            parsed.automations.iter().map(check).collect::<Vec<_>>(),
            [Err("add an action".to_owned()), Ok(())]
        );
    }

    #[test]
    fn the_value_must_exist_and_read_the_kind_its_target_is() {
        let example = app();
        let compiled = pause_music()
            .compile(&[("example", &example)])
            .expect("runs");
        assert_eq!(compiled.app_id, "example");
        assert_eq!(compiled.value.name, "Progress");
        assert!(
            compiled.rule.condition().holds(&BTreeMap::from([(
                SignalName::new("progress").expect("valid"),
                Value::Number(Number::new(95.0).expect("finite")),
            )])),
            "the rule reads the value by its ID"
        );

        let mut bar = pause_music();
        bar.when.value = "health".to_owned();
        assert_eq!(check(&bar), Ok(()));
        bar.when.is = Comparison::Equals;
        bar.when.target = TargetDef::Flag(false);
        assert_eq!(
            check(&bar),
            Err("Health reads a number, so compare it with a number".to_owned())
        );

        let mut shown = pause_music();
        shown.when.value = "icon_visible".to_owned();
        shown.when.is = Comparison::Equals;
        shown.when.target = TargetDef::Flag(true);
        assert_eq!(check(&shown), Ok(()));
        for target in [
            TargetDef::Number(1.0),
            TargetDef::State("Paused".to_owned()),
        ] {
            shown.when.target = target;
            assert_eq!(
                check(&shown),
                Err("Icon visible reads yes or no, so compare it with yes or no".to_owned())
            );
        }
        bar.when.target = TargetDef::State("Paused".to_owned());
        assert!(check(&bar).is_err_and(|error| error.ends_with("compare it with a number")));

        let mut status = pause_music();
        status.when.value = "status".to_owned();
        status.when.is = Comparison::Equals;
        for known in ["Paused", "Live", "none"] {
            status.when.target = TargetDef::State(known.to_owned());
            assert_eq!(check(&status), Ok(()), "{known}");
        }
        status.when.target = TargetDef::State("Dead".to_owned());
        assert_eq!(
            check(&status),
            Err("Status has no state named \"Dead\"".to_owned())
        );
        for target in [TargetDef::Number(1.0), TargetDef::Flag(true)] {
            status.when.target = target;
            assert_eq!(
                check(&status),
                Err("Status reads a state, so compare it with one of its states".to_owned())
            );
        }

        let mut gone = pause_music();
        gone.when.value = "lap".to_owned();
        assert_eq!(
            check(&gone),
            Err("Example App no longer has the value it watches".to_owned())
        );
        let mut elsewhere = pause_music();
        elsewhere.when.app = "other".to_owned();
        assert_eq!(
            check(&elsewhere),
            Err("its application other is no longer saved or cannot be read".to_owned())
        );
    }

    #[test]
    fn automations_are_found_by_the_value_they_watch() {
        let mut other = pause_music();
        other.id = "other".to_owned();
        other.when.value = "icon_visible".to_owned();
        let mut elsewhere = pause_music();
        elsewhere.id = "elsewhere".to_owned();
        elsewhere.when.app = "other".to_owned();
        let all = file(vec![pause_music(), other, elsewhere]);
        let ids: Vec<&str> = all
            .watching("example", "progress")
            .map(|automation| automation.id.as_str())
            .collect();
        assert_eq!(ids, ["pause_music"]);
        assert_eq!(all.watching("example", "lap").count(), 0);
    }
}
