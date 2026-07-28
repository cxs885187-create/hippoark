use crate::registry::{ToolKind, ToolSpec};

pub(crate) const SPECS: &[ToolSpec] = &[
    ToolSpec {
        name: "hippo.consent.check_scope",
        kind: ToolKind::Read,
        requires_idempotency_key: false,
    },
    ToolSpec {
        name: "hippo.safety.check_prompt",
        kind: ToolKind::Read,
        requires_idempotency_key: false,
    },
];
