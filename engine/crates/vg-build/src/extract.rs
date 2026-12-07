use vg_model::{Extraction, GraphExtraction, RuleExtraction, make_graph_schema, make_rule_schema};

use crate::BuildError;

pub trait ChatModel {
    fn complete_json(
        &self,
        system: &str,
        user: &str,
        schema: &serde_json::Value,
    ) -> Result<String, BuildError>;
}

const GRAPH_SYSTEM: &str = r#"You extract the terms and relations of a project from one of its documents. Answer with JSON only. Use only what the text says.

terms: the things the project names: services, tools, commands, files, teams, data stores, concepts with a name of their own. A section heading, a common word and a step of an instruction are not terms.
- name: the term as written in the text.
- aliases: other forms of the same term in the text, for example the Korean and the English form. Put both forms into ONE term.
- parent: the name of the broader term, or "".
- quote: one whole sentence copied exactly from the text that says something about the term. Never a heading.

relations: what a sentence of the text says about two terms. Go through the text sentence by sentence and give every relation a sentence states. One sentence can state several relations.
- subject, object: names of terms from the terms list. predicate: a short verb phrase taken from the sentence, such as "uses", "owns", "writes" or "runs on".
- quote: the whole sentence that states the relation, copied exactly, character by character. Never empty and never a heading.
- When no single sentence states a relation, leave the relation out. Do not connect a term to the topic of the document just because it appears there.

Example text: "billing-api는 PostgreSQL을 쓴다. 결제팀이 billing-api를 맡는다."
Example relations: [{"subject":"billing-api","predicate":"uses","object":"PostgreSQL","quote":"billing-api는 PostgreSQL을 쓴다."},{"subject":"결제팀","predicate":"owns","object":"billing-api","quote":"결제팀이 billing-api를 맡는다."}]

Return empty lists when the text has nothing of a kind."#;

const RULE_SYSTEM: &str = r#"You extract rules from a project document. Answer with JSON only. Use only what the text says.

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

Return an empty list when the text states no rule. Most texts state none."#;

pub fn extract(model: &dyn ChatModel, chunk: &str) -> Result<Extraction, BuildError> {
    let graph: GraphExtraction = ask(model, GRAPH_SYSTEM, chunk, &make_graph_schema())?;
    let rules: RuleExtraction = ask(model, RULE_SYSTEM, chunk, &make_rule_schema())?;
    Ok(Extraction {
        terms: graph.terms,
        relations: graph.relations,
        rules: rules.rules,
    })
}

fn ask<T: serde::de::DeserializeOwned>(
    model: &dyn ChatModel,
    system: &str,
    chunk: &str,
    schema: &serde_json::Value,
) -> Result<T, BuildError> {
    let answer = model.complete_json(system, chunk, schema)?;
    serde_json::from_str(&answer).map_err(|err| BuildError::BadModelOutput(err.to_string()))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct RecordingChat {
        asked: RefCell<Vec<(bool, Vec<String>)>>,
    }

    impl ChatModel for RecordingChat {
        fn complete_json(
            &self,
            system: &str,
            _: &str,
            schema: &serde_json::Value,
        ) -> Result<String, BuildError> {
            let parts = schema["properties"]
                .as_object()
                .map(|properties| properties.keys().cloned().collect())
                .unwrap_or_default();
            self.asked
                .borrow_mut()
                .push((system.contains("blocked_example"), parts));
            Ok(r#"{"terms":[{"name":"vg","aliases":[],"parent":"","quote":"vg checks commands."}],"relations":[],"rules":[]}"#.into())
        }
    }

    #[test]
    fn a_chunk_is_asked_for_its_graph_and_for_its_rules_in_two_separate_requests() {
        let chat = RecordingChat {
            asked: RefCell::new(Vec::new()),
        };
        let extraction = extract(&chat, "vg checks commands.").unwrap();

        assert_eq!(
            *chat.asked.borrow(),
            [
                (false, vec!["terms".to_owned(), "relations".to_owned()]),
                (true, vec!["rules".to_owned()]),
            ]
        );
        assert_eq!(extraction.terms.len(), 1);
        assert!(extraction.rules.is_empty());
    }
}
