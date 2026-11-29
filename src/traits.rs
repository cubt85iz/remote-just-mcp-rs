use crate::ssh::{Recipe, SSHClient, SshError};
use async_trait::async_trait;
use mockall::automock;

/// Async interface for SSH recipe discovery and execution so unit tests can substitute a mock.
#[automock]
#[async_trait]
pub trait SshClientTrait: Send + Sync {
    async fn discover_recipes(&self) -> Result<Vec<Recipe>, SshError>;
    async fn run_recipe(&self, name: &str, args: &str) -> Result<String, SshError>;
}

async fn run_blocking<F, T>(task: F) -> Result<T, SshError>
where
    F: FnOnce() -> Result<T, SshError> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|err| SshError::CommandFailed(format!("Task join error: {err}")))?
}

/// Dispatches blocking [`SSHClient`] methods onto Tokio's blocking thread pool.
#[async_trait]
impl SshClientTrait for SSHClient {
    async fn discover_recipes(&self) -> Result<Vec<Recipe>, SshError> {
        let client = self.clone();
        run_blocking(move || client.discover_recipes()).await
    }

    async fn run_recipe(&self, name: &str, args: &str) -> Result<String, SshError> {
        let client = self.clone();
        let recipe_name = name.to_string();
        let recipe_args = args.to_string();

        run_blocking(move || client.run_recipe(&recipe_name, &recipe_args)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_run_blocking_returns_ok_value() {
        let result = run_blocking(|| Ok::<_, SshError>("recipe output".to_string())).await;
        assert_eq!(result.unwrap(), "recipe output");
    }

    #[tokio::test]
    async fn test_run_blocking_propagates_ssh_error() {
        let result: Result<String, SshError> =
            run_blocking(|| Err(SshError::CommandFailed("ssh failed".to_string()))).await;

        assert!(matches!(
            result,
            Err(SshError::CommandFailed(msg)) if msg == "ssh failed"
        ));
    }

    #[tokio::test]
    async fn test_run_blocking_maps_panic_to_command_failed() {
        let result: Result<(), SshError> = run_blocking(|| panic!("blocking task exploded")).await;

        assert!(matches!(
            result,
            Err(SshError::CommandFailed(msg)) if msg.starts_with("Task join error:")
        ));
    }
}
