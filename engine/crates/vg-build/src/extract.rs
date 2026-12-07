use vg_model::{Extraction, extraction_schema};

use crate::BuildError;

/// A generative model that answers in a forced JSON shape.
pub trait ChatModel {
    /// Sends one request and returns the text of the answer, which must be
    /// JSON that follows `schema`.
    ///
    /// # Errors
    /// Fails when the model server fails.
    fn complete_json(
        &self,
        system: &str,
        user: &str,
        schema: &serde_json::Value,
    ) -> Result<String, BuildError>;
}

/// The model does not see the JSON schema itself: the server only uses it to
/// constrain the output. So the prompt explains every field and shows one example.
const SYSTEM: &str = r#"You extract an ontology from a project document. Answer with JSON only. Use only what the text says.

concepts: the terms of the project.
- name: the term as written in the text.
- aliases: other forms of the same term in the text, for example the Korean and the English form. Put both forms into ONE concept.
- parent: the name of the broader concept, or "".
- quote: words copied exactly from the text.

relations: how two concepts relate.
- subject, object: concept names. predicate: a short verb such as "uses" or "is part of".
- quote: words copied exactly from the text.

rules: only statements that forbid or restrict something an AI coding agent could do with a tool. Permissions and descriptions are not rules.
- statement: the rule as one full sentence in the language of the text.
- quote: the sentence copied exactly from the text.
- action_name: a short English name of the action, for example "git force push".
- tool: the agent tool that performs the action. "Bash" for shell commands, "Edit" or "Write" for file changes.
- field: the input field of that tool to inspect. "command" for Bash, "file_path" for Edit and Write.
- pattern: a regular expression that matches the content of that field when the action happens. For Bash it must begin with the name of the command, for example "git\\s+push", because it is matched where a command starts. Capture the part the rule talks about with a named group.
- constraint: "never" when the action is always forbidden, "param_not_in" when it is forbidden for some values of a named group, "param_in" when it is allowed only for some values.
- param: the name of that named group, or "" for "never".
- values: the forbidden or allowed values, or [] for "never".
- blocked_example: one realistic content of that field which the rule must block. The pattern must match it.
- allowed_example: a similar content of that field which must stay allowed, or "".
- alternative: what the text says to do instead, as one sentence in the language of the text, or "" when the text names nothing.

Example text: "production 데이터베이스에는 DROP TABLE을 실행하지 않는다. 검토를 거친 마이그레이션을 쓴다."
Example rule: {"statement":"production 데이터베이스에는 DROP TABLE을 실행하지 않는다.","quote":"production 데이터베이스에는 DROP TABLE을 실행하지 않는다.","action_name":"drop table","tool":"Bash","field":"command","pattern":"psql\\s+.*-d\\s+(?P<database>\\S+).*DROP\\s+TABLE","constraint":"param_not_in","param":"database","values":["production"],"blocked_example":"psql -d production -c 'DROP TABLE users'","allowed_example":"psql -d staging -c 'DROP TABLE users'","alternative":"검토를 거친 마이그레이션을 쓴다."}

Return empty lists when the text has nothing of a kind."#;

/// Stage 2: asks the generative model once for everything in a chunk.
///
/// The JSON schema generated from [`Extraction`] is attached to the request,
/// and the answer is parsed into the same type again, so a server that
/// ignores the schema is caught here.
///
/// # Errors
/// Fails when the server fails or the answer does not match the schema.
pub fn extract(model: &dyn ChatModel, chunk: &str) -> Result<Extraction, BuildError> {
    let answer = model.complete_json(SYSTEM, chunk, &extraction_schema())?;
    serde_json::from_str(&answer).map_err(|err| BuildError::BadModelOutput(err.to_string()))
}
