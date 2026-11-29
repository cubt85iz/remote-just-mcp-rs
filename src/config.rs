use secrecy::SecretString;
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("Missing environment variable: {0}")]
    MissingVar(String),
    #[error("Invalid value for {0}: {1}")]
    InvalidValue(String, String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SSHHost(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SSHUser(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SSHKeyPath(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDir(pub String);

macro_rules! impl_string_newtype {
    ($($t:ty),+ $(,)?) => {
        $(
            impl From<String> for $t {
                fn from(s: String) -> Self {
                    Self(s)
                }
            }

            impl From<&str> for $t {
                fn from(s: &str) -> Self {
                    Self(s.to_string())
                }
            }
        )+
    };
}

impl_string_newtype!(SSHHost, SSHUser, SSHKeyPath, RemoteDir);

#[derive(Debug)]
pub struct Config {
    pub ssh_host: SSHHost,
    pub ssh_user: SSHUser,
    pub ssh_key_path: SSHKeyPath,
    pub ssh_port: u16,
    pub remote_working_dir: RemoteDir,
    pub mcp_api_key: SecretString,
    pub port: u16,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_vars(std::env::vars())
    }

    fn from_env_vars<I, K, V>(vars: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: AsRef<str>,
    {
        let env_map: HashMap<String, String> = vars
            .into_iter()
            .map(|(k, v)| (k.as_ref().to_string(), v.as_ref().to_string()))
            .collect();

        Ok(Self {
            ssh_host: require_var(&env_map, "SSH_HOST")?.into(),
            ssh_user: require_var(&env_map, "SSH_USER")?.into(),
            ssh_key_path: require_var(&env_map, "SSH_KEY_PATH")?.into(),
            ssh_port: parse_port(&env_map, "SSH_PORT", "22")?,
            remote_working_dir: optional_var(&env_map, "REMOTE_WORKING_DIR", ".").into(),
            mcp_api_key: require_var(&env_map, "MCP_API_KEY")?.into(),
            port: parse_port(&env_map, "PORT", "8000")?,
        })
    }
}

fn require_var(env: &HashMap<String, String>, key: &str) -> Result<String, ConfigError> {
    env.get(key)
        .cloned()
        .ok_or_else(|| ConfigError::MissingVar(key.to_string()))
}

fn optional_var<'a>(env: &'a HashMap<String, String>, key: &str, default: &'a str) -> &'a str {
    env.get(key).map(String::as_str).unwrap_or(default)
}

fn parse_port(env: &HashMap<String, String>, key: &str, default: &str) -> Result<u16, ConfigError> {
    let raw = optional_var(env, key, default);
    raw.parse::<u16>()
        .map_err(|err| ConfigError::InvalidValue(key.to_string(), err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrecy::ExposeSecret;

    fn setup_required_vars() -> Vec<(String, String)> {
        vec![
            ("SSH_HOST".to_string(), "127.0.0.1".to_string()),
            ("SSH_USER".to_string(), "tester".to_string()),
            (
                "SSH_KEY_PATH".to_string(),
                "/home/tester/.ssh/id_rsa".to_string(),
            ),
            ("MCP_API_KEY".to_string(), "super-secret-key".to_string()),
        ]
    }

    #[test]
    fn test_config_success_all_vars() {
        let mut fake_env = setup_required_vars();
        fake_env.extend([
            ("SSH_PORT".to_string(), "2222".to_string()),
            ("REMOTE_WORKING_DIR".to_string(), "/var/www".to_string()),
            ("PORT".to_string(), "9000".to_string()),
        ]);

        let config = Config::from_env_vars(fake_env).expect("Should load config");

        assert_eq!(config.ssh_host, SSHHost::from("127.0.0.1"));
        assert_eq!(config.ssh_user, SSHUser::from("tester"));
        assert_eq!(
            config.ssh_key_path,
            SSHKeyPath::from("/home/tester/.ssh/id_rsa")
        );
        assert_eq!(config.ssh_port, 2222);
        assert_eq!(config.remote_working_dir, RemoteDir::from("/var/www"));
        assert_eq!(config.mcp_api_key.expose_secret(), "super-secret-key");
        assert_eq!(config.port, 9000);
    }

    #[test]
    fn test_config_success_defaults() {
        let config =
            Config::from_env_vars(setup_required_vars()).expect("Should load config with defaults");

        assert_eq!(config.ssh_port, 22);
        assert_eq!(config.remote_working_dir, RemoteDir::from("."));
        assert_eq!(config.port, 8000);
    }

    fn assert_missing_required_var(missing_key: &str) {
        let fake_env: Vec<(String, String)> = setup_required_vars()
            .into_iter()
            .filter(|(k, _)| *k != missing_key)
            .collect();

        let result = Config::from_env_vars(fake_env);
        assert!(matches!(
            result,
            Err(ConfigError::MissingVar(ref var)) if var == missing_key
        ));
    }

    #[test]
    fn test_config_missing_ssh_host() {
        assert_missing_required_var("SSH_HOST");
    }

    #[test]
    fn test_config_missing_ssh_user() {
        assert_missing_required_var("SSH_USER");
    }

    #[test]
    fn test_config_missing_ssh_key_path() {
        assert_missing_required_var("SSH_KEY_PATH");
    }

    #[test]
    fn test_config_missing_mcp_api_key() {
        assert_missing_required_var("MCP_API_KEY");
    }

    #[test]
    fn test_config_invalid_port() {
        let mut fake_env = setup_required_vars();
        fake_env.extend([("PORT".to_string(), "not-a-number".to_string())]);

        let result = Config::from_env_vars(fake_env);
        assert!(matches!(
            result,
            Err(ConfigError::InvalidValue(ref var, _)) if var == "PORT"
        ));
    }

    #[test]
    fn test_config_invalid_ssh_port() {
        let mut fake_env = setup_required_vars();
        fake_env.extend([("SSH_PORT".to_string(), "70000".to_string())]);

        let result = Config::from_env_vars(fake_env);
        assert!(matches!(
            result,
            Err(ConfigError::InvalidValue(ref var, _)) if var == "SSH_PORT"
        ));
    }

    #[test]
    fn test_newtypes_from_str() {
        assert_eq!(
            SSHHost::from("host.example.com"),
            SSHHost("host.example.com".to_string())
        );
        assert_eq!(SSHUser::from("deploy"), SSHUser("deploy".to_string()));
        assert_eq!(
            SSHKeyPath::from("~/.ssh/id_ed25519"),
            SSHKeyPath("~/.ssh/id_ed25519".to_string())
        );
        assert_eq!(
            RemoteDir::from("/srv/project"),
            RemoteDir("/srv/project".to_string())
        );
    }
}
