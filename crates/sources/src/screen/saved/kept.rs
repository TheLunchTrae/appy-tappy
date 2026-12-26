//! What one load made, kept for the next one.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// What a load made, each under the digest of all it was made from.
///
/// It holds what the load before and this one used and nothing older, so
/// it does not grow however many loads follow each other.
#[derive(Debug)]
pub(super) struct Kept<T> {
    /// From the load before, less what this load took from it.
    pub(super) before: BTreeMap<u64, T>,
    /// What this load used.
    pub(super) now: BTreeMap<u64, T>,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            before: BTreeMap::new(),
            now: BTreeMap::new(),
        }
    }
}

impl<T: Clone> Kept<T> {
    /// What is kept under `digest`, or what `make` makes, which is kept
    /// from now on unless it is an error.
    pub(super) fn get_or_make<E>(
        &mut self,
        digest: u64,
        make: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        match self.now.entry(digest) {
            Entry::Occupied(known) => Ok(known.get().clone()),
            Entry::Vacant(unknown) => {
                let known = self.before.remove(&digest).map_or_else(make, Ok)?;
                Ok(unknown.insert(known).clone())
            },
        }
    }

    /// What this load used, for the next one.
    pub(super) fn for_the_next_load(self) -> Self {
        Self {
            before: self.now,
            now: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Takes `digests` in one load, returns those it had to make, and moves
    /// on to the next load.
    fn load(kept: &mut Kept<u64>, digests: &[u64]) -> Vec<u64> {
        let mut made = Vec::new();
        for &digest in digests {
            let got = kept.get_or_make(digest, || {
                made.push(digest);
                Ok::<_, ()>(digest)
            });
            assert_eq!(got, Ok(digest));
        }
        *kept = std::mem::take(kept).for_the_next_load();
        made
    }

    #[test]
    fn only_what_the_load_before_did_not_use_is_made() {
        let mut kept = Kept::default();
        assert_eq!(load(&mut kept, &[1, 2, 1]), [1, 2]);
        assert_eq!(load(&mut kept, &[2, 3]), [3]);
        assert_eq!(load(&mut kept, &[2, 3, 1]), [1], "1 was dropped");
        assert_eq!(load(&mut kept, &[1, 2, 3]), Vec::<u64>::new());
        assert_eq!((kept.before.len(), kept.now.len()), (3, 0));
    }

    #[test]
    fn what_could_not_be_made_is_made_again() {
        let mut kept = Kept::default();
        assert_eq!(
            kept.get_or_make(1, || Err::<u64, _>("broken")),
            Err("broken")
        );
        assert_eq!(kept.get_or_make(1, || Ok::<_, &str>(5)), Ok(5));
    }
}
