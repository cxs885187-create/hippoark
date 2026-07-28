use crate::registry::{ToolKind, ToolSpec};

pub(crate) const SPECS: &[ToolSpec] = &[
    ToolSpec {
        name: "hippo.dialogue.propose_prompt",
        kind: ToolKind::Read,
        requires_idempotency_key: false,
    },
    ToolSpec {
        name: "hippo.dialogue.deliver_prompt",
        kind: ToolKind::Write,
        requires_idempotency_key: true,
    },
    ToolSpec {
        name: "hippo.dialogue.switch_topic",
        kind: ToolKind::Write,
        requires_idempotency_key: true,
    },
    ToolSpec {
        name: "hippo.dialogue.pause",
        kind: ToolKind::Write,
        requires_idempotency_key: true,
    },
    ToolSpec {
        name: "hippo.dialogue.handoff",
        kind: ToolKind::Write,
        requires_idempotency_key: true,
    },
];
