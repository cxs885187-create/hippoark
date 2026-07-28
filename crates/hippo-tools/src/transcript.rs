use crate::registry::{ToolKind, ToolSpec};

pub(crate) const SPECS: &[ToolSpec] = &[ToolSpec {
    name: "hippo.transcript.get_approved_turn",
    kind: ToolKind::Read,
    requires_idempotency_key: false,
}];
