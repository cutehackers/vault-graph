use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{Value, json};

use crate::BuildError;

const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;

pub(crate) struct LocalModelClient {
    pub(crate) base_url: String,
    pub(crate) model: String,
    pub(crate) api_key: Option<String>,
    pub(crate) timeout_seconds: u64,
}

struct ParsedHttpUrl {
    host: String,
    port: u16,
    base_path: String,
}

fn parse_http_url(raw: &str) -> Result<ParsedHttpUrl, BuildError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.starts_with("https://") {
        return Err(BuildError::Extraction(
            "HTTPS endpoints are not supported by the built-in local extractor; use a local http:// server or submit proposals via --from-proposals"
                .to_owned(),
        ));
    }
    let rest = trimmed.strip_prefix("http://").ok_or_else(|| {
        BuildError::Extraction(format!("expected http:// URL for --base-url, got `{raw}`"))
    })?;
    let (authority, base_path) = match rest.find('/') {
        Some(index) => (
            &rest[..index],
            rest[index..].trim_end_matches('/').to_owned(),
        ),
        None => (rest, String::new()),
    };
    if authority.is_empty() {
        return Err(BuildError::Extraction(format!(
            "missing host in --base-url `{raw}`"
        )));
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((ip, tail)) = bracketed.split_once(']') else {
            return Err(BuildError::Extraction(format!(
                "invalid IPv6 host in `{raw}`"
            )));
        };
        let port = if let Some(port_text) = tail.strip_prefix(':') {
            port_text
                .parse::<u16>()
                .map_err(|_| BuildError::Extraction(format!("invalid port in `{raw}`")))?
        } else if tail.is_empty() {
            80
        } else {
            return Err(BuildError::Extraction(format!(
                "invalid authority in `{raw}`"
            )));
        };
        (format!("[{ip}]"), port)
    } else if let Some((name, port_text)) = authority.rsplit_once(':') {
        let port = port_text
            .parse::<u16>()
            .map_err(|_| BuildError::Extraction(format!("invalid port in `{raw}`")))?;
        (name.to_owned(), port)
    } else {
        (authority.to_owned(), 80)
    };
    if host.is_empty() {
        return Err(BuildError::Extraction(format!("missing host in `{raw}`")));
    }
    Ok(ParsedHttpUrl {
        host,
        port,
        base_path,
    })
}

fn read_chunked_body<R: std::io::BufRead>(reader: &mut R) -> Result<Vec<u8>, BuildError> {
    let mut out = Vec::new();
    let mut is_terminated = false;
    loop {
        let mut size_line = String::new();
        let read = reader
            .read_line(&mut size_line)
            .map_err(|err| BuildError::Extraction(format!("failed reading chunk size: {err}")))?;
        if read == 0 {
            break;
        }
        let hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex, 16)
            .map_err(|err| BuildError::Extraction(format!("invalid chunk size `{hex}`: {err}")))?;
        if size == 0 {
            is_terminated = true;
            let mut trailer = String::new();
            loop {
                trailer.clear();
                let n = reader.read_line(&mut trailer).unwrap_or(0);
                if n == 0 || trailer.trim().is_empty() {
                    break;
                }
            }
            break;
        }
        if out.len().saturating_add(size) > MAX_RESPONSE_BYTES {
            return Err(BuildError::Extraction(format!(
                "model server response exceeds maximum of {MAX_RESPONSE_BYTES} bytes"
            )));
        }
        let mut chunk = vec![0u8; size];
        reader
            .read_exact(&mut chunk)
            .map_err(|err| BuildError::Extraction(format!("failed reading chunk body: {err}")))?;
        out.extend_from_slice(&chunk);
        let mut crlf = String::new();
        let _ = reader.read_line(&mut crlf);
    }
    if !is_terminated {
        return Err(BuildError::Extraction(
            "unexpected EOF before terminating chunk".to_owned(),
        ));
    }
    Ok(out)
}

