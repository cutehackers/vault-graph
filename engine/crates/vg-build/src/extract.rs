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

const MISSED_SYSTEM: &str = r#"

The user message holds the text and then, after the line "ALREADY FOUND", the terms and relations an earlier pass found in it. Read the text again sentence by sentence. Return only the terms and relations of the text that are missing from the lists. Do not repeat an item that is already found. Return empty lists when nothing is missing."#;

fn list_found(chunk: &str, found: &GraphExtraction) -> String {
    let names: Vec<&str> = found.terms.iter().map(|term| term.name.as_str()).collect();
    let mut listed = format!(
        "{chunk}\n\nALREADY FOUND\nterms: {}\nrelations:",
        names.join(", ")
    );
    for relation in &found.relations {
        listed.push_str(&format!(
            "\n- {} | {} | {}",
            relation.subject, relation.predicate, relation.object
        ));
    }
    listed
}

fn add_missed(found: &mut GraphExtraction, more: GraphExtraction) {
    for term in more.terms {
        let name = term.name.to_lowercase();
        let is_known = found.terms.iter().any(|known| {
            known.name.to_lowercase() == name
                || known
                    .aliases
                    .iter()
                    .any(|alias| alias.to_lowercase() == name)
        });
        if !is_known {
            found.terms.push(term);
        }
    }
    for relation in more.relations {
        let ends = (
            relation.subject.to_lowercase(),
            relation.object.to_lowercase(),
        );
        let is_known = found
            .relations
            .iter()
            .any(|known| (known.subject.to_lowercase(), known.object.to_lowercase()) == ends);
        if !is_known {
            found.relations.push(relation);
        }
    }
}

fn ask_for_missed(
    model: &dyn ChatModel,
    chunk: &str,
    found: &mut GraphExtraction,
) -> Result<(), BuildError> {
    let system = format!("{GRAPH_SYSTEM}{MISSED_SYSTEM}");
    match ask(
        model,
        &system,
        &list_found(chunk, found),
        &make_graph_schema(),
    ) {
        Ok(more) => {
            add_missed(found, more);
            Ok(())
        }
        Err(BuildError::BadModelOutput(_)) => Ok(()),
        Err(other) => Err(other),
    }
}

pub fn extract(
    model: &dyn ChatModel,
    chunk: &str,
    asks_for_missed: bool,
) -> Result<Extraction, BuildError> {
    let mut graph: GraphExtraction = ask(model, GRAPH_SYSTEM, chunk, &make_graph_schema())?;
    if asks_for_missed {
        ask_for_missed(model, chunk, &mut graph)?;
    }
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
        let extraction = extract(&chat, "vg checks commands.", false).unwrap();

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

    struct TwoAnswers {
        asked: RefCell<Vec<String>>,
    }

    impl ChatModel for TwoAnswers {
        fn complete_json(
            &self,
            system: &str,
            user: &str,
            _: &serde_json::Value,
        ) -> Result<String, BuildError> {
            if system.contains("blocked_example") {
                return Ok(r#"{"rules":[]}"#.into());
            }
            self.asked.borrow_mut().push(user.to_owned());
            if system.contains("ALREADY FOUND") {
                return Ok(r#"{"terms":[{"name":"VG","aliases":[],"parent":"","quote":"vg checks commands."},{"name":"hooks","aliases":[],"parent":"","quote":"vg runs hooks."}],"relations":[{"subject":"vg","predicate":"verifies","object":"commands","quote":"vg checks commands."},{"subject":"vg","predicate":"runs","object":"hooks","quote":"vg runs hooks."}]}"#.into());
            }
            Ok(r#"{"terms":[{"name":"vg","aliases":[],"parent":"","quote":"vg checks commands."},{"name":"commands","aliases":[],"parent":"","quote":"vg checks commands."}],"relations":[{"subject":"vg","predicate":"checks","object":"commands","quote":"vg checks commands."}]}"#.into())
        }
    }

    #[test]
    fn the_second_request_shows_what_was_found_and_adds_only_what_was_missed() {
        let chat = TwoAnswers {
            asked: RefCell::new(Vec::new()),
        };
        let text = "vg checks commands. vg runs hooks.";
        let extraction = extract(&chat, text, true).unwrap();

        let asked = chat.asked.borrow();
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[0], text);
        assert!(
            asked[1].ends_with(
                "ALREADY FOUND\nterms: vg, commands\nrelations:\n- vg | checks | commands"
            ),
            "{}",
            asked[1]
        );
        let names: Vec<&str> = extraction
            .terms
            .iter()
            .map(|term| term.name.as_str())
            .collect();
        assert_eq!(names, ["vg", "commands", "hooks"]);
        let relations: Vec<(&str, &str)> = extraction
            .relations
            .iter()
            .map(|relation| (relation.predicate.as_str(), relation.object.as_str()))
            .collect();
        assert_eq!(relations, [("checks", "commands"), ("runs", "hooks")]);
    }

    #[test]
    fn without_the_second_request_a_chunk_is_asked_once_for_its_graph() {
        let chat = TwoAnswers {
            asked: RefCell::new(Vec::new()),
        };
        let extraction = extract(&chat, "vg checks commands. vg runs hooks.", false).unwrap();
        assert_eq!(chat.asked.borrow().len(), 1);
        assert_eq!(extraction.relations.len(), 1);
    }
}
