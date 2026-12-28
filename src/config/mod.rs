//! Configuration from environment variables, with defaults.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    pub port: String,
    pub database_url: String,
    pub external_service_url: String,
    pub external_service_timeout: Duration,
    pub enable_pprof: bool,
    pub enable_swagger: bool,
}

impl Config {
    /// Loads the configuration from the process environment.
    pub fn load() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Loads from an arbitrary source. An empty value counts as unset.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let get = |key: &str, default: &str| {
            lookup(key)
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| default.to_owned())
        };

        Self {
            port: get("PORT", "8080"),
            database_url: get(
                "DATABASE_URL",
                "postgres://postgres:postgres@localhost:5432/cugrader?sslmode=disable",
            ),
            external_service_url: get("EXTERNAL_SERVICE_URL", "http://localhost:8081"),
            external_service_timeout: Duration::from_secs(5),
            enable_pprof: true,
            enable_swagger: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_values_fall_back_to_defaults() {
        let cfg = Config::from_lookup(|_| Some(String::new()));
        assert_eq!(cfg.port, "8080");
        assert_eq!(cfg.external_service_url, "http://localhost:8081");
        assert!(cfg.database_url.starts_with("postgres://"));
    }

    #[test]
    fn set_values_win() {
        let cfg = Config::from_lookup(|key| (key == "PORT").then(|| "9000".to_owned()));
        assert_eq!(cfg.port, "9000");
        assert_eq!(cfg.external_service_timeout, Duration::from_secs(5));
    }
}
