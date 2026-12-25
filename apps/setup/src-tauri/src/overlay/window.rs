//! The picture-in-picture panels: plain always-on-top windows of the setup
//! app's own, one for each application whose panel is on.
//!
//! Each is a small panel the user moves and resizes, which stays on top and
//! remembers its place. It never draws over the application's window, and
//! never hooks, injects into or opens anything in the application's
//! process.

use std::collections::BTreeSet;

use appytappy_config::app_file::PanelDef;
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

use crate::commands::Bridge;
use crate::overlay::OverlayWindow;
use crate::owner::{Message, Run};

/// The label of the setup app's main window.
const MAIN: &str = "main";

/// The start of a picture-in-picture panel's label, before the
/// application's ID.
pub(crate) const PANEL_PREFIX: &str = "panel-";

/// A new panel's size in logical pixels, before the user resizes it.
const PANEL_SIZE: (f64, f64) = (260.0, 200.0);

/// The smallest a panel gets, in logical pixels.
const PANEL_MIN: (f64, f64) = (160.0, 90.0);

/// How much of a saved panel, in physical pixels each way, has to lie in a
/// monitor's work area for it to open there: enough to grab its title bar.
const PANEL_REACH: i64 = 48;

/// A rectangle in physical screen pixels, such as a monitor's work area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Area {
    /// The left edge.
    pub(crate) x: i32,
    /// The top edge.
    pub(crate) y: i32,
    /// The width.
    pub(crate) width: u32,
    /// The height.
    pub(crate) height: u32,
}

/// The label of `app`'s panel. Application IDs hold only lowercase
/// letters, digits, dashes and underscores, which labels allow.
pub(crate) fn label(app: &str) -> String {
    format!("{PANEL_PREFIX}{app}")
}

/// The title of `overlay`'s panel.
fn title(overlay: &OverlayWindow) -> String {
    format!("{} values", overlay.name)
}

/// The application ID of a panel's `label`, or `None` for another window.
pub(crate) fn parse_label(label: &str) -> Option<&str> {
    label
        .strip_prefix(PANEL_PREFIX)
        .filter(|app| !app.is_empty())
}

/// The labels in `open` of panels that nothing in `wanted` wants, such as
/// one that was turned off.
pub(crate) fn unwanted<'a>(
    open: impl IntoIterator<Item = &'a str>,
    wanted: &[OverlayWindow],
) -> Vec<&'a str> {
    let labels: BTreeSet<String> = wanted.iter().map(|overlay| label(&overlay.app)).collect();
    open.into_iter()
        .filter(|open| parse_label(open).is_some() && !labels.contains(*open))
        .collect()
}

/// Opens a panel for each one in `wanted` that has none, names the others
/// after their applications, and closes the panels nothing wants any more.
/// One window that fails does not stop the others.
///
/// It needs a running app, so no unit test can reach it; the choice of
/// windows to close is [`unwanted`]'s.
///
/// # Errors
///
/// Returns Tauri's error for each window that could not be opened, renamed
/// or closed, one sentence each.
#[mutants::skip]
pub(crate) fn sync<R: Runtime>(
    handle: &AppHandle<R>,
    wanted: &[OverlayWindow],
) -> Result<(), String> {
    let mut errors = Vec::new();
    let windows = handle.webview_windows();
    for label in unwanted(windows.keys().map(String::as_str), wanted) {
        if let Some(Err(error)) = windows.get(label).map(WebviewWindow::destroy) {
            let app = parse_label(label).unwrap_or(label);
            errors.push(format!("The panel of {app} could not close: {error}."));
        }
    }
    // Without the monitors, a panel opens where it was left.
    let areas: Vec<Area> = handle
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let area = monitor.work_area();
            Area {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width,
                height: area.size.height,
            }
        })
        .collect();
    for overlay in wanted {
        let label = label(&overlay.app);
        let shown = match handle.get_webview_window(&label) {
            Some(window) => window
                .set_title(&title(overlay))
                .map_err(|error| ("be renamed", error)),
            None => open(handle, &label, overlay, &areas).map_err(|error| ("open", error)),
        };
        if let Err((what, error)) = shown {
            errors.push(format!(
                "{}'s panel could not {what}: {error}.",
                overlay.name
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" "))
    }
}

/// Opens `overlay`'s panel, labeled `label`. It needs a running app, so no
/// unit test can reach it.
///
/// It is built so that showing it leaves the focus where it is: the window
/// library activates a window that it shows, or that it changes once it
/// shows, unless it was built without the focus and shown with it. It is
/// shown as it is built, off the screen when it has a place to go back to,
/// since moving it there afterwards keeps the focus too.
#[mutants::skip]
fn open<R: Runtime>(
    handle: &AppHandle<R>,
    label: &str,
    overlay: &OverlayWindow,
    areas: &[Area],
) -> tauri::Result<()> {
    // Where a panel opens, in logical pixels each way, before it goes back to
    // its saved place: off every screen, where Windows also puts minimized
    // windows.
    const PANEL_OFF_SCREEN: f64 = -32_000.0;
    let panel = opens_at(overlay.panel, areas);
    let builder = WebviewWindowBuilder::new(handle, label, WebviewUrl::App("index.html".into()))
        .title(title(overlay))
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .inner_size(PANEL_SIZE.0, PANEL_SIZE.1)
        .min_inner_size(PANEL_MIN.0, PANEL_MIN.1)
        .minimizable(false)
        .maximizable(false)
        .closable(false)
        .visible(true);
    let window = match panel {
        Some(_) => builder.position(PANEL_OFF_SCREEN, PANEL_OFF_SCREEN),
        None => builder.center(),
    }
    .build()?;
    let Some(panel) = panel else {
        return Ok(());
    };
    // A panel left off the screen could not be reached, so it goes, and the
    // next sync tries again.
    match window
        .set_position(PhysicalPosition::new(panel.x, panel.y))
        .and_then(|()| window.set_size(PhysicalSize::new(panel.width, panel.height)))
    {
        Ok(()) => Ok(()),
        Err(error) => window.destroy().and(Err(error)),
    }
}

