use crate::registry::{ToolKind, ToolSpec};

pub(crate) const SPECS: &[ToolSpec] = &[ToolSpec {
    name: "hippo.recording.get_status",
    kind: ToolKind::Read,
    requires_idempotency_key: false,
}];
