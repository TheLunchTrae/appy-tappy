//! The anti-cheat policy: protection classes, the input they allow, and the
//! anti-cheat programs the code recognizes.

use serde::{Deserialize, Serialize};

/// How an app protects itself from other programs.
///
/// Only [`AntiCheatClass::None`] permits input-injection actions: see
/// [`allows_input`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum AntiCheatClass {
    /// The app has no anti-cheat.
    None,
    /// An anti-cheat runs inside the app or beside it in user mode.
    UserMode,
    /// An anti-cheat runs a kernel driver.
    KernelLevel,
    /// Nobody has established the class yet; treated as protected.
    Unknown,
}

/// Whether the policy lets AppyTappy send input, such as a key press, for an
/// app of `class`.
///
/// Only [`AntiCheatClass::None`] allows it, because anti-cheat can see input
/// that a program sends and treat it as cheating.
#[must_use]
pub const fn allows_input(class: AntiCheatClass) -> bool {
    matches!(class, AntiCheatClass::None)
}

/// Executable names of anti-cheat services and clients, with the product.
///
/// The list is not exhaustive. A match proves an anti-cheat is present; no
/// match proves nothing, so an unlisted app stays [`AntiCheatClass::Unknown`]
/// until the user says otherwise.
const KNOWN_ANTI_CHEAT: [(&str, &str); 12] = [
    ("easyanticheat.exe", "Easy Anti-Cheat"),
    ("easyanticheat_eos.exe", "Easy Anti-Cheat"),
    ("beservice.exe", "BattlEye"),
    ("beservice_x64.exe", "BattlEye"),
    ("vgc.exe", "Riot Vanguard"),
    ("vgtray.exe", "Riot Vanguard"),
    ("eaanticheat.gameservice.exe", "EA Javelin"),
    ("eaanticheat.gameservicelauncher.exe", "EA Javelin"),
    ("gamemon.exe", "nProtect GameGuard"),
    ("gamemon64.exe", "nProtect GameGuard"),
    ("pnkbstra.exe", "PunkBuster"),
    ("pnkbstrb.exe", "PunkBuster"),
];

/// The anti-cheat product, such as `BattlEye`, whose service or client has
/// this executable name, ignoring ASCII case.
#[must_use]
pub fn known_anti_cheat(executable: &str) -> Option<&'static str> {
    KNOWN_ANTI_CHEAT
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(executable))
        .map(|&(_, product)| product)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_class_none_allows_input() {
        assert!(allows_input(AntiCheatClass::None));
        for class in [
            AntiCheatClass::UserMode,
            AntiCheatClass::KernelLevel,
            AntiCheatClass::Unknown,
        ] {
            assert!(!allows_input(class), "{class:?}");
        }
    }

    #[test]
    fn identifies_anti_cheat_executables_ignoring_case() {
        assert_eq!(known_anti_cheat("BEService.exe"), Some("BattlEye"));
        assert_eq!(known_anti_cheat("Example.exe"), None);
    }
}
