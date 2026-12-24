//! Sequential multi-tool batch execution in a single MCP round-trip.

use crate::EngineRuntime;
use flopr_render::SceneRenderer;
use serde_json::{Value, json};

pub(crate) fn tool_definition_run_batch() -> Value {
    json!({
        "name": "run_batch",
        "description": "Run [{tool,args}] ops sequentially in one call.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "ops": { "type": "array" },
                "stop_on_error": { "type": "boolean" },
                "return_only_summary": { "type": "boolean" }
            },
            "required": ["ops"]
        }
    })
}

fn compact_summary(val: &Value) -> Value {
    if let Some(obj) = val.as_object() {
        for key in ["id", "saved_path", "saved", "loaded", "opened", "created", "path", "count", "ok"] {
            if let Some(v) = obj.get(key) {
                return json!({ key: v });
            }
        }
        let keys: Vec<&str> = obj.keys().take(4).map(String::as_str).collect();
        return json!({ "keys": keys });
    }
    if val.is_null() {
        Value::Null
    } else {
        val.clone()
    }
}

pub(crate) fn execute_run_batch(
    rt: &mut EngineRuntime,
    args: &Value,
    mut gpu: Option<(&wgpu::Device, &wgpu::Queue, &mut SceneRenderer)>,
) -> Result<(Value, Option<String>), String> {
    let ops = args
        .get("ops")
        .and_then(|v| v.as_array())
        .ok_or_else(|| String::from("Missing array argument 'ops'"))?;
    let stop_on_error = args
        .get("stop_on_error")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let return_only_summary = args
        .get("return_only_summary")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let mut results = Vec::with_capacity(ops.len());
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut stopped_early = false;
    let mut last_screenshot: Option<String> = None;
    let empty_obj = json!({});

    for (index, op) in ops.iter().enumerate() {
        let Some(tool) = op
            .get("tool")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            failed += 1;
            results.push(json!({
                "index": index,
                "tool": Value::Null,
                "ok": false,
                "summary_or_id": Value::Null,
                "error": "Each op requires a non-empty string 'tool'"
            }));
            if stop_on_error {
                stopped_early = index + 1 < ops.len();
                break;
            }
            continue;
        };

        if tool == "run_batch" {
            failed += 1;
            results.push(json!({
                "index": index,
                "tool": tool,
                "ok": false,
                "summary_or_id": Value::Null,
                "error": "Recursive run_batch calls are not allowed"
            }));
            if stop_on_error {
                stopped_early = index + 1 < ops.len();
                break;
            }
            continue;
        }

        let op_args = op.get("args").unwrap_or(&empty_obj);
        let gpu_reborrow = gpu.as_mut().map(|(d, q, r)| (*d, *q, &mut **r));
        let resp = rt.execute_tool(tool, op_args, gpu_reborrow);
        if let Some(png) = resp.screenshot_png_base64 {
            last_screenshot = Some(png);
        }
        if resp.ok {
            succeeded += 1;
            let mut entry = json!({
                "index": index,
                "tool": tool,
                "ok": true,
                "summary_or_id": compact_summary(&resp.result),
                "error": Value::Null
            });
            if !return_only_summary {
                entry["result"] = resp.result;
            }
            results.push(entry);
        } else {
            failed += 1;
            results.push(json!({
                "index": index,
                "tool": tool,
                "ok": false,
                "summary_or_id": Value::Null,
                "error": resp.error.unwrap_or_else(|| String::from("Tool failed"))
            }));
            if stop_on_error {
                stopped_early = index + 1 < ops.len();
                break;
            }
        }
    }

    Ok((
        json!({
            "ok": failed == 0,
            "total": ops.len(),
            "succeeded": succeeded,
            "failed": failed,
            "stopped_early": stopped_early,
            "results": results
        }),
        last_screenshot,
    ))
}

#[cfg(test)]
mod tests {
    use crate::EngineRuntime;
    use serde_json::json;

    #[test]
    fn run_batch_executes_sequentially_and_blocks_recursion() {
        let mut rt = EngineRuntime::new_headless();
        let res = rt.execute_tool(
            "run_batch",
            &json!({
                "ops": [
                    { "tool": "spawn_entity", "args": { "name": "Hero" } },
                    { "tool": "set_global", "args": { "key": "score", "value": 10 } },
                    { "tool": "query_entities", "args": { "summary": true } }
                ]
            }),
            None,
        );
        assert!(res.ok, "{:?}", res.error);
        assert_eq!(res.result["ok"], true);
        assert_eq!(res.result["succeeded"], 3);
        assert_eq!(res.result["failed"], 0);
        assert_eq!(res.result["results"].as_array().unwrap().len(), 3);
        assert!(res.result["results"][0]["summary_or_id"]["id"].is_u64());
        assert!(res.result["results"][2].get("result").is_none());

        let rec = rt.execute_tool(
            "run_batch",
            &json!({
                "ops": [
                    { "tool": "run_batch", "args": { "ops": [] } },
                    { "tool": "spawn_entity", "args": { "name": "After" } }
                ],
                "stop_on_error": true
            }),
            None,
        );
        assert!(rec.ok);
        assert_eq!(rec.result["ok"], false);
        assert_eq!(rec.result["failed"], 1);
        assert_eq!(rec.result["stopped_early"], true);
        assert_eq!(rec.result["results"].as_array().unwrap().len(), 1);
        assert!(rt.world.find_id_by_name("After").is_none());

        let cont = rt.execute_tool(
            "run_batch",
            &json!({
                "ops": [
                    { "tool": "unknown_tool_xyz" },
                    { "tool": "spawn_entity", "args": { "name": "Continued" } }
                ],
                "stop_on_error": false,
                "return_only_summary": false
            }),
            None,
        );
        assert!(cont.ok);
        assert_eq!(cont.result["succeeded"], 1);
        assert_eq!(cont.result["failed"], 1);
        assert_eq!(cont.result["stopped_early"], false);
        assert!(cont.result["results"][1].get("result").is_some());
        assert!(rt.world.find_id_by_name("Continued").is_some());
    }
}
