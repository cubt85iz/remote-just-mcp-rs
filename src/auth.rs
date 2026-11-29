use axum::{
    extract::{FromRef, FromRequestParts},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use secrecy::ExposeSecret;
use std::sync::Arc;
use subtle::ConstantTimeEq;

const API_KEY_HEADER: &str = "X-MCP-API-Key";

pub struct ApiKey;

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("Missing API Key")]
    Missing,
    #[error("Invalid API Key")]
    Invalid,
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let status = StatusCode::UNAUTHORIZED;
        (status, self.to_string()).into_response()
    }
}

impl FromRef<crate::AppState> for Arc<crate::config::Config> {
    fn from_ref(state: &crate::AppState) -> Self {
        state.config.clone()
    }
}

#[axum::async_trait]
impl<S> FromRequestParts<S> for ApiKey
where
    Arc<crate::AppState>: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = AuthError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Some(raw_header) = parts.headers.get(API_KEY_HEADER) else {
            return Err(AuthError::Missing);
        };
        let Ok(provided_key) = raw_header.to_str() else {
            return Err(AuthError::Invalid);
        };

        let app_state = Arc::<crate::AppState>::from_ref(state);
        let expected_key = app_state.config.mcp_api_key.expose_secret();

        if is_valid_key(provided_key.as_bytes(), expected_key.as_bytes()) {
            Ok(ApiKey)
        } else {
            Err(AuthError::Invalid)
        }
    }
}

fn is_valid_key(provided: &[u8], expected: &[u8]) -> bool {
    provided.len() == expected.len() && provided.ct_eq(expected).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, RemoteDir, SSHHost, SSHKeyPath, SSHUser};
    use crate::traits::MockSshClientTrait;
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode},
        routing::get,
    };
    use secrecy::SecretString;
    use std::sync::Arc;
    use tower::ServiceExt;

    fn setup_test_state(api_key: &str) -> Arc<crate::AppState> {
        let config = Arc::new(Config {
            ssh_host: SSHHost("localhost".into()),
            ssh_user: SSHUser("test".into()),
            ssh_key_path: SSHKeyPath("/tmp/id_rsa".into()),
            ssh_port: 22,
            remote_working_dir: RemoteDir(".".into()),
            mcp_api_key: SecretString::from(api_key.to_string()),
            port: 8000,
        });

        Arc::new(crate::AppState {
            config,
            ssh_client: Arc::new(MockSshClientTrait::new()),
        })
    }

    fn setup_test_router(api_key: &str) -> Router {
        let state = setup_test_state(api_key);
        Router::new()
            .route("/", get(|_key: ApiKey| async { "ok" }))
            .with_state(state)
    }

    async fn read_body_bytes(response: Response) -> Vec<u8> {
        axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec()
    }

    #[tokio::test]
    async fn test_api_key_valid_allows_handler() {
        let api_key = "secret-123";
        let app = setup_test_router(api_key);

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(API_KEY_HEADER, api_key)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn test_api_key_missing_returns_unauthorized_body() {
        let app = setup_test_router("secret-123");

        let response = app
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(read_body_bytes(response).await, b"Missing API Key");
    }

    #[tokio::test]
    async fn test_api_key_invalid_returns_unauthorized_body() {
        let app = setup_test_router("secret-123");

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(API_KEY_HEADER, "wrong-key")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(read_body_bytes(response).await, b"Invalid API Key");
    }

    #[tokio::test]
    async fn test_api_key_non_utf8_returns_invalid_unauthorized() {
        let app = setup_test_router("secret-123");

        let non_utf8_value = axum::http::HeaderValue::from_bytes(&[0xff, 0xfe]).unwrap();
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(API_KEY_HEADER, non_utf8_value)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(read_body_bytes(response).await, b"Invalid API Key");
    }
}
