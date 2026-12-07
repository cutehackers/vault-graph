use std::time::Duration;

use serde_json::{Value, json};

use crate::{BuildError, ChatModel, Embedder};

fn post(agent: &ureq::Agent, url: &str, body: &Value) -> Result<Value, BuildError> {
    let fail = |message: String| BuildError::Server {
        url: url.to_owned(),
        message,
    };
    let response = agent
        .post(url)
        .send_json(body)
        .map_err(|err| fail(err.to_string()))?;
    response
        .into_json::<Value>()
        .map_err(|err| fail(err.to_string()))
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(timeout).build()
}

/// A generative model behind an OpenAI-compatible address.
///
/// The request carries `response_format` of type `json_schema`. The default
/// server is `mlx-omni-server`, which enforces the schema.
#[derive(Debug, Clone)]
pub struct HttpChatModel {
    agent: ureq::Agent,
    url: String,
    model: String,
}

impl HttpChatModel {
    /// Makes a client for `base_url` (without `/v1`).
    #[must_use]
    pub fn new(base_url: &str, model: &str, timeout: Duration) -> Self {
        Self {
            agent: agent(timeout),
            url: format!("{}/v1/chat/completions", base_url.trim_end_matches('/')),
            model: model.to_owned(),
        }
    }
}

impl ChatModel for HttpChatModel {
    fn complete_json(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
    ) -> Result<String, BuildError> {
        let body = json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
            "temperature": 0,
            "max_tokens": 4096,
            "response_format": {
                "type": "json_schema",
                "json_schema": { "name": "extraction", "strict": true, "schema": schema },
            },
        });
        let answer = post(&self.agent, &self.url, &body)?;
        answer["choices"][0]["message"]["content"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| {
                BuildError::BadModelOutput(format!("no message content in the response: {answer}"))
            })
    }
}

/// An embedding model behind an OpenAI-compatible address.
#[derive(Debug, Clone)]
pub struct HttpEmbedder {
    agent: ureq::Agent,
    url: String,
    model: String,
}

impl HttpEmbedder {
    /// Texts per request.
    pub const BATCH: usize = 32;

    /// Makes a client for `base_url` (without `/v1`).
    #[must_use]
    pub fn new(base_url: &str, model: &str, timeout: Duration) -> Self {
        Self {
            agent: agent(timeout),
            url: format!("{}/v1/embeddings", base_url.trim_end_matches('/')),
            model: model.to_owned(),
        }
    }
}

impl Embedder for HttpEmbedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError> {
        let mut out = Vec::with_capacity(texts.len());
        // A large document has many blocks. Small batches keep each request short.
        for batch in texts.chunks(Self::BATCH) {
            let body = json!({ "model": self.model, "input": batch });
            let answer = post(&self.agent, &self.url, &body)?;
            let rows = answer["data"].as_array().ok_or_else(|| {
                BuildError::BadModelOutput(format!("no data in the response: {answer}"))
            })?;
            for row in rows {
                out.push(
                    serde_json::from_value::<Vec<f32>>(row["embedding"].clone())
                        .map_err(|err| BuildError::BadModelOutput(err.to_string()))?,
                );
            }
        }
        Ok(out)
    }
}

/// Asks the server which models it can serve. `vg doctor` uses this to tell
/// whether the server is up and has the configured models.
///
/// # Errors
/// Fails when the server cannot be reached or answers in an unknown shape.
pub fn served_models(base_url: &str, timeout: Duration) -> Result<Vec<String>, BuildError> {
    let url = format!("{}/v1/models", base_url.trim_end_matches('/'));
    let fail = |message: String| BuildError::Server {
        url: url.clone(),
        message,
    };
    let answer = agent(timeout)
        .get(&url)
        .call()
        .map_err(|err| fail(err.to_string()))?
        .into_json::<Value>()
        .map_err(|err| fail(err.to_string()))?;
    let rows = answer["data"]
        .as_array()
        .ok_or_else(|| BuildError::BadModelOutput(format!("no data in the response: {answer}")))?;
    Ok(rows
        .iter()
        .filter_map(|row| row["id"].as_str().map(str::to_owned))
        .collect())
}
