use crate::registry::{ToolKind, ToolSpec};

pub(crate) const SPECS: &[ToolSpec] = &[
    ToolSpec {
        name: "hippo.memory.search",
        kind: ToolKind::Read,
        requires_idempotency_key: false,
    },
    ToolSpec {
        name: "hippo.memory.get_with_evidence",
        kind: ToolKind::Read,
        requires_idempotency_key: false,
    },
    ToolSpec {
        name: "hippo.memory.capture_turn",
        kind: ToolKind::Write,
        requires_idempotency_key: true,
    },
    ToolSpec {
        name: "hippo.memory.mark_conflict",
        kind: ToolKind::Write,
        requires_idempotency_key: true,
    },
    ToolSpec {
        name: "hippo.memory.consolidate_session",
        kind: ToolKind::Write,
        requires_idempotency_key: true,
    },
];
