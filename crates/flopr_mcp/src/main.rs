use flopr_mcp::activity::{McpSessionMode, McpSessionWriter};
use flopr_mcp::{EngineRuntime, IpcRequest, IpcResponse, mcp_tool_definitions};
use flopr_render::SceneRenderer;
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

enum Backend {
    Remote(String),
    Headless {
        runtime: EngineRuntime,
        gpu: Option<(wgpu::Device, wgpu::Queue, SceneRenderer)>,
        activity: McpSessionWriter,
    },
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut project_path: Option<String> = None;
    let mut ipc_addr = std::env::var("FLOPR_IPC_ADDR").unwrap_or_else(|_| String::from("127.0.0.1:7744"));
    let mut force_headless = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--project" if i + 1 < args.len() => {
                project_path = Some(args[i + 1].clone());
                i += 2;
            }
            "--connect" if i + 1 < args.len() => {
                ipc_addr = args[i + 1].clone();
                i += 2;
            }
            "--headless" => {
                force_headless = true;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }

    let mut runtime = EngineRuntime::new_headless();
    if let Some(p) = project_path {
        let _ = runtime.open_project(p);
    }

    let use_remote = !force_headless && can_connect(&ipc_addr);
    let mut backend = if use_remote {
        Backend::Remote(ipc_addr)
    } else {
        let gpu = SceneRenderer::new_headless().ok();
        let activity = McpSessionWriter::new(McpSessionMode::Headless, None);
        Backend::Headless {
            runtime,
            gpu,
            activity,
        }
    };

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

        if id.is_none() {
            continue;
        }
        let id_val = id.unwrap();

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id_val,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "flopr-engine-mcp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "ping" => json!({ "jsonrpc": "2.0", "id": id_val, "result": {} }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id_val,
                "result": { "tools": mcp_tool_definitions() }
            }),
            "tools/call" => {
                let tool = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let tool_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let ipc_resp = dispatch_tool(&mut backend, tool, &tool_args);
                format_mcp_tool_response(id_val, ipc_resp)
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id_val,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }),
        };

        let _ = writeln!(out, "{response}");
        let _ = out.flush();
    }
}

fn can_connect(addr: &str) -> bool {
    addr.parse()
        .ok()
        .and_then(|sock| TcpStream::connect_timeout(&sock, Duration::from_millis(120)).ok())
        .is_some()
}

fn dispatch_tool(backend: &mut Backend, tool: &str, args: &Value) -> IpcResponse {
    match backend {
        Backend::Remote(addr) => {
            if let Some(resp) = send_remote(addr, tool, args) {
                return resp;
            }
            IpcResponse {
                ok: false,
                result: Value::Null,
                error: Some(format!("Lost connection to live editor at {addr}")),
                screenshot_png_base64: None,
            }
        }
        Backend::Headless {
            runtime,
            gpu,
            activity,
        } => {
            let proj_root = runtime.world.project_root.clone();
            let proj_name = runtime
                .world
                .project_config
                .as_ref()
                .map(|c| c.name.clone());
            let scene_name = (!runtime.world.scene_name.is_empty())
                .then(|| runtime.world.scene_name.clone());
            activity.begin_tool(
                tool,
                proj_root.as_deref(),
                proj_name.as_deref(),
                scene_name.as_deref(),
            );
            let started = Instant::now();
            let gpu_ref = gpu.as_mut().map(|(d, q, r)| (&*d, &*q, r));
            let resp = runtime.execute_tool(tool, args, gpu_ref);
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let proj_root = runtime.world.project_root.clone();
            let proj_name = runtime
                .world
                .project_config
                .as_ref()
                .map(|c| c.name.clone());
            let scene_name = (!runtime.world.scene_name.is_empty())
                .then(|| runtime.world.scene_name.clone());
            activity.finish_tool(
                tool,
                args,
                &resp,
                elapsed_ms,
                proj_root.as_deref(),
                proj_name.as_deref(),
                scene_name.as_deref(),
            );
            resp
        }
    }
}

fn send_remote(addr: &str, tool: &str, args: &Value) -> Option<IpcResponse> {
    let sock = addr.parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&sock, Duration::from_millis(250)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let req = IpcRequest {
        tool: tool.to_string(),
        args: args.clone(),
    };
    let line = serde_json::to_string(&req).ok()?;
    writeln!(stream, "{line}").ok()?;
    stream.flush().ok()?;
    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).ok()?;
    serde_json::from_str::<IpcResponse>(&resp_line).ok()
}

fn format_mcp_tool_response(id: Value, resp: IpcResponse) -> Value {
    if !resp.ok {
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "isError": true,
                "content": [{
                    "type": "text",
                    "text": resp.error.unwrap_or_else(|| String::from("Tool execution failed"))
                }]
            }
        });
    }

    let mut content = vec![json!({
        "type": "text",
        "text": serde_json::to_string_pretty(&resp.result).unwrap_or_else(|_| resp.result.to_string())
    })];

    if let Some(png_b64) = resp.screenshot_png_base64 {
        content.push(json!({
            "type": "image",
            "data": png_b64,
            "mimeType": "image/png"
        }));
    }

    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "isError": false,
            "content": content
        }
    })
}
