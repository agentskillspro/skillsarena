use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub llm_provider: LlmProviderType,
    pub openai_api_key: Option<String>,
    pub anthropic_api_key: Option<String>,
    pub jwt_secret: String,
    pub server_host: String,
    pub server_port: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LlmProviderType {
    OpenAi,
    Anthropic,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url = env::var("DATABASE_URL")
            .map_err(|_| ConfigError::MissingEnv("DATABASE_URL"))?;

        let llm_provider = match env::var("LLM_PROVIDER")
            .unwrap_or_else(|_| "openai".to_string())
            .to_lowercase()
            .as_str()
        {
            "anthropic" => LlmProviderType::Anthropic,
            _ => LlmProviderType::OpenAi,
        };

        let openai_api_key = env::var("OPENAI_API_KEY").ok();
        let anthropic_api_key = env::var("ANTHROPIC_API_KEY").ok();

        // Validate that we have the required API key for the selected provider
        match llm_provider {
            LlmProviderType::OpenAi if openai_api_key.is_none() => {
                return Err(ConfigError::MissingEnv("OPENAI_API_KEY"));
            }
            LlmProviderType::Anthropic if anthropic_api_key.is_none() => {
                return Err(ConfigError::MissingEnv("ANTHROPIC_API_KEY"));
            }
            _ => {}
        }

        let jwt_secret = env::var("JWT_SECRET")
            .map_err(|_| ConfigError::MissingEnv("JWT_SECRET"))?;

        let server_host = env::var("SERVER_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let server_port = env::var("SERVER_PORT")
            .unwrap_or_else(|_| "3000".to_string())
            .parse()
            .map_err(|_| ConfigError::InvalidValue("SERVER_PORT"))?;

        Ok(Self {
            database_url,
            llm_provider,
            openai_api_key,
            anthropic_api_key,
            jwt_secret,
            server_host,
            server_port,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("Missing environment variable: {0}")]
    MissingEnv(&'static str),
    #[error("Invalid value for environment variable: {0}")]
    InvalidValue(&'static str),
}
