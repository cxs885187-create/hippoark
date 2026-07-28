#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use hippo_tools::{DomainToolRegistry, ToolServices};
use serde_json::Value;

#[derive(Clone, Default)]
pub struct FakeServices {
    inner: Arc<Mutex<FakeServicesState>>,
}

#[derive(Default)]
struct FakeServicesState {
    calls: BTreeMap<String, usize>,
    failures: Vec<String>,
}

impl FakeServices {
    pub fn memory_call_count(&self) -> usize {
        self.call_count_for_prefix("hippo.memory.")
    }

    pub fn call_count(&self, tool_name: &str) -> usize {
        self.inner
            .lock()
            .expect("fake services lock")
            .calls
            .get(tool_name)
            .copied()
            .unwrap_or(0)
    }

    pub fn call_count_for_prefix(&self, prefix: &str) -> usize {
        self.inner
            .lock()
            .expect("fake services lock")
            .calls
            .iter()
            .filter(|(name, _)| name.starts_with(prefix))
            .map(|(_, count)| *count)
            .sum()
    }

    pub fn failure_count(&self) -> usize {
        self.inner
            .lock()
            .expect("fake services lock")
            .failures
            .len()
    }
}

impl ToolServices for FakeServices {
    fn call(&self, tool_name: &str, args: &Value) -> Result<Value, String> {
        let mut state = self.inner.lock().expect("fake services lock");
        *state.calls.entry(tool_name.to_string()).or_default() += 1;
        Ok(serde_json::json!({
            "tool_name": tool_name,
            "subject_id": args.get("subject_id").cloned().unwrap_or(Value::Null),
        }))
    }

    fn audit_failure(&self, tool_name: &str, result_code: &str, _args: &Value) -> String {
        let mut state = self.inner.lock().expect("fake services lock");
        let event_id = format!("audit-failure-{}", state.failures.len() + 1);
        state
            .failures
            .push(format!("{event_id}:{tool_name}:{result_code}"));
        event_id
    }

    fn audit_success(&self, tool_name: &str, _args: &Value) -> String {
        format!("audit-success-{tool_name}")
    }
}

pub fn test_registry(services: FakeServices) -> DomainToolRegistry<FakeServices> {
    DomainToolRegistry::new(services)
}
