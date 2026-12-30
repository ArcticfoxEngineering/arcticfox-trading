use serde::Deserialize;
use std::{fmt, path::Path};

#[derive(Clone, Default, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl From<String> for Secret {
    fn from(s: String) -> Self {
        Secret(s)
    }
}

impl Secret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
    #[default]
    Test,
    Live,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Rithmic {
    pub user: String,
    pub password: Secret,
    pub system: String,
    pub uri: String,
    pub app_name: String,
    pub app_version: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub environment: Environment,
    pub allow_live: bool,
    pub rithmic: Rithmic,
    pub risk: crate::risk::RiskConfig,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("read {0}: {1}")]
    Io(String, std::io::Error),
    #[error("parse config: {0}")]
    Parse(String),
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let mut cfg = match std::fs::read_to_string(path) {
            Ok(s) => toml::from_str(&s).map_err(|e: toml::de::Error| ConfigError::Parse(format!("{} (at byte {})", e.message(), e.span().map_or(0, |s| s.start))))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
            Err(e) => return Err(ConfigError::Io(path.display().to_string(), e)),
        };
        cfg.apply_env(|k| std::env::var(k).ok());
        Ok(cfg)
    }

    pub fn apply_env(&mut self, get: impl Fn(&str) -> Option<String>) {
        let r = &mut self.rithmic;
        if let Some(v) = get("RITHMIC_USER") { r.user = v; }
        if let Some(v) = get("RITHMIC_PASSWORD") { r.password = Secret(v); }
        if let Some(v) = get("RITHMIC_SYSTEM") { r.system = v; }
        if let Some(v) = get("RITHMIC_URI") { r.uri = v; }
        if let Some(v) = get("RITHMIC_APP_NAME") { r.app_name = v; }
        if let Some(v) = get("RITHMIC_APP_VERSION") { r.app_version = v; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_overrides_file() {
        let mut c: Config = toml::from_str("[rithmic]\nuser = \"file\"\nsystem = \"S\"").unwrap();
        c.apply_env(|k| (k == "RITHMIC_USER").then(|| "env".to_string()));
        assert_eq!(c.rithmic.user, "env");
        assert_eq!(c.rithmic.system, "S");
    }

    #[test]
    fn secret_debug_is_masked() {
        let c: Config = toml::from_str("[rithmic]\npassword = \"hunter2\"").unwrap();
        let s = format!("{c:?}");
        assert!(!s.contains("hunter2") && s.contains("***"));
        assert_eq!(c.rithmic.password.expose(), "hunter2");
    }

    #[test]
    fn a_mistake_in_the_file_does_not_show_the_password() {
        let p = std::env::temp_dir().join(format!("af-config-{}.toml", std::process::id()));
        std::fs::write(&p, "[rithmic]\npassword = \"hunter2\nuser = 1").unwrap();
        let e = Config::load(&p).unwrap_err();
        std::fs::remove_file(&p).unwrap();
        assert!(!format!("{e} {e:?}").contains("hunter2"), "{e}");
    }
    #[test]
    fn defaults_are_safe() {
        let c = Config::load(Path::new("does-not-exist.toml")).unwrap();
        assert_eq!(c.environment, Environment::Test);
        assert!(!c.allow_live);
    }

    #[test]
    fn example_config_parses() {
        let s = include_str!("../../../config.example.toml");
        let c: Config = toml::from_str(s).unwrap();
        assert_eq!(c.environment, Environment::Test);
    }
}
