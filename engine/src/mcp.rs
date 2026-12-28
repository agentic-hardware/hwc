//! JSON-RPC 2.0 MCP server over stdio with four tools: `eval`, `inspect`, `tx`, and `export`.

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::contract::diagnostic::REGISTERED_SUBCODES;
use crate::emit::emit_all;
use crate::ir::loader::{LoadedDesign, load_design};
use crate::verify::verify_design;

const PROTOCOL_VERSION: &str = "2024-11-05";
const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;

type RpcError = (i32, String);

/// Session state. Designs are shared, never edited, so a checkpoint costs one pointer.
#[derive(Default)]
pub struct McpSession {
    current: Option<Arc<LoadedDesign>>,
    checkpoints: Vec<Option<Arc<LoadedDesign>>>,
}

pub fn run_stdio_server() -> Result<(), String> {
    let mut out = io::stdout().lock();
    let mut session = McpSession::default();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| format!("read stdin: {e}"))?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(response) = session.handle_line(&line) {
            writeln!(out, "{response}")
                .and_then(|()| out.flush())
                .map_err(|e| format!("write stdout: {e}"))?;
        }
    }
    Ok(())
}

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "eval",
            "description": "Load a design directory and run every check. With strict (default), a design that fails leaves the session unchanged.",
            "inputSchema": {
                "type": "object",
                "required": ["design_dir"],
                "properties": {
                    "design_dir": { "type": "string" },
                    "strict": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "inspect",
            "description": "Read the active design's status, denominator, or metrics, or list the registered diagnostic subcodes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "enum": ["status", "denominator", "metrics", "subcodes"], "default": "status" }
                }
            }
        },
        {
            "name": "tx",
            "description": "checkpoint saves the session state; rollback or undo restores the latest checkpoint; reset clears everything.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["checkpoint", "rollback", "undo", "reset"] }
                }
            }
        },
        {
            "name": "export",
            "description": "Write the KiCad, firmware, solver, BOM, and manifest bundle. Refuses a failing design unless force is true.",
            "inputSchema": {
                "type": "object",
                "required": ["out_dir"],
                "properties": {
                    "out_dir": { "type": "string" },
                    "design_dir": { "type": "string", "description": "Defaults to the active design." },
                    "force": { "type": "boolean", "default": false }
                }
            }
        }
    ])
}

fn rpc_error(id: Value, (code, message): RpcError) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, RpcError> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| (INVALID_PARAMS, format!("missing string argument `{key}`")))
}

/// Optional boolean; a value of another type is an error rather than the default.
fn bool_arg(args: &Value, key: &str, default: bool) -> Result<bool, RpcError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| (INVALID_PARAMS, format!("`{key}` must be true or false"))),
    }
}

fn failure(message: impl Into<String>) -> Value {
    json!({ "ok": false, "error": message.into() })
}

impl McpSession {
    /// Answer one line of input; `None` for a notification.
    pub fn handle_line(&mut self, line: &str) -> Option<Value> {
        match serde_json::from_str::<Value>(line) {
            Ok(req) => self.handle(&req),
            Err(e) => Some(rpc_error(
                Value::Null,
                (PARSE_ERROR, format!("parse error: {e}")),
            )),
        }
    }

