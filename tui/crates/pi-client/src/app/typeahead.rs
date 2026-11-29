//! The input mode the whole app shares, like Neovim's: `Insert` means typed
//! keys land in the chat input, `Normal` covers the rest (something else has
//! the keyboard, or the input is not on screen).
//!
//! Carried from `maki-lua/src/api/keymap.rs` at maki `cdef2f59` (MIT,
//! (c) Tony Solomonik), where a plugin could switch it. The plugin keymap, the
//! bindings and the hold that kept keys typed behind a handler all went with
//! the plugin seam; the mode is the app's own again.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InputMode {
    Normal,
    Insert,
}
