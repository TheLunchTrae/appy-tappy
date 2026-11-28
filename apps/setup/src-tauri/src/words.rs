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

/// The name of a copy of what is named `name`, as Windows names a copied
/// file: `Pause music - Copy`, then `Pause music - Copy (2)` and on when
/// `taken` says a name is in use.
pub(crate) fn copy_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let first = format!("{} - Copy", name.trim());
    if !taken(&first) {
        return first;
    }
    // Only as many names can be taken as there are items, so one is free.
    (2..=u32::MAX)
        .map(|number| format!("{first} ({number})"))
        .find(|candidate| !taken(candidate))
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::{copy_name, sentence};

    #[test]
    fn a_sentence_starts_with_a_capital_and_ends_with_one_full_stop() {
        assert_eq!(sentence("add an action"), "Add an action.");
        assert_eq!(sentence("Done."), "Done.");
        assert_eq!(sentence("écran"), "Écran.");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn a_copy_is_named_as_windows_names_a_copied_file() {
        let taken = ["Pause music - Copy", "pause music - copy (2)"];
        let free = |candidate: &str| {
            !taken
                .iter()
                .any(|name| name.eq_ignore_ascii_case(candidate))
        };
        assert_eq!(
            copy_name(" Lower volume ", |_| false),
            "Lower volume - Copy"
        );
        assert_eq!(
            copy_name("Pause music", |candidate| !free(candidate)),
            "Pause music - Copy (3)"
        );
    }
}