impl LocalModelClient {
    pub(crate) fn post_chat_completion(
        &self,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<String, BuildError> {
        let parsed = parse_http_url(&self.base_url)?;
        let path = if parsed.base_path.is_empty() {
            String::from("/v1/chat/completions")
        } else if parsed.base_path.ends_with("/chat/completions") {
            parsed.base_path.clone()
        } else {
            format!("{}/chat/completions", parsed.base_path)
        };
        let address = format!("{}:{}", parsed.host, parsed.port);
        let mut stream = TcpStream::connect(&address).map_err(|err| {
            BuildError::Extraction(format!("cannot connect to model server `{address}`: {err}"))
        })?;
        let timeout = Some(Duration::from_secs(self.timeout_seconds.max(1)));
        let _ = stream.set_read_timeout(timeout);
        let _ = stream.set_write_timeout(timeout);

        let payload = json!({
            "model": self.model,
            "temperature": 0.0,
            "response_format": { "type": "json_object" },
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt },
            ],
        })
        .to_string();

        let mut request = format!(
            "POST {path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            payload.len()
        );
        if let Some(key) = self
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            request.push_str(&format!("Authorization: Bearer {key}\r\n"));
        }
        request.push_str("\r\n");
        request.push_str(&payload);

        stream
            .write_all(request.as_bytes())
            .and_then(|()| stream.flush())
            .map_err(|err| {
                BuildError::Extraction(format!("failed sending request to `{address}`: {err}"))
            })?;

        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).map_err(|err| {
            BuildError::Extraction(format!("failed reading status from `{address}`: {err}"))
        })?;
        let status_code = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|part| part.parse::<u16>().ok())
            .ok_or_else(|| {
                BuildError::Extraction(format!(
                    "invalid HTTP status from `{address}`: {}",
                    status_line.trim()
                ))
            })?;

        let mut content_length: Option<usize> = None;
        let mut is_chunked = false;
        loop {
            let mut header_line = String::new();
            let n = reader.read_line(&mut header_line).map_err(|err| {
                BuildError::Extraction(format!("failed reading headers from `{address}`: {err}"))
            })?;
            if n == 0 || header_line.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header_line.split_once(':') {
                let lower = name.trim().to_ascii_lowercase();
                let clean_value = value.trim();
                if lower == "content-length" {
                    content_length = clean_value.parse::<usize>().ok();
                } else if lower == "transfer-encoding"
                    && clean_value.to_ascii_lowercase().contains("chunked")
                {
                    is_chunked = true;
                }
            }
        }

        let body_bytes = if is_chunked {
            read_chunked_body(&mut reader)?
        } else if let Some(len) = content_length {
            if len > MAX_RESPONSE_BYTES {
                return Err(BuildError::Extraction(format!(
                    "model server Content-Length {len} exceeds maximum of {MAX_RESPONSE_BYTES} bytes"
                )));
            }
            let mut buf = vec![0u8; len];
            reader.read_exact(&mut buf).map_err(|err| {
                BuildError::Extraction(format!("failed reading response body: {err}"))
            })?;
            buf
        } else {
            let mut buf = Vec::new();
            reader
                .take((MAX_RESPONSE_BYTES + 1) as u64)
                .read_to_end(&mut buf)
                .map_err(|err| {
                    BuildError::Extraction(format!("failed reading response body: {err}"))
                })?;
            if buf.len() > MAX_RESPONSE_BYTES {
                return Err(BuildError::Extraction(format!(
                    "model server response exceeds maximum of {MAX_RESPONSE_BYTES} bytes"
                )));
            }
            buf
        };

        let body_text = String::from_utf8(body_bytes).map_err(|err| {
            BuildError::Extraction(format!("model server response is not UTF-8: {err}"))
        })?;
        if !(200..300).contains(&status_code) {
            let snippet: String = body_text.chars().take(240).collect();
            return Err(BuildError::Extraction(format!(
                "model server returned HTTP {status_code}: {snippet}"
            )));
        }

        let parsed_json: Value = serde_json::from_str(&body_text).map_err(|err| {
            BuildError::Extraction(format!("model server did not return JSON: {err}"))
        })?;
        let content = parsed_json["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| {
                BuildError::Extraction(
                    "model server response missing choices[0].message.content".to_owned(),
                )
            })?;
        Ok(content.to_owned())
    }
}
