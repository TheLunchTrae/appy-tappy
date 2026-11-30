//! Words every message for the user shares.

/// `text` as a sentence: a capital letter first and a full stop last, which
/// text that ends with one keeps. Empty text stays empty.
pub(crate) fn sentence(text: &str) -> String {
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    let mut sentence: String = first.to_uppercase().chain(characters).collect();
    if !sentence.ends_with('.') {
        sentence.push('.');
    }
    sentence
}

/// `name`, or `name` with ` 2`, ` 3` and so on, whichever comes first that
/// none of `taken` is, with spaces at either end trimmed and the capitals of
/// ASCII letters ignored, as
/// [`AppFile::check`](appytappy_config::app_file::AppFile::check) tells
/// names apart.
pub(crate) fn free_name(taken: &[&str], name: &str) -> String {
    let name = name.trim();
    let is_taken = |candidate: &str| {
        taken
            .iter()
            .any(|other| other.trim().eq_ignore_ascii_case(candidate))
    };
    if !is_taken(name) {
        return name.to_owned();
    }
    // `taken` is finite, so one of its length plus one numbers is free.
    (2_usize..=taken.len().saturating_add(2))
        .map(|number| format!("{name} {number}"))
        .find(|candidate| !is_taken(candidate))
        .unwrap_or_else(|| name.to_owned())
}

/// The name of a copy of what is named `name`, as Windows names a copied
/// file: `Pause music - Copy`, then `Pause music - Copy (2)` and on, the
/// first that none of `names` has. Names compare as the pages compare them:
/// without spaces at either end, ignoring the capitals of ASCII letters.
pub(crate) fn copy_name(name: &str, names: &[&str]) -> String {
    let taken = |candidate: &str| {
        names
            .iter()
            .any(|each| each.trim().eq_ignore_ascii_case(candidate))
    };
    let first = format!("{} - Copy", name.trim());
    if !taken(&first) {
        return first;
    }
    // One more number is tried than there are names, so one is free.
    let last = names.len().saturating_add(2);
    (2..=last)
        .map(|number| format!("{first} ({number})"))
        .find(|candidate| !taken(candidate))
        .unwrap_or(first)
}

/// Where a new copy of the item at `original` in a list named `names` goes:
/// after the original and the copies of it that follow it, so copies list
/// in the order they were made.
pub(crate) fn after_copies(names: &[&str], original: usize) -> usize {
    let Some(name) = names.get(original) else {
        return names.len();
    };
    let copy = format!("{} - copy", name.trim()).to_ascii_lowercase();
    let following = names
        .iter()
        .skip(original.saturating_add(1))
        .take_while(|each| each.trim().to_ascii_lowercase().starts_with(&copy))
        .count();
    original.saturating_add(1).saturating_add(following)
}

#[cfg(test)]
mod tests {
    use super::{after_copies, copy_name, free_name, sentence};

    #[test]
    fn a_sentence_starts_with_a_capital_and_ends_with_one_full_stop() {
        assert_eq!(sentence("add an action"), "Add an action.");
        assert_eq!(sentence("Done."), "Done.");
        assert_eq!(sentence("écran"), "Écran.");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn a_copy_is_named_as_windows_names_a_copied_file() {
        let names = [
            "Pause music",
            "Pause music - Copy",
            " pause music - copy (2)",
        ];
        assert_eq!(copy_name(" Lower volume ", &names), "Lower volume - Copy");
        assert_eq!(copy_name("Pause music", &names), "Pause music - Copy (3)");
    }

    #[test]
    fn a_copy_goes_after_the_copies_that_follow_its_original() {
        let names = [
            "Pause music",
            "Pause music - Copy",
            "pause music - copy (2)",
            "Lower volume",
            "Pause music - Copy (3)",
        ];
        assert_eq!(after_copies(&names, 0), 3);
        assert_eq!(after_copies(&names, 3), 4);
        assert_eq!(after_copies(&names, 4), 5);
    }
    #[test]
    fn a_free_name_takes_the_first_number_no_other_has() {
        assert_eq!(free_name(&[], " Score "), "Score");
        assert_eq!(free_name(&["score ", "Score 2"], "Score"), "Score 3");
    }
}
