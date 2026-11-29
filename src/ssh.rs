use crate::config::{RemoteDir, SSHHost, SSHKeyPath, SSHUser};
use regex::Regex;
use ssh2::Session;
use std::borrow::Cow;
use std::fmt::Write as _;
use std::io::Read;
use std::net::TcpStream;
use std::path::Path;
use std::sync::OnceLock;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum SshError {
    #[error("IO Error: {0}")]
    Io(#[from] std::io::Error),
    #[error("SSH Error: {0}")]
    Ssh(#[from] ssh2::Error),
    #[error("Command failed: {0}")]
    CommandFailed(String),
}

static RECIPE_PATTERN: OnceLock<Regex> = OnceLock::new();
static NAME_PATTERN: OnceLock<Regex> = OnceLock::new();

#[derive(Debug, PartialEq)]
pub struct Recipe {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct SSHClient {
    host: SSHHost,
    user: SSHUser,
    key_path: SSHKeyPath,
    port: u16,
    working_dir: RemoteDir,
}

fn name_pattern() -> &'static Regex {
    NAME_PATTERN
        .get_or_init(|| Regex::new(r"^[a-zA-Z0-9\-_]+$").expect("Invalid name regex pattern"))
}

fn recipe_pattern() -> &'static Regex {
    RECIPE_PATTERN.get_or_init(|| {
        Regex::new(r"(?m)^([a-zA-Z0-9\-_]+)\s*:[ \t]*(.*)$").expect("Invalid recipe regex pattern")
    })
}

impl SSHClient {
    pub fn new(
        host: SSHHost,
        user: SSHUser,
        key_path: SSHKeyPath,
        port: u16,
        working_dir: RemoteDir,
    ) -> Self {
        Self {
            host,
            user,
            key_path,
            port,
            working_dir,
        }
    }

    fn connect(&self) -> Result<Session, SshError> {
        let addr = format!("{}:{}", self.host.0, self.port);
        let tcp = TcpStream::connect(addr)?;
        let mut sess = Session::new()?;
        sess.set_tcp_stream(tcp);
        sess.handshake()?;
        sess.userauth_pubkey_file(&self.user.0, None, Path::new(&self.key_path.0), None)?;
        Ok(sess)
    }

    fn exec_command(&self, cmd: &str) -> Result<String, SshError> {
        let sess = self.connect()?;
        let mut channel = sess.channel_session()?;
        channel.exec(cmd)?;

        let mut output = String::new();
        channel.read_to_string(&mut output)?;
        Ok(output)
    }

    pub fn discover_recipes(&self) -> Result<Vec<Recipe>, SshError> {
        let escaped = shell_escape::escape(Cow::Borrowed(&self.working_dir.0));
        let cmd = format!("just --command-dir {escaped} --list");
        let output = self.exec_command(&cmd)?;

        Ok(Self::parse_recipes(&output))
    }

    pub fn run_recipe(&self, name: &str, args: &str) -> Result<String, SshError> {
        let cmd = Self::build_run_command(&self.working_dir.0, name, args)?;
        self.exec_command(&cmd)
    }

    fn build_run_command(working_dir: &str, name: &str, args: &str) -> Result<String, SshError> {
        // 1. Validate the recipe name, allowing only alphanumeric,
        // hyphens and underscores.
        if !name_pattern().is_match(name) {
            return Err(SshError::CommandFailed("Invalid recipe name".to_string()));
        }

        // 2. Tokenize the args string into individual arguments to prevent
        // command injection.
        let tokens = shell_words::split(args)
            .map_err(|_| SshError::CommandFailed("Invalid arguments syntax".to_string()))?;

        // 3. Escape each token and rebuild the command.
        let escaped_working_dir = shell_escape::escape(Cow::Borrowed(working_dir));
        let escaped_name = shell_escape::escape(Cow::Borrowed(name));
        let mut cmd = format!("just --command-dir {escaped_working_dir} {escaped_name}");

        for token in tokens {
            let escaped_token = shell_escape::escape(Cow::Borrowed(&token));
            write!(cmd, " {escaped_token}").unwrap();
        }

        Ok(cmd)
    }

    fn parse_recipes(output: &str) -> Vec<Recipe> {
        recipe_pattern()
            .captures_iter(output)
            .map(|cap| Recipe {
                name: cap[1].to_string(),
                description: cap[2].trim().to_string(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_recipes() {
        let input = "build: Builds the project\ntest: Runs tests\nclean: Cleans build artifacts";
        let recipes = SSHClient::parse_recipes(input);

        assert_eq!(
            recipes,
            vec![
                Recipe {
                    name: "build".to_string(),
                    description: "Builds the project".to_string(),
                },
                Recipe {
                    name: "test".to_string(),
                    description: "Runs tests".to_string(),
                },
                Recipe {
                    name: "clean".to_string(),
                    description: "Cleans build artifacts".to_string(),
                },
            ]
        );
    }

    #[test]
    fn test_parse_recipes_empty() {
        let recipes = SSHClient::parse_recipes("");
        assert!(recipes.is_empty());
    }

    #[test]
    fn test_build_run_command_valid() {
        let working_dir = "/tmp/project";
        let name = "build";
        let args = "release --verbose";

        let cmd = SSHClient::build_run_command(working_dir, name, args).unwrap();

        assert_eq!(
            cmd,
            "just --command-dir /tmp/project build release --verbose"
        );
    }

    #[test]
    fn test_build_run_command_invalid_name() {
        let result = SSHClient::build_run_command("/tmp", "invalid name!", "");
        assert!(
            matches!(result, Err(SshError::CommandFailed(msg)) if msg == "Invalid recipe name")
        );
    }

    #[test]
    fn test_build_run_command_invalid_args_syntax() {
        // Unclosed quote is invalid shell syntax
        let result = SSHClient::build_run_command("/tmp", "build", "arg='unclosed quote");
        assert!(
            matches!(result, Err(SshError::CommandFailed(msg)) if msg == "Invalid arguments syntax")
        );
    }

    #[test]
    fn test_build_run_command_with_complex_args() {
        let working_dir = "/app";
        let name = "deploy";
        let args = "env=prod --tag='v1.0.0'";

        let cmd = SSHClient::build_run_command(working_dir, name, args).unwrap();

        // Verify escaping of complex arguments
        assert!(cmd.contains("env=prod"));
        assert!(cmd.contains("--tag=v1.0.0"));
    }

    #[test]
    fn test_parse_recipes_empty_description_and_noise() {
        let input = r#"Available recipes:
    indented: ignored because of leading space
deploy:
build: Builds the project"#;

        let recipes = SSHClient::parse_recipes(input);

        assert_eq!(
            recipes,
            vec![
                Recipe {
                    name: "deploy".to_string(),
                    description: String::new(),
                },
                Recipe {
                    name: "build".to_string(),
                    description: "Builds the project".to_string(),
                },
            ]
        );
    }

    #[test]
    fn test_build_run_command_no_args() {
        let cmd = SSHClient::build_run_command("/srv/app", "lint", "").unwrap();
        assert_eq!(cmd, "just --command-dir /srv/app lint");
    }

    #[test]
    fn test_build_run_command_escapes_spaces_and_special_chars() {
        let cmd =
            SSHClient::build_run_command("/var/my app", "run-task_1", "msg='hello world'").unwrap();

        let expected_dir = shell_escape::escape(Cow::Borrowed("/var/my app"));
        let expected_arg = shell_escape::escape(Cow::Borrowed("msg=hello world"));
        assert!(cmd.contains(&format!(
            "--command-dir {expected_dir} run-task_1 {expected_arg}"
        )));
    }

    #[test]
    fn test_build_run_command_rejects_empty_name() {
        let result = SSHClient::build_run_command("/tmp", "", "");
        assert!(
            matches!(result, Err(SshError::CommandFailed(msg)) if msg == "Invalid recipe name")
        );
    }

    #[test]
    fn test_ssh_client_new() {
        let client = SSHClient::new(
            SSHHost("example.com".to_string()),
            SSHUser("deploy".to_string()),
            SSHKeyPath("/home/user/.ssh/id_ed25519".to_string()),
            2222,
            RemoteDir("/opt/service".to_string()),
        );

        assert_eq!(client.host.0, "example.com");
        assert_eq!(client.user.0, "deploy");
        assert_eq!(client.key_path.0, "/home/user/.ssh/id_ed25519");
        assert_eq!(client.port, 2222);
        assert_eq!(client.working_dir.0, "/opt/service");
    }
}