/// Where a panel saved at `saved` opens: there when it is in reach on the
/// monitors' work `areas`, or when the monitors could not be listed, since a
/// panel moved to the middle would then save over the user's place;
/// otherwise `None`, the middle of the screen.
pub(crate) fn opens_at(saved: Option<PanelDef>, areas: &[Area]) -> Option<PanelDef> {
    saved.filter(|panel| areas.is_empty() || in_reach(*panel, areas))
}

/// Whether enough of `panel` lies in one of the monitors' work `areas` for
/// the user to grab it, so a panel left on a monitor that was unplugged, or
/// under the taskbar, opens where the user can reach it.
pub(crate) fn in_reach(panel: PanelDef, areas: &[Area]) -> bool {
    let overlap = |start: i32, length: u32, area_start: i32, area_length: u32| {
        let end = i64::from(start).saturating_add(i64::from(length));
        let area_end = i64::from(area_start).saturating_add(i64::from(area_length));
        end.min(area_end)
            .saturating_sub(i64::from(start).max(i64::from(area_start)))
    };
    areas.iter().any(|area| {
        overlap(panel.x, panel.width, area.x, area.width) >= PANEL_REACH
            && overlap(panel.y, panel.height, area.y, area.height) >= PANEL_REACH
    })
}

/// Shows the main window in front of the others, restored if it was
/// minimized, as when the user starts the setup app while it runs.
#[mutants::skip]
pub(crate) fn bring_forward<R: Runtime>(handle: &AppHandle<R>) {
    if let Some(window) = handle.get_webview_window(MAIN) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a window that cannot come forward stays where it was, as before the user tried"
        )]
        let _ = window
            .unminimize()
            .and_then(|()| window.show())
            .and_then(|()| window.set_focus());
    }
}

/// Reacts to a window's `event`: a moved or resized panel's place is kept,
/// a closed panel stops its capture, and closing the main window closes the
/// panels and ends the app.
#[mutants::skip]
pub(crate) fn on_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let label = window.label();
    let bridge = window.state::<Bridge>();
    match event {
        WindowEvent::Destroyed if label == MAIN => window.app_handle().exit(0),
        WindowEvent::Destroyed => {
            if let Some(app) = parse_label(label) {
                let app = app.to_owned();
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "a failed send means the owner stopped, and its captures with it"
                )]
                let _ = bridge.0.send(Message::Run(Run::unanswered(move |owner| {
                    owner.close_overlay(&app);
                })));
            }
        },
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            let Some(app) = parse_label(label) else {
                return;
            };
            let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) else {
                return;
            };
            let app = app.to_owned();
            let panel = PanelDef {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
            };
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a failed send means the owner stopped; the panel opens where it was saved"
            )]
            let _ = bridge.0.send(Message::Run(Run::unanswered(move |owner| {
                owner.panel_placed(&app, panel);
            })));
        },
        _ => {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_name_the_application_and_nothing_else_parses() {
        assert_eq!(label("example-2"), "panel-example-2");
        assert_eq!(parse_label(&label("example-2")), Some("example-2"));
        for other in ["main", "panel-", "overlay-example", "panels"] {
            assert_eq!(parse_label(other), None, "{other}");
        }
    }

    #[test]
    fn only_panels_nothing_wants_are_closed() {
        let wanted = [OverlayWindow {
            app: "example".to_owned(),
            name: "Example App".to_owned(),
            panel: None,
        }];
        assert_eq!(title(&wanted[0]), "Example App values");
        let open = ["main", "panel-example", "panel-other", "panel-"];
        assert_eq!(unwanted(open, &wanted), ["panel-other"]);
        assert_eq!(unwanted(open, &[]), ["panel-example", "panel-other"]);
    }

    #[test]
    fn a_panel_opens_where_it_was_only_while_the_user_can_reach_it() {
        let area = |x, y| Area {
            x,
            y,
            width: 1920,
            height: 1040,
        };
        let areas = [area(0, 0), area(-1920, 0)];
        let panel = |x, y| PanelDef {
            x,
            y,
            width: 260,
            height: 200,
        };
        assert!(in_reach(panel(100, 100), &areas));
        assert!(in_reach(panel(-1800, 800), &areas));
        // Just enough of it on the right monitor's left edge, and just too
        // little.
        assert!(in_reach(panel(-212, 0), &areas[..1]));
        assert!(!in_reach(panel(-213, 0), &areas[..1]));
        assert!(in_reach(panel(1872, 0), &areas));
        assert!(!in_reach(panel(1873, 0), &areas));
        // Under the taskbar, below the work area.
        assert!(in_reach(panel(0, 992), &areas));
        assert!(!in_reach(panel(0, 993), &areas));
        assert!(!in_reach(panel(0, -153), &areas));
        assert!(!in_reach(panel(100, 100), &[]));
        // A panel opens where it was left unless that is out of reach, and
        // monitors that could not be listed leave it there.
        assert_eq!(
            opens_at(Some(panel(100, 100)), &areas),
            Some(panel(100, 100))
        );
        assert_eq!(opens_at(Some(panel(5000, 0)), &areas), None);
        assert_eq!(opens_at(Some(panel(5000, 0)), &[]), Some(panel(5000, 0)));
        assert_eq!(opens_at(None, &[]), None);
    }
}
