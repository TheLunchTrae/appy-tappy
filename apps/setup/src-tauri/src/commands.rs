//! The commands the web UI calls.
//!
//! Each one sends the owner thread work to run with the setup app's state
//! and awaits its answer, so a slow answer never freezes the window. The
//! work is a call of one of the owner's methods, so a new command needs a
//! method there, a row of `commands!` here, and a row of the table. The
//! commands take the app's handle and look the bridge up on it, rather
//! than borrowing it as an argument, because Tauri checks a borrowing async
//! command with code the lint wall refuses. Pixels go back as raw bytes
//! rather than JSON, which would be several times larger.

pub(crate) mod table;
mod upload;

pub(crate) use upload::Upload;

use std::sync::mpsc::Sender;
use std::time::Instant;

use appytappy_config::app_file::{AppFile, SizeDef, WindowDef};

use appytappy_config::anti_cheat::AntiCheatClass;
use appytappy_config::automation_file::{AutomationDef, ClickAtDef, WhenDef};
use appytappy_config::settings_file::SettingsFile;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

use crate::applications::AppSpec;
use crate::automations::AutomationSummary;
use crate::check_spec::bar::{BarDetection, BarMeasure};
use crate::check_spec::{CharactersSpec, Label, ReferenceRef, UnlearnedSample};
use crate::debug::bundle::{self, BundleSpec};
use crate::debug::outline::CaptureOutline;
use crate::debug::trace_file::TraceFile;
use crate::debug::trace_view::{RowFilter, TraceMetrics, TraceRange, TraceRows};
use crate::debug::workings::ReadingDetails;
use crate::debug::{DebugOverview, LogName};
use crate::drafts::{DraftDef, DraftShot, DraftSummary};
use crate::match_preview::{MatchRule, MatchView};
use crate::overlay::OverlayView;
use crate::owner::{
    AppSummary, AppWindows, ClickPictureView, ClickSent, ClickSpec, Desktop, EditPreview, EditSpec,
    ExportScope, ExportView, FixSpec, FoundClick, FoundView, ImportSpec, Live, Message, Owner,
    ReadingRisks, RecordSpec, ReferenceSaveSpec, ReferenceSettingsSpec, ReferenceTrial, Run,
    SaveSpec, SavedValue, SharedView, TrialSpec,
};
use crate::reading::Reading;
use crate::recording::RecordingView;
use crate::recording::character::CharacterView;
use crate::recording::looks::LookRecordingView;
use crate::selection::{SelectionSpec, SelectionView};
use crate::settings::{self, SettingsView};
use crate::window_list::{WindowFit, WindowList, WindowScore};
use appytappy_config::app_file::{ColorDef, RegionDef};

/// The UI's way to the owner thread.
#[derive(Debug)]
pub(crate) struct Bridge(pub(crate) Sender<Message>);

/// The message for a command whose answer never came.
const GONE: &str = "AppyTappy Setup is closing.";

/// Runs `work` on the owner thread, with the setup app's state, and awaits
/// what it returns. `command` is the command's name, which `setup.log`
/// records there with how long it took from being sent.
pub(crate) async fn ask<T: Send + 'static>(
    app: &AppHandle,
    command: &'static str,
    work: impl FnOnce(&mut Owner<Desktop>) -> T + Send + 'static,
) -> Result<T, String> {
    let sent = Instant::now();
    run(app, move |owner| {
        let answer = work(owner);
        owner.record_command(command, sent.elapsed(), None);
        answer
    })
    .await
}

/// [`ask`] for work that can fail, whose failure `setup.log` records.
pub(crate) async fn try_ask<T: Send + 'static>(
    app: &AppHandle,
    command: &'static str,
    work: impl FnOnce(&mut Owner<Desktop>) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let sent = Instant::now();
    run(app, move |owner| {
        let answer = work(owner);
        owner.record_command(command, sent.elapsed(), answer.as_ref().err());
        answer
    })
    .await?
}

/// Sends `work` to the owner thread and awaits its answer.
async fn run<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&mut Owner<Desktop>) -> T + Send + 'static,
) -> Result<T, String> {
    let (reply, answer) = oneshot::channel();
    app.state::<Bridge>()
        .0
        .send(Message::Run(Run::new(reply, work)))
        .map_err(|_closed| GONE.to_owned())?;
    answer.await.map_err(|_dropped| GONE.to_owned())
}

/// Pixels for the UI, or no bytes at all when there are none yet.
fn pixels(bytes: Option<Vec<u8>>) -> Response {
    Response::new(bytes.unwrap_or_default())
}