    pub fn handle(&mut self, req: &Value) -> Option<Value> {
        let Some(method) = req.get("method").and_then(Value::as_str) else {
            let id = req.get("id").cloned().unwrap_or(Value::Null);
            return Some(rpc_error(
                id,
                (INVALID_REQUEST, "request has no method".to_string()),
            ));
        };
        let id = req.get("id")?.clone();
        let params = req.get("params").unwrap_or(&Value::Null);
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "hwc", "version": env!("CARGO_PKG_VERSION") }
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_definitions() })),
            "tools/call" => {
                let tool = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").unwrap_or(&Value::Null);
                self.call(tool, args).map(|payload| {
                    json!({
                        "content": [{ "type": "text", "text": payload.to_string() }],
                        "isError": payload.get("ok").and_then(Value::as_bool) == Some(false)
                    })
                })
            }
            _ => Err((METHOD_NOT_FOUND, format!("unknown method `{method}`"))),
        };
        Some(match result {
            Ok(v) => json!({ "jsonrpc": "2.0", "id": id, "result": v }),
            Err(e) => rpc_error(id, e),
        })
    }

    /// Run one tool and return its payload. Tool failures are payloads with `ok: false`.
    pub fn call(&mut self, tool: &str, args: &Value) -> Result<Value, RpcError> {
        match tool {
            "eval" => self.eval(args),
            "inspect" => self.inspect(args),
            "tx" => self.tx(args),
            "export" => self.export(args),
            _ => Err((INVALID_PARAMS, format!("unknown tool `{tool}`"))),
        }
    }

    fn eval(&mut self, args: &Value) -> Result<Value, RpcError> {
        let dir = str_arg(args, "design_dir")?;
        let strict = bool_arg(args, "strict", true)?;
        let design = match load_design(Path::new(dir)) {
            Ok(d) => d,
            Err(e) => return Ok(failure(e.to_string())),
        };
        let out = verify_design(&design);
        let clean = !out.report.strict_failed && out.manifest.is_gate_clean();
        // The new design replaces the old one only here, so a strict failure changes nothing.
        if clean || !strict {
            self.current = Some(Arc::new(design));
        }
        serde_json::to_value(&out.report).map_err(|e| (INVALID_REQUEST, e.to_string()))
    }

    fn inspect(&self, args: &Value) -> Result<Value, RpcError> {
        let topic = args
            .get("topic")
            .and_then(Value::as_str)
            .unwrap_or("status");
        if topic == "subcodes" {
            let names: Vec<&str> = REGISTERED_SUBCODES.iter().map(|s| s.name).collect();
            return Ok(json!({ "ok": true, "count": names.len(), "subcodes": names }));
        }
        if !matches!(topic, "status" | "denominator" | "metrics") {
            return Err((INVALID_PARAMS, format!("unknown topic `{topic}`")));
        }
        let Some(design) = self.current.as_deref() else {
            return Ok(match topic {
                "status" => {
                    json!({ "ok": true, "loaded": false, "checkpoints": self.checkpoints.len() })
                }
                _ => failure("no active design"),
            });
        };
        Ok(match topic {
            "denominator" => {
                json!({ "ok": true, "manifest": verify_design(design).manifest })
            }
            "metrics" => json!({ "ok": true, "metrics": verify_design(design).metrics }),
            _ => json!({
                "ok": true,
                "loaded": true,
                "design_id": design.manifest.design_id,
                "design_sha256": design.design_sha256,
                "checkpoints": self.checkpoints.len(),
            }),
        })
    }

    fn tx(&mut self, args: &Value) -> Result<Value, RpcError> {
        let action = str_arg(args, "action")?;
        match action {
            "checkpoint" => self.checkpoints.push(self.current.clone()),
            "rollback" | "undo" => match self.checkpoints.pop() {
                Some(state) => self.current = state,
                None => return Ok(failure("no checkpoint to restore")),
            },
            "reset" => *self = Self::default(),
            _ => return Err((INVALID_PARAMS, format!("unknown action `{action}`"))),
        }
        Ok(json!({ "ok": true, "action": action, "depth": self.checkpoints.len() }))
    }

    fn export(&self, args: &Value) -> Result<Value, RpcError> {
        let out_dir = str_arg(args, "out_dir")?;
        let force = bool_arg(args, "force", false)?;
        let design = match args.get("design_dir").and_then(Value::as_str) {
            Some(dir) => match load_design(Path::new(dir)) {
                Ok(d) => Arc::new(d),
                Err(e) => return Ok(failure(e.to_string())),
            },
            None => match &self.current {
                Some(d) => Arc::clone(d),
                None => return Ok(failure("no active design and no `design_dir`")),
            },
        };
        let checked = verify_design(&design);
        if !force && (checked.report.strict_failed || !checked.manifest.is_gate_clean()) {
            return Ok(failure(format!(
                "the design has {} errors; fix them or pass force",
                checked.report.summary.errors
            )));
        }
        Ok(match emit_all(&design, Path::new(out_dir)) {
            Ok(s) => json!({
                "ok": true,
                "out_dir": s.out_dir,
                "design_sha256": s.design_sha256,
                "files_written": s.files_written,
            }),
            Err(e) => failure(e.to_string()),
        })
    }
}
