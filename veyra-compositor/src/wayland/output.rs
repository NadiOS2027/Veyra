//! `wl_output` protocol handler.

use smithay::{delegate_output, wayland::output::OutputHandler};

use crate::state::VeyraState;

impl OutputHandler for VeyraState {}

delegate_output!(VeyraState);
