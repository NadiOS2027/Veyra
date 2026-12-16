//! `zwp_linux_dmabuf_v1` protocol handler for hardware-accelerated Wayland clients.

use smithay::{
    backend::allocator::dmabuf::Dmabuf,
    delegate_dmabuf,
    wayland::dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
};

use crate::state::VeyraState;

impl DmabufHandler for VeyraState {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: Dmabuf,
        notifier: ImportNotifier,
    ) {
        if self.dmabuf_global.is_some() {
            self.pending_dmabuf_imports.push((dmabuf, notifier));
        } else {
            notifier.failed();
        }
    }
}

delegate_dmabuf!(VeyraState);