/// Defines a command for each row: `ask`, or `try` for work that can fail,
/// then the command as the page calls it, and what the owner does for it.
macro_rules! commands {
    ($($(#[doc = $doc:literal])* $kind:ident $name:ident($($arg:ident: $ty:ty),*) -> $answer:ty = |$owner:ident| $work:expr;)*) => {
        $(
            $(#[doc = $doc])*
            #[tauri::command]
            pub(crate) async fn $name(app: AppHandle, $($arg: $ty),*) -> Result<$answer, String> {
                commands!(@$kind)(&app, stringify!($name), move |$owner| $work).await
            }
        )*
    };
    (@ask) => { ask };
    (@try) => { try_ask };
}

commands! {
    /// The windows the user can pick, with the anti-cheat products running now.
    try list_windows() -> WindowList = |owner| owner.window_list();
    try pick_window(window: u64, continues: Option<u64>) -> u64 = |owner| match continues {
        Some(earlier) => owner.pick_again(window, earlier),
        None => owner.pick(window),
    };
    ask capture_ended() -> bool = |owner| owner.capture_ended();
    try preview(max_width: u32) -> Response = |owner| owner.preview(max_width).map(pixels);
    ask stop_capture(capture: u64) -> () = |owner| owner.stop_capture(capture);
    try take_screenshot() -> usize = |owner| owner.screenshot();
    ask screenshot(index: usize, max_width: u32) -> Response =
        |owner| pixels(owner.screenshot_pixels(index, max_width));
    try remove_screenshots(indexes: Vec<usize>) -> () = |owner| owner.remove_screenshots(&indexes);
    try select(screenshot: usize, selection: SelectionSpec) -> Option<SelectionView> =
        |owner| owner.select(screenshot, &selection);
    try detect_bar(region: RegionDef, screenshot: usize) -> BarDetection =
        |owner| owner.detect_bar(region, screenshot);
    try measure_bar(
        region: RegionDef, screenshot: usize, filled: ColorDef, empty: ColorDef
    ) -> BarMeasure = |owner| owner.measure_bar(region, screenshot, filled, empty);
    try match_pixels(screenshot: usize, area: RegionDef, rule: MatchRule) -> MatchView =
        |owner| owner.match_pixels(screenshot, area, rule);
    try set_check(trial: TrialSpec) -> () = |owner| owner.set_check(&trial);
    try set_characters(trial: ReferenceTrial) -> () = |owner| owner.set_characters(&trial);
    try read_value() -> Option<Reading> = |owner| owner.reading();
    try explain_reading() -> Option<ReadingDetails> = |owner| owner.explain_reading();
    try capture_outline(application: String, width: u32, height: u32) -> CaptureOutline =
        |owner| owner.capture_outline(&application, width, height);
    try watch_value(application: String, value: String) -> u64 =
        |owner| owner.watch(&application, &value);
    try watched_reading(watch: u64, when: Option<WhenDef>) -> Live =
        |owner| owner.watched_reading(watch, when.as_ref());
    try explain_watched(watch: u64) -> Option<ReadingDetails> =
        |owner| owner.explain_watched(watch);
    ask stop_watching(watch: u64) -> () = |owner| owner.stop_watching(watch);
    try match_windows(window: WindowDef) -> Vec<WindowFit> = |owner| owner.match_windows(&window);
    try window_scores(window: WindowDef) -> Vec<WindowScore> = |owner| owner.window_scores(&window);
    try read_window(window: WindowDef) -> Option<u64> = |owner| owner.read_window(&window);
    try add_click_picture(
        screenshot: usize, region: RegionDef, selection: Option<SelectionSpec>
    ) -> ClickPictureView = |owner| owner.add_click_picture(screenshot, region, selection.as_ref());
    try forget_unsaved_click_pictures() -> () = |owner| owner.forget_unsaved_click_pictures();
    try click_picture(image: String, max_width: u32) -> Response =
        |owner| owner.click_picture_pixels(&image, max_width).map(Response::new);
    try find_click(at: ClickAtDef) -> FoundClick = |owner| owner.find_click(&at);
    try click_now(click: ClickSpec) -> ClickSent = |owner| owner.click_now(&click);
    try list_apps() -> Vec<AppSummary> = |owner| owner.apps();
    try app_file(application: String) -> Option<AppFile> =
        |owner| owner.stores()?.file(&application);
    try list_app_windows() -> AppWindows = |owner| owner.app_windows();
    try save_app(existing: Option<String>, spec: AppSpec) -> String =
        |owner| owner.save_app(existing.as_deref(), spec);
    try remove_app(application: String) -> Option<String> = |owner| owner.remove_app(&application);
    try export_shared(scope: ExportScope) -> Response =
        |owner| owner.export_shared(&scope).map(Response::new);
    try preview_export(scope: ExportScope) -> ExportView = |owner| owner.preview_export(&scope);
    try read_shared(upload: Upload<String>) -> SharedView =
        |owner| owner.read_shared(&upload.bytes, &upload.about);
    try import_shared(upload: Upload<ImportSpec>) -> Vec<String> =
        |owner| owner.import_shared(&upload.bytes, upload.about);
    try save_value(spec: SaveSpec) -> SavedValue = |owner| owner.save(&spec);
    try try_edit(spec: EditSpec) -> EditPreview = |owner| owner.try_edit(&spec);
    try edit_value(spec: EditSpec, drop_fixes: Vec<SizeDef>) -> SavedValue =
        |owner| owner.edit_value(&spec, &drop_fixes);
    ask window_size() -> Option<SizeDef> = |owner| owner.window_size();
    try place_value(
        application: String, value: String, width: u32, height: u32
    ) -> Option<RegionDef> = |owner| owner.place_value(&application, &value, SizeDef { width, height });
    /// Saves a fix of a saved value at the size of the screenshot `spec` names,
    /// replacing its fix at that size.
    try save_fix(spec: FixSpec) -> SavedValue = |owner| owner.save_fix(&spec);
    try remove_fix(application: String, value: String, width: u32, height: u32) -> () =
        |owner| owner.remove_fix(&application, &value, SizeDef { width, height });
    try save_reference(spec: ReferenceSaveSpec) -> ReferenceRef =
        |owner| owner.save_reference(&spec);
    try save_reference_settings(spec: ReferenceSettingsSpec) -> ReferenceRef =
        |owner| owner.save_reference_settings(&spec);
    try unlearned_samples(reference: ReferenceRef, dropped: Vec<String>) -> Vec<UnlearnedSample> =
        |owner| owner.unlearned_samples(&reference, &dropped);
    ask sample_picture(reference: ReferenceRef, image: String, max_width: u32) -> Response =
        |owner| pixels(owner.sample_pixels(&reference, &image, max_width));
    try delete_reference(application: String, reference: String) -> () =
        |owner| owner.delete_reference(&application, &reference);
    try duplicate_value(application: String, value: String) -> SavedValue =
        |owner| owner.duplicate(&application, &value);
    try delete_value(application: String, value: String) -> () =
        |owner| owner.delete(&application, &value);
    try mark_checked(application: String) -> () = |owner| owner.mark_checked(&application);
    try set_anti_cheat(application: String, anti_cheat: AntiCheatClass) -> () =
        |owner| owner.set_anti_cheat(&application, anti_cheat);
    ask runtime_runs() -> Option<bool> = |owner| owner.runtime_runs();
    /// The saved automations, with what stops each one from running.
    try list_automations() -> Vec<AutomationSummary> = |owner| owner.list_automations();
    try save_automation(existing: Option<String>, automation: AutomationDef) -> String =
        |owner| owner.save_automation(existing.as_deref(), automation);
    try set_automation_enabled(id: String, enabled: bool) -> () =
        |owner| owner.set_automation_enabled(&id, enabled);
    try duplicate_automation(id: String) -> String = |owner| owner.duplicate_automation(&id);
    try delete_automation(id: String) -> () = |owner| owner.delete_automation(&id);
    try run_automation_once(id: String) -> () = |owner| owner.run_automation_once(&id);
    try sync_overlays() -> () = |owner| owner.sync_overlay_windows();
    try set_overlay(application: String, enabled: bool) -> Option<String> =
        |owner| owner.set_overlay(&application, enabled);
    try overlay_state(application: String) -> OverlayView =
        |owner| owner.overlay_state(&application);
    try start_recording(spec: RecordSpec, more: bool) -> u64 =
        |owner| owner.start_recording(spec, more);
    ask stop_recording(recording: u64) -> () = |owner| owner.stop_recording(recording);
    ask discard_recording() -> () = |owner| owner.discard_recording();
    ask recording_state() -> Option<RecordingView> = |owner| owner.recording_state();
    try start_look_recording(region: RegionDef, tolerance: u8, screenshot: usize) -> u64 =
        |owner| owner.start_look_recording(region, tolerance, screenshot);
    ask look_recording_state() -> Option<LookRecordingView> = |owner| owner.look_recording_state();
    ask recorded_reading(recording: u64, index: usize, max_width: u32) -> Response =
        |owner| pixels(owner.recorded_pixels(recording, index, max_width));
    try review_problems(spec: CharactersSpec) -> Vec<Option<String>> =
        |owner| owner.review_problems(&spec);
    try reading_risks(spec: CharactersSpec) -> Option<ReadingRisks> =
        |owner| owner.reading_risks(&spec);
    try saved_reading_risks(reference: ReferenceRef) -> ReadingRisks =
        |owner| owner.saved_reading_risks(&reference);
    try find_like(
        screenshot: usize, region: RegionDef, added: Vec<RegionDef>, passed: Vec<RegionDef>
    ) -> FoundView = |owner| owner.find_like(screenshot, region, &added, &passed);
    ask found_state() -> Option<FoundView> = |owner| owner.found_state();
    ask found_picture(search: u64, index: usize, max_width: u32) -> Response =
        |owner| pixels(owner.found_pixels(search, index, max_width));
    ask forget_found() -> () = |owner| owner.forget_found();
    ask box_characters(screenshot: usize, region: RegionDef) -> Vec<CharacterView> =
        |owner| owner.box_characters(screenshot, region);
    try found_problems(spec: CharactersSpec, found: Vec<Label>) -> Vec<Option<String>> =
        |owner| owner.found_problems(&spec, &found);
    /// The saved settings, or the defaults and why the file cannot be read.
    /// `setup.log` starts or stops as they say.
    ask load_settings() -> SettingsView = |owner| owner.settings();
    /// Saves every setting, or says what to fix. `setup.log` starts or stops
    /// as the saved settings say.
    try save_settings(settings: SettingsFile) -> () = |owner| owner.save_settings(&settings);
    try trace_folder() -> String = |owner| owner.trace_folder();
    try open_trace_folder() -> () = |owner| owner.open_trace_folder();
    /// Whether the runtime starts when the user signs in to Windows. It reads
    /// no state of the owner's, and runs on its thread like every command, so
    /// a read and a change reach the registry in the order the user made them.
    try starts_with_windows() -> bool = |_owner| settings::starts_with_windows();
    try set_starts_with_windows(on: bool) -> () = |_owner| settings::set_starts_with_windows(on);
    try debug_overview() -> DebugOverview = |owner| owner.debug_overview();
    try trace_files() -> Vec<TraceFile> = |owner| owner.trace_files();
    try trace_metrics(file: String, range: TraceRange) -> TraceMetrics =
        |owner| owner.trace_metrics(&file, range);
    try trace_rows(file: String, filter: RowFilter) -> TraceRows =
        |owner| owner.trace_rows(&file, &filter);
    ask close_trace() -> () = |owner| owner.close_trace();
    try read_log(log: LogName) -> String = |owner| owner.read_log(log);
    try open_logs_folder() -> () = |owner| owner.open_logs_folder();
    try list_drafts() -> Vec<DraftSummary> = |owner| owner.list_drafts();
    try save_draft(id: Option<String>, draft: DraftDef, screenshots: bool) -> String =
        |owner| owner.save_draft(id.as_deref(), &draft, screenshots);
    try restore_draft_screenshots(id: String) -> Vec<DraftShot> =
        |owner| owner.restore_draft_screenshots(&id);
    try delete_draft(id: String) -> () = |owner| owner.delete_draft(&id);
}

#[tauri::command]
pub(crate) async fn live_values(
    app: AppHandle,
    applications: Vec<String>,
) -> Result<Vec<(String, Result<OverlayView, String>)>, String> {
    let sent = Instant::now();
    run(&app, move |owner| {
        let views = owner.live_values(applications);
        let took = sent.elapsed();
        let mut errors = views
            .iter()
            .filter_map(|(_, view)| view.as_ref().err())
            .peekable();
        if errors.peek().is_none() {
            owner.record_command("live_values", took, None);
        }
        for error in errors {
            owner.record_command("live_values", took, Some(error));
        }
        views
    })
    .await
}

/// The debug bundle, as the bytes of a zip file. The owner thread names the
/// files, a blocking task packs them, and `setup.log` then records the whole
/// time and any failure on the owner thread.
#[tauri::command]
pub(crate) async fn debug_bundle(app: AppHandle, contents: BundleSpec) -> Result<Response, String> {
    let sent = Instant::now();
    let made = match run(&app, |owner| owner.stores().cloned()).await? {
        Ok(stores) => tauri::async_runtime::spawn_blocking(move || bundle::make(&stores, contents))
            .await
            .unwrap_or_else(|error| {
                Err(format!("AppyTappy cannot make the debug bundle: {error}."))
            }),
        Err(problem) => Err(problem),
    };
    let took = sent.elapsed();
    let failure = made.as_ref().err().cloned();
    run(&app, move |owner| {
        owner.record_command("debug_bundle", took, failure.as_ref());
    })
    .await?;
    made.map(Response::new)
}
