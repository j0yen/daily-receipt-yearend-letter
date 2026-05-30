//! Anthropic API client for the year-end letter.
//!
//! Uses `ureq` (synchronous) with prompt caching. The API base URL is
//! read from `ANTHROPIC_BASE_URL` (for testing) or defaults to the
//! Anthropic production endpoint.

use crate::prompt::AssembledPrompt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";
const API_VERSION: &str = "2023-06-01";
const DEFAULT_MODEL: &str = "claude-sonnet-4-6";
const MAX_TOKENS: u32 = 1024;
const BETA_HEADER: &str = "prompt-caching-2024-07-31";

/// Error returned by the API client.
#[derive(Debug)]
pub enum ApiError {
    /// HTTP or network error from ureq.
    Http(Box<ureq::Error>),
    /// JSON serialization/deserialization error.
    Json(serde_json::Error),
    /// The API returned a non-200 status.
    Status(u16, String),
    /// The response body did not contain usable text content.
    NoContent,
    /// Missing API key.
    NoApiKey,
    /// IO error reading response.
    Io(std::io::Error),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(e) => write!(f, "HTTP error: {e}"),
            Self::Json(e) => write!(f, "JSON error: {e}"),
            Self::Status(code, body) => write!(f, "API returned status {code}: {body}"),
            Self::NoContent => write!(f, "API response contained no text content"),
            Self::NoApiKey => write!(f, "ANTHROPIC_API_KEY not set"),
            Self::Io(e) => write!(f, "IO error reading response: {e}"),
        }
    }
}

impl std::error::Error for ApiError {}

/// The request body sent to the Anthropic messages API.
#[derive(Debug, Serialize)]
struct MessagesRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    system: &'a [crate::prompt::SystemBlock],
    messages: &'a [crate::prompt::Message],
}

/// Partial shape of the API response we care about.
#[derive(Debug, Deserialize)]
struct MessagesResponse {
    content: Vec<ContentBlock>,
}

#[derive(Debug, Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}

/// Extra metadata returned alongside the letter text.
#[derive(Debug, Clone)]
pub struct ApiMeta {
    /// Model ID that produced the response.
    pub model: String,
    /// Approximate input token count.
    pub input_tokens: u32,
    /// Approximate output token count.
    pub output_tokens: u32,
}

/// Call the Anthropic messages API and return the raw text response.
///
/// # Errors
///
/// Returns [`ApiError`] on network failure, bad status code, or missing content.
pub fn call(
    prompt: &AssembledPrompt,
    model_override: Option<&str>,
) -> Result<(String, ApiMeta), ApiError> {
    let api_key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| ApiError::NoApiKey)?;
    let base_url =
        std::env::var("ANTHROPIC_BASE_URL").unwrap_or_else(|_| DEFAULT_BASE_URL.to_owned());
    let url = format!("{base_url}/v1/messages");
    let model = model_override.unwrap_or(DEFAULT_MODEL);

    let request_body = MessagesRequest {
        model,
        max_tokens: MAX_TOKENS,
        system: &prompt.system,
        messages: &prompt.messages,
    };

    let body_json = serde_json::to_string(&request_body).map_err(ApiError::Json)?;

    let response = ureq::post(&url)
        .set("x-api-key", &api_key)
        .set("anthropic-version", API_VERSION)
        .set("anthropic-beta", BETA_HEADER)
        .set("content-type", "application/json")
        .send_string(&body_json)
        .map_err(|e| ApiError::Http(Box::new(e)))?;

    let status = response.status();
    let body = response
        .into_string()
        .map_err(ApiError::Io)?;

    if status != 200 {
        return Err(ApiError::Status(status, body));
    }

    let parsed: MessagesResponse = serde_json::from_str(&body).map_err(ApiError::Json)?;

    // Extract usage if present (best-effort).
    let meta = extract_meta(&body, model);

    let text = parsed
        .content
        .into_iter()
        .filter(|b| b.kind == "text")
        .filter_map(|b| b.text)
        .collect::<Vec<_>>()
        .join("\n\n");

    if text.is_empty() {
        return Err(ApiError::NoContent);
    }

    Ok((text, meta))
}

fn extract_meta(body: &str, model: &str) -> ApiMeta {
    #[derive(Deserialize)]
    struct UsageShape {
        usage: Option<HashMap<String, serde_json::Value>>,
        model: Option<String>,
    }
    let parsed: UsageShape = serde_json::from_str(body).unwrap_or(UsageShape {
        usage: None,
        model: None,
    });
    let input_tokens = parsed
        .usage
        .as_ref()
        .and_then(|u| u.get("input_tokens"))
        .and_then(serde_json::Value::as_u64)
        .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX));
    let output_tokens = parsed
        .usage
        .as_ref()
        .and_then(|u| u.get("output_tokens"))
        .and_then(serde_json::Value::as_u64)
        .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX));
    ApiMeta {
        model: parsed.model.unwrap_or_else(|| model.to_owned()),
        input_tokens,
        output_tokens,
    }
}
