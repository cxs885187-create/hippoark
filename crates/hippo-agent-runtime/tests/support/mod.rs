#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use hippo_tools::{DomainToolRegistry, ToolServices};
use serde_json::Value;

#[derive(Clone, Default)]
pub struct FakeToolServices {
    inner: Arc<Mutex<FakeToolServicesState>>,
}

#[derive(Default)]
struct FakeToolServicesState {
    calls: BTreeMap<String, usize>,
    last_args: BTreeMap<String, Value>,
    failures: Vec<String>,
}

impl FakeToolServices {
    pub fn call_count(&self, tool_name: &str) -> usize {
        self.inner
            .lock()
            .expect("fake services lock")
            .calls
            .get(tool_name)
            .copied()
            .unwrap_or(0)
    }

    pub fn failure_count(&self) -> usize {
        self.inner
            .lock()
            .expect("fake services lock")
            .failures
            .len()
    }

    pub fn last_args(&self, tool_name: &str) -> Option<Value> {
        self.inner
            .lock()
            .expect("fake services lock")
            .last_args
            .get(tool_name)
            .cloned()
    }
}

impl ToolServices for FakeToolServices {
    fn call(&self, tool_name: &str, args: &Value) -> Result<Value, String> {
        let mut state = self.inner.lock().expect("fake services lock");
        *state.calls.entry(tool_name.to_string()).or_default() += 1;
        state.last_args.insert(tool_name.to_string(), args.clone());

        if tool_name == "hippo.memory.search" {
            return Ok(serde_json::json!({
                "memory_ids": ["memory-a"],
                "summary": "approved synthetic memory"
            }));
        }

        Ok(serde_json::json!({
            "tool_name": tool_name,
            "subject_id": args.get("subject_id").cloned().unwrap_or(Value::Null)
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

pub fn test_registry(services: FakeToolServices) -> DomainToolRegistry<FakeToolServices> {
    DomainToolRegistry::new(services)
}
