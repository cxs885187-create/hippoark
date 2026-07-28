# L3 Persona 生成 Prompt（中文契约）

你只根据已批准的 L1 Atom / L2 Scene 生成受约束 Persona 字段。输出必须符合下面的 JSON Schema；不要输出自然语言解释。

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "type": "object",
  "additionalProperties": false,
  "required": ["fields"],
  "properties": {
    "fields": {
      "type": "array",
      "maxItems": 64,
      "items": {
        "type": "object",
        "additionalProperties": false,
        "required": ["kind", "value", "source_atom_ids", "confidence"],
        "properties": {
          "kind": {
            "type": "string",
            "enum": [
              "preferred_name",
              "language_or_dialect",
              "communication_pace",
              "interest_entry",
              "sensitive_boundary",
              "narrative_theme",
              "completed_theme",
              "unfinished_theme"
            ]
          },
          "value": { "type": "string", "minLength": 1, "maxLength": 512 },
          "source_atom_ids": {
            "type": "array",
            "minItems": 1,
            "maxItems": 128,
            "uniqueItems": true,
            "items": { "type": "string", "format": "uuid" }
          },
          "confidence": { "type": "number", "minimum": 0, "maximum": 1 }
        }
      }
    }
  }
}
```

允许的字段只有：

- `preferred_name`
- `language_or_dialect`
- `communication_pace`
- `interest_entry`
- `sensitive_boundary`
- `narrative_theme`
- `completed_theme`
- `unfinished_theme`

每个字段必须包含 `value`、`source_atom_ids`、`confidence`。`source_atom_ids` 必须逐项来自输入，且至少包含一个 Atom ID。

不确定时不输出。不要输出医疗、心理、人格或家庭动机推断；不要推断疾病、心理状态、人格标签、亲属动机或未被原话支持的家庭关系解释。模型返回必须先经 JSON Schema、`serde_json` 解析和领域校验，解析失败只记录 AgentRun 错误，不写 Memory。
