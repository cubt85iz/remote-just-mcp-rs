use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Represents a generic JSON-RPC request used by MCP.
#[derive(Debug, Deserialize)]
pub struct McpRequest {
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

/// Represents the response sent back to the agent.
#[derive(Debug, Serialize)]
pub struct McpResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<McpError>,
}

/// Represents a JSON-RPC error payload returned inside an [`McpResponse`].
#[derive(Debug, Serialize)]
pub struct McpError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// The structure of a tool definition returned by list_tools.
#[derive(Debug, Serialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// Specific structure for the 'call_tool' method params.
#[derive(Debug, Deserialize)]
pub struct CallToolArgs {
    pub name: String,
    pub arguments: Option<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_mcp_request_deserialization() {
        let data = json!({
            "id": 1,
            "method": "list_tools",
            "params": null
        });
        let req: McpRequest = serde_json::from_value(data).unwrap();
        assert_eq!(req.method, "list_tools");
        assert_eq!(req.id, Some(json!(1)));
        assert!(req.params.is_none());
    }

    #[test]
    fn test_mcp_request_deserialization_without_id() {
        let data_no_id = json!({
            "method": "ping"
        });
        let req_no_id: McpRequest = serde_json::from_value(data_no_id).unwrap();
        assert_eq!(req_no_id.method, "ping");
        assert!(req_no_id.id.is_none());
    }

    #[test]
    fn test_mcp_response_serialization() {
        let response = McpResponse {
            jsonrpc: "2.0".to_string(),
            id: json!(1),
            result: Some(json!({"status": "ok"})),
            error: None,
        };
        let serialized = serde_json::to_value(response).unwrap();
        assert_eq!(serialized["id"], json!(1));
        assert_eq!(serialized["result"]["status"], "ok");
        assert!(serialized.get("error").is_none());
    }

    #[test]
    fn test_mcp_error_serialization() {
        let error = McpError {
            code: -32601,
            message: "Method not found".to_string(),
            data: Some(json!({"detail": "unknown method"})),
        };
        let response = McpResponse {
            jsonrpc: "2.0".to_string(),
            id: json!(1),
            result: None,
            error: Some(error),
        };
        let serialized = serde_json::to_value(response).unwrap();
        assert_eq!(serialized["error"]["code"], -32601);
        assert_eq!(serialized["error"]["message"], "Method not found");
        assert_eq!(serialized["error"]["data"]["detail"], "unknown method");
    }

    #[test]
    fn test_tool_serialization() {
        let tool = Tool {
            name: "execute_command".to_string(),
            description: "Runs a command".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" }
                }
            }),
        };
        let serialized = serde_json::to_value(tool).unwrap();
        assert_eq!(serialized["name"], "execute_command");
        assert_eq!(serialized["input_schema"]["type"], "object");
    }

    #[test]
    fn test_call_tool_args_deserialization() {
        let data = json!({
            "name": "run_just",
            "arguments": {
                "recipe": "build"
            }
        });
        let args: CallToolArgs = serde_json::from_value(data).unwrap();
        assert_eq!(args.name, "run_just");
        assert_eq!(args.arguments.unwrap()["recipe"], "build");
    }

    #[test]
    fn test_call_tool_args_deserialization_without_arguments() {
        let data_no_args = json!({
            "name": "list_recipes"
        });
        let args_no_args: CallToolArgs = serde_json::from_value(data_no_args).unwrap();
        assert_eq!(args_no_args.name, "list_recipes");
        assert!(args_no_args.arguments.is_none());
    }
}
