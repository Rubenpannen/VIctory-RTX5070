//! `crate::texmiss` in a build without the `diagnostics` feature: the same
//! names, doing nothing. The file of the textures shown late and the read
//! of its switch (`texmiss.rs`) are then not compiled in, and the places
//! that tell it of slots (`crate::draw`, `crate::descriptor::host`, the F1
//! menu's settings file) need no gate of their own.

use crate::descriptor::View;

/// What held a slot up.
#[derive(Clone, Copy)]
pub(crate) enum Why {
    Away,
    NoMore,
    NoRoom,
    Neutral,
}

/// The most `waiting` lines of one look at the queue (none is written here).
pub(crate) const WAITING_MOST: usize = 512;

pub(crate) fn set_folder(_folder: std::path::PathBuf) {}

/// Whether lines are written: never.
#[inline]
pub(crate) fn on() -> bool {
    false
}

#[inline]
pub(crate) fn why(_slot: u32, _why: Why) {}

/// What a line says beside its event and slot.
#[derive(Default)]
#[allow(dead_code)]
pub(crate) struct Line {
    pub(crate) waited_ms: Option<u64>,
    pub(crate) noticed_ms: Option<u64>,
    pub(crate) frames: Option<u64>,
    pub(crate) looks: Option<u64>,
    pub(crate) turn: Option<u64>,
    pub(crate) mapped: Option<u64>,
    pub(crate) room: Option<bool>,
}

#[inline]
pub(crate) fn line(_event: &str, _slot: u32, _view: Option<&View>, _line: Line, _always: bool) {}

/// Whether the slots still waiting are to be written now: never.
#[inline]
pub(crate) fn waiting_due() -> bool {
    false
}

#[inline]
pub(crate) fn waiting_all(_slots: u64, _waiting: u64) {}
