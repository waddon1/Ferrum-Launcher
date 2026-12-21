//! Shared Minecraft FME implementation used by the module process and CLI.
//!
//! Keep these modules free of module-host state so both executable front ends
//! compile against the same implementation and tests exercise identical code.

pub mod fme;
pub mod fme_archive;
pub mod fme_resolver;
pub mod mrpack;
pub mod packwiz;

pub mod packwiz_fme;
