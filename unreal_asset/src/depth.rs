//! Bound on how deeply nested values are read.
//!
//! Properties, Kismet expressions and `FProperty`s are read recursively, one
//! stack frame chain per nesting level, and the nesting comes from the file.
//! A crafted asset can nest a few bytes per level thousands of levels deep and
//! overflow the stack, which aborts the process instead of returning an error.
//! Each recursive reader holds a [`DepthGuard`] for as long as it runs.

use std::cell::Cell;

use crate::error::Error;

/// Deepest nesting read before giving up. Every one of Foxhole's ~23k assets
/// nests at most 10 levels; 32 keeps headroom while still fitting a 2 MiB
/// thread stack in a debug build, where a Kismet level takes tens of KiB.
pub const MAX_DEPTH: usize = 32;

thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// One level of nesting, released when dropped.
pub(crate) struct DepthGuard(());

impl DepthGuard {
    /// Enters one more level, failing past [`MAX_DEPTH`].
    pub(crate) fn enter() -> Result<Self, Error> {
        DEPTH.with(|depth| {
            if depth.get() >= MAX_DEPTH {
                return Err(Error::invalid_file(format!(
                    "values nested more than {MAX_DEPTH} levels deep"
                )));
            }
            depth.set(depth.get() + 1);
            Ok(DepthGuard(()))
        })
    }
}

impl Drop for DepthGuard {
    fn drop(&mut self) {
        DEPTH.with(|depth| depth.set(depth.get() - 1));
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::asset::name_map::NameMap;
    use crate::containers::chain::Chain;
    use crate::kismet::KismetExpression;
    use crate::object_version::{ObjectVersion, ObjectVersionUE5};
    use crate::reader::raw_reader::RawReader;

    /// `returns` nested `EX_Return`s around an `EX_Nothing`.
    fn read_nested_returns(returns: usize) -> Result<KismetExpression, Error> {
        let mut bytes = vec![0x04; returns];
        bytes.push(0x0B);
        let mut reader = RawReader::new(
            Chain::new(Cursor::new(bytes), None),
            ObjectVersion::UNKNOWN,
            ObjectVersionUE5::UNKNOWN,
            false,
            NameMap::new(),
        );
        KismetExpression::new(&mut reader)
    }

    #[test]
    fn reads_nesting_up_to_max_depth() {
        // Runs on a test thread (2 MiB stack by default), so this also checks
        // that MAX_DEPTH levels fit in a small stack.
        assert!(read_nested_returns(MAX_DEPTH - 1).is_ok());
    }

    #[test]
    fn fails_on_nesting_past_max_depth_instead_of_overflowing_the_stack() {
        let err = read_nested_returns(1_000_000).unwrap_err();
        assert!(err.to_string().contains("nested more than"), "{err}");
        // The guards unwound with the error: a fresh read works again.
        assert!(read_nested_returns(1).is_ok());
    }

    #[test]
    fn fails_past_max_depth_and_recovers_once_released() {
        let guards: Vec<_> = (0..MAX_DEPTH)
            .map(|_| DepthGuard::enter().unwrap())
            .collect();
        assert!(DepthGuard::enter().is_err());
        drop(guards);
        assert!(DepthGuard::enter().is_ok());
    }
}
