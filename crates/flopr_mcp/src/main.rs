use flopr_mcp::activity::{McpSessionMode, McpSessionWriter};
use flopr_mcp::registry;
use flopr_mcp::{
    EngineRuntime, IpcRequest, IpcResponse, McpToolset, mcp_tool_definitions_for,
};
use flopr_render::SceneRenderer;
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const REMOTE_READ_TIMEOUT: Duration = Duration::from_secs(60);

struct HeadlessState {
    runtime: EngineRuntime,
    gpu: Option<(wgpu::Device, wgpu::Queue, SceneRenderer)>,
    activity: McpSessionWriter,
}

impl HeadlessState {
    fn new(project_root: Option<&Path>) -> Self {
        let mut runtime = EngineRuntime::new_headless();
        if let Some(root) = project_root {
            let _ = runtime.open_project(root);
        }
        let gpu = SceneRenderer::new_headless().ok();
        let activity = McpSessionWriter::new(McpSessionMode::Headless, None);
        Self {
            runtime,
            gpu,
            activity,
        }
    }

    fn execute(&mut self, tool: &str, args: &Value) -> IpcResponse {
        let proj_root = self.runtime.world.project_root.clone();
        let proj_name = self
            .runtime
            .world
            .project_config
            .as_ref()
            .map(|c| c.name.clone());
        let scene_name = (!self.runtime.world.scene_name.is_empty())
            .then(|| self.runtime.world.scene_name.clone());
        self.activity.begin_tool(
            tool,
            proj_root.as_deref(),
            proj_name.as_deref(),
            scene_name.as_deref(),
        );
        let started = Instant::now();
        let gpu_ref = self.gpu.as_mut().map(|(d, q, r)| (&*d, &*q, r));
        let resp = self.runtime.execute_tool(tool, args, gpu_ref);
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let proj_root = self.runtime.world.project_root.clone();
        let proj_name = self
            .runtime
            .world
            .project_config
            .as_ref()
            .map(|c| c.name.clone());
        let scene_name = (!self.runtime.world.scene_name.is_empty())
            .then(|| self.runtime.world.scene_name.clone());
        self.activity.finish_tool(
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

enum AttachPolicy {
    AutoByProject,
    ForcedHeadless,
    ExplicitAttach,
}

enum Backend {
    Remote {
        addr: String,
    },
    Headless(HeadlessState),
}

struct Session {
    policy: AttachPolicy,
    backend: Backend,
    last_project_root: Option<PathBuf>,
}

impl Session {
    fn fallback_to_headless(&mut self, open_project_after: bool) -> &mut HeadlessState {
        let root_to_open = open_project_after.then(|| self.last_project_root.clone()).flatten();
        self.backend = Backend::Headless(HeadlessState::new(root_to_open.as_deref()));
        match &mut self.backend {
            Backend::Headless(state) => state,
            Backend::Remote { .. } => unreachable!(),
        }
    }

    fn dispatch(&mut self, tool: &str, args: &Value) -> IpcResponse {
        if tool == "open_project"
            && let Some(raw_path) = args.get("path").and_then(|v| v.as_str())
        {
            let target = PathBuf::from(raw_path);
            self.last_project_root = Some(target.clone());
            if matches!(self.policy, AttachPolicy::AutoByProject) {
                match registry::find_editor_for_project(&target) {
                    Some(editor) => {
                        self.backend = Backend::Remote {
                            addr: editor.ipc_addr,
                        };
                    }
                    None => {
                        if matches!(self.backend, Backend::Remote { .. }) {
                            self.fallback_to_headless(false);
                        }
                    }
                }
            }
        }

        let resp = match &mut self.backend {
            Backend::Remote { addr } => {
                let target_addr = addr.clone();
                if let Some(resp) = send_remote(&target_addr, tool, args) {
                    resp
                } else {
                    let reopen = tool != "open_project";
                    let headless = self.fallback_to_headless(reopen);
                    let mut retried = headless.execute(tool, args);
                    if !retried.ok && retried.error.is_none() {
                        retried.error = Some(format!(
                            "Disconnected from live editor at {target_addr}; fallback to headless failed"
                        ));
                    }
                    retried
                }
            }
            Backend::Headless(state) => state.execute(tool, args),
        };

        if matches!(tool, "open_project" | "create_project")
            && resp.ok
            && let Some(raw_path) = args.get("path").and_then(|v| v.as_str())
        {
            self.last_project_root = Some(PathBuf::from(raw_path));
        }

        resp
    }
}

fn resolve_attach_target(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(pid) = trimmed.parse::<u32>() {
        return registry::find_editor_by_pid(pid).map(|e| e.ipc_addr);
    }
    Some(trimmed.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut project_path: Option<PathBuf> = None;
    let mut attach_arg: Option<String> = None;
    let mut force_headless = false;
    let mut toolset = std::env::var("FLOPR_MCP_TOOLSET")
        .map(|s| McpToolset::from_str_lossy(&s))
        .unwrap_or_default();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--project" if i + 1 < args.len() => {
                project_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--attach" | "--connect" if i + 1 < args.len() => {
                attach_arg = Some(args[i + 1].clone());
                i += 2;
            }
            "--headless" => {
                force_headless = true;
                i += 1;
            }
            "--toolset" if i + 1 < args.len() => {
                toolset = McpToolset::from_str_lossy(&args[i + 1]);
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    let (policy, backend) = if force_headless {
        (
            AttachPolicy::ForcedHeadless,
            Backend::Headless(HeadlessState::new(project_path.as_deref())),
        )
    } else if let Some(raw_attach) = attach_arg {
        match resolve_attach_target(&raw_attach) {
            Some(addr) => (AttachPolicy::ExplicitAttach, Backend::Remote { addr }),
            None => (
                AttachPolicy::ExplicitAttach,
                Backend::Headless(HeadlessState::new(project_path.as_deref())),
            ),
        }
    } else if let Some(proj) = project_path.as_deref()
        && let Some(editor) = registry::find_editor_for_project(proj)
    {
        (
            AttachPolicy::AutoByProject,
            Backend::Remote {
                addr: editor.ipc_addr,
            },
        )
    } else {
        (
            AttachPolicy::AutoByProject,
            Backend::Headless(HeadlessState::new(project_path.as_deref())),
        )
    };

    let mut session = Session {
        policy,
        backend,
        last_project_root: project_path,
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
                "result": { "tools": mcp_tool_definitions_for(toolset) }
            }),
            "tools/call" => {
                let tool = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let tool_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let ipc_resp = session.dispatch(tool, &tool_args);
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

fn send_remote(addr: &str, tool: &str, args: &Value) -> Option<IpcResponse> {
    let sock = addr.parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&sock, Duration::from_millis(250)).ok()?;
    let _ = stream.set_read_timeout(Some(REMOTE_READ_TIMEOUT));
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
    if resp_line.trim().is_empty() {
        return None;
    }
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
