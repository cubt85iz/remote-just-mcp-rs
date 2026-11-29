mod auth;
mod config;
mod mcp;
mod ssh;
mod traits;

use crate::auth::ApiKey;
use crate::config::Config;
use crate::mcp::{CallToolArgs, McpError, McpRequest, McpResponse, Tool};
use crate::ssh::SSHClient;
use crate::traits::SshClientTrait;
use axum::{
    Router,
    extract::{Json, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use std::sync::Arc;

const LIST_TOOLS_PATH: &str = "/mcp/list_tools";
const CALL_TOOL_PATH: &str = "/mcp/call_tool";
const TOOL_PREFIX: &str = "just_";

pub struct AppState {
    pub config: Arc<Config>,
    pub ssh_client: Arc<dyn SshClientTrait>,
}

fn setup_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route(LIST_TOOLS_PATH, post(list_tools))
        .route(CALL_TOOL_PATH, post(call_tool))
        .with_state(state)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();

    let config = Arc::new(Config::from_env().expect("Failed to load configuration"));
    let ssh_client = SSHClient::new(
        config.ssh_host.clone(),
        config.ssh_user.clone(),
        config.ssh_key_path.clone(),
        config.ssh_port,
        config.remote_working_dir.clone(),
    );

    let shared_state = Arc::new(AppState {
        config: config.clone(),
        ssh_client: Arc::new(ssh_client),
    });

    let app = setup_router(shared_state);

    let addr = format!("0.0.0.0:{}", config.port);
    println!("Rust MCP Server listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

fn json_error_response(
    status: StatusCode,
    id: serde_json::Value,
    code: i32,
    message: impl Into<String>,
) -> Response {
    let error_res = McpResponse {
        jsonrpc: "2.0".to_string(),
        id,
        result: None,
        error: Some(McpError {
            code,
            message: message.into(),
            data: None,
        }),
    };
    (status, Json(error_res)).into_response()
}

async fn list_tools(State(state): State<Arc<AppState>>, _key: ApiKey) -> Response {
    let result = state.ssh_client.discover_recipes().await;

    match result {
        Ok(recipes) => {
            let tools: Vec<Tool> = recipes
                .into_iter()
                .map(|r| Tool {
                    name: format!("{TOOL_PREFIX}{}", r.name),
                    description: r.description,
                    input_schema: serde_json::json!({
                        "type": "object",
                        "properties": { "args": { "type": "string" } }
                    }),
                })
                .collect();

            Json(tools).into_response()
        }
        Err(e) => json_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::Value::Null,
            500,
            format!("Failed to discover recipes: {e}"),
        ),
    }
}

async fn call_tool(
    State(state): State<Arc<AppState>>,
    _key: ApiKey,
    Json(req): Json<McpRequest>,
) -> Response {
    let request_id = req.id.unwrap_or(serde_json::Value::Null);

    let Ok(args) =
        serde_json::from_value::<CallToolArgs>(req.params.unwrap_or(serde_json::Value::Null))
    else {
        return json_error_response(
            StatusCode::BAD_REQUEST,
            request_id,
            400,
            "Invalid tool arguments",
        );
    };

    let Some(recipe_name) = args.name.strip_prefix(TOOL_PREFIX) else {
        return json_error_response(
            StatusCode::BAD_REQUEST,
            request_id,
            400,
            "Invalid tool name",
        );
    };

    if req.method != "call_tool" {
        return json_error_response(
            StatusCode::BAD_REQUEST,
            request_id,
            400,
            format!("Invalid method: {}", req.method),
        );
    }

    let Some(args_val) = args
        .arguments
        .as_ref()
        .and_then(|v| v.get("args"))
        .and_then(|v| v.as_str())
    else {
        return json_error_response(
            StatusCode::BAD_REQUEST,
            request_id,
            400,
            "Missing 'args' in arguments",
        );
    };

    tracing::info!("Executing recipe: {recipe_name}");

    match state.ssh_client.run_recipe(recipe_name, args_val).await {
        Ok(output) => {
            let response = McpResponse {
                jsonrpc: "2.0".to_string(),
                id: request_id,
                result: Some(serde_json::json!({ "stdout": output })),
                error: None,
            };
            (StatusCode::OK, Json(response)).into_response()
        }
        Err(e) => json_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            request_id,
            500,
            format!("Execution failed: {e}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{RemoteDir, SSHHost, SSHKeyPath, SSHUser};
    use crate::ssh::{Recipe, SshError};
    use crate::traits::MockSshClientTrait;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use mockall::predicate::*;
    use secrecy::SecretString;
    use tower::ServiceExt;

    const TEST_API_KEY: &str = "any-key";

    fn setup_test_app(mock_client: MockSshClientTrait) -> Router {
        let config = Arc::new(Config {
            port: 8000,
            ssh_host: SSHHost("localhost".to_string()),
            ssh_user: SSHUser("test".to_string()),
            ssh_key_path: SSHKeyPath("/tmp/id_rsa".to_string()),
            ssh_port: 22,
            remote_working_dir: RemoteDir("/tmp".to_string()),
            mcp_api_key: SecretString::from(TEST_API_KEY.to_string()),
        });

        let shared_state = Arc::new(AppState {
            config: config.clone(),
            ssh_client: Arc::new(mock_client),
        });

        setup_router(shared_state)
    }

    async fn post_json(app: Router, uri: &str, payload: serde_json::Value) -> Response {
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header("X-MCP-API-Key", TEST_API_KEY)
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&payload).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap()
    }

    async fn parse_json_body(response: Response) -> serde_json::Value {
        let body_bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&body_bytes).unwrap()
    }

    #[tokio::test]
    async fn test_list_tools_success() {
        let mut mock_client = MockSshClientTrait::new();
        mock_client
            .expect_discover_recipes()
            .times(1)
            .returning(|| {
                Ok(vec![Recipe {
                    name: "hello".to_string(),
                    description: "say hello".to_string(),
                }])
            });

        let app = setup_test_app(mock_client);
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(LIST_TOOLS_PATH)
                    .header("X-MCP-API-Key", TEST_API_KEY)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_list_tools_failure() {
        let mut mock_client = MockSshClientTrait::new();
        mock_client
            .expect_discover_recipes()
            .times(1)
            .returning(|| Err(SshError::CommandFailed("ssh unavailable".to_string())));

        let app = setup_test_app(mock_client);
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(LIST_TOOLS_PATH)
                    .header("X-MCP-API-Key", TEST_API_KEY)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = parse_json_body(response).await;
        assert_eq!(body["error"]["code"], 500);
        assert!(
            body["error"]["message"]
                .as_str()
                .unwrap_or("")
                .contains("Failed to discover recipes")
        );
    }

    #[tokio::test]
    async fn test_call_tool_success() {
        let mut mock_client = MockSshClientTrait::new();
        mock_client
            .expect_run_recipe()
            .with(eq("hello"), eq("world"))
            .times(1)
            .returning(|_, _| Ok("hello world\n".to_string()));

        let app = setup_test_app(mock_client);
        let response = post_json(
            app,
            CALL_TOOL_PATH,
            serde_json::json!({
                "method": "call_tool",
                "id": 1,
                "params": {
                    "name": "just_hello",
                    "arguments": { "args": "world" }
                }
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        let body = parse_json_body(response).await;
        assert_eq!(body["result"]["stdout"], "hello world\n");
        assert!(body["error"].is_null());
    }

    #[tokio::test]
    async fn test_call_tool_execution_failure() {
        let mut mock_client = MockSshClientTrait::new();
        mock_client
            .expect_run_recipe()
            .with(eq("hello"), eq("world"))
            .times(1)
            .returning(|_, _| Err(SshError::CommandFailed("failed".to_string())));

        let app = setup_test_app(mock_client);
        let response = post_json(
            app,
            CALL_TOOL_PATH,
            serde_json::json!({
                "method": "call_tool",
                "params": {
                    "name": "just_hello",
                    "arguments": { "args": "world" }
                }
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn test_call_tool_invalid_name() {
        let app = setup_test_app(MockSshClientTrait::new());
        let response = post_json(
            app,
            CALL_TOOL_PATH,
            serde_json::json!({
                "method": "call_tool",
                "params": {
                    "name": "wrong_prefix",
                    "arguments": { "args": "test" }
                }
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn test_call_tool_invalid_method() {
        let app = setup_test_app(MockSshClientTrait::new());
        let response = post_json(
            app,
            CALL_TOOL_PATH,
            serde_json::json!({
                "method": "list_tools",
                "params": {
                    "name": "just_hello",
                    "arguments": { "args": "world" }
                }
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn test_call_tool_invalid_tool_arguments() {
        let app = setup_test_app(MockSshClientTrait::new());
        let response = post_json(
            app,
            CALL_TOOL_PATH,
            serde_json::json!({
                "method": "call_tool",
                "id": "req-invalid-params",
                "params": {
                    "arguments": { "args": "world" }
                }
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = parse_json_body(response).await;
        assert_eq!(body["error"]["code"], 400);
        assert_eq!(body["error"]["message"], "Invalid tool arguments");
    }

    #[tokio::test]
    async fn test_call_tool_missing_args() {
        let app = setup_test_app(MockSshClientTrait::new());
        let response = post_json(
            app,
            CALL_TOOL_PATH,
            serde_json::json!({
                "method": "call_tool",
                "id": 2,
                "params": {
                    "name": "just_hello",
                    "arguments": {}
                }
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = parse_json_body(response).await;
        assert_eq!(body["error"]["code"], 400);
        assert_eq!(body["error"]["message"], "Missing 'args' in arguments");
    }
}
