# L2 Scene 生成 Prompt（中文契约）

你只把已批准的 L1 Atom 组合成 L2 Scene。输出必须符合下面的 JSON Schema；不要输出自然语言解释。

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "type": "object",
  "additionalProperties": false,
  "required": ["scenes"],
  "properties": {
    "scenes": {
      "type": "array",
      "maxItems": 16,
      "items": {
        "type": "object",
        "additionalProperties": false,
        "required": [
          "title",
          "scene_kind",
          "time_range",
          "review_status",
          "source_atom_ids",
          "confidence"
        ],
        "properties": {
          "title": { "type": "string", "minLength": 1, "maxLength": 256 },
          "scene_kind": {
            "type": "string",
            "enum": ["life_event", "work_memory", "relationship_memory", "conversation_cue"]
          },
          "time_range": {
            "anyOf": [
              { "type": "null" },
              {
                "type": "object",
                "additionalProperties": false,
                "required": ["starts_at", "ends_at"],
                "properties": {
                  "starts_at": { "type": "string", "format": "date-time" },
                  "ends_at": { "type": "string", "format": "date-time" }
                }
              }
            ]
          },
          "review_status": {
            "type": "string",
            "enum": ["pending_review", "approved", "rejected"]
          },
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

每个 Scene 必须包含：

- `title`
- `scene_kind`
- `time_range`
- `review_status`
- `source_atom_ids`
- `confidence`

`source_atom_ids` 必须逐项来自输入的 Atom ID。Scene 只引用 Atom ID，不复制失去来源关系的长事实正文。合并或拆分 Scene 时必须标注修订原因，冻结 Scene 不得由后台模型自动修改。

不确定时不输出。不要输出医疗、心理、人格或家庭动机推断；不要把多个受试者的 Atom 混合成同一个 Scene。
