//! Module metadata and process protocol. This layer is deliberately game-neutral.

/// Stable identity of the first-party Mass Effect Legendary Edition module.
pub const MASS_EFFECT_MODULE_ID: &str = "io.github.waddon1.mass-effect";

pub mod catalogue;
pub mod host;
pub mod installer;
pub mod lifecycle;
pub mod manifest;
pub mod manager;
pub mod minecraft;
pub mod minecraft_client;
pub mod module_client;
pub mod portable;
pub mod protocol;
pub mod ui_registry;
pub mod permissions;
pub mod release;
pub mod registry;
