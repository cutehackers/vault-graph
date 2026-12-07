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

fn make_agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(timeout)
        .max_idle_connections(0)
        .build()
}

#[derive(Debug, Clone)]
pub struct HttpChatModel {
    agent: ureq::Agent,
    url: String,
    model: String,
}

impl HttpChatModel {
    #[must_use]
    pub fn make(base_url: &str, model: &str, timeout: Duration) -> Self {
        Self {
            agent: make_agent(timeout),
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

#[derive(Debug, Clone)]
pub struct HttpEmbedder {
    agent: ureq::Agent,
    url: String,
    model: String,
}

impl HttpEmbedder {
    pub const BATCH: usize = 32;

    #[must_use]
    pub fn make(base_url: &str, model: &str, timeout: Duration) -> Self {
        Self {
            agent: make_agent(timeout),
            url: format!("{}/v1/embeddings", base_url.trim_end_matches('/')),
            model: model.to_owned(),
        }
    }
}

impl Embedder for HttpEmbedder {
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, BuildError> {
        let mut out = Vec::with_capacity(texts.len());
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

pub fn list_served_models(base_url: &str, timeout: Duration) -> Result<Vec<String>, BuildError> {
    let url = format!("{}/v1/models", base_url.trim_end_matches('/'));
    let fail = |message: String| BuildError::Server {
        url: url.clone(),
        message,
    };
    let answer = make_agent(timeout)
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
