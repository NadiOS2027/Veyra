//! Display backend abstraction boundary.
//!
//! Supports both the nested `winit` backend and the standalone `drm`/KMS +
//! `libinput` + `libseat` backend (`Phase 3 Milestone 3.2`).

pub mod drm;
pub mod drm_util;
pub mod winit;
