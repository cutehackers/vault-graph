use std::collections::{BTreeMap, BTreeSet};

use vg_model::{
    Basis, CodeVerified, Evidence, ExtractedRelation, ExtractedTerm, Fact, HeldFact, KindId,
    Proposal, ProposalId, ProposalItem, Published, RuleDraft, Source, Term, TermId, Triple,
};
use vg_reason::Reasoner;
use vg_store::{ChangeRecord, Store, format_date, read_clock};

use crate::filter::{
    find_code_that_holds, find_sentence_meant_by, is_code_line, is_grounded, is_heading,
    is_sentence_of,
};
use crate::frame::{TermToJudge, find_problem, judge_kinds, replay_rejections};
use crate::{
    BuildError, ChatModel, ChunkOptions, Embedder, FrameOptions, Rejected, RuleTester, TermMerger,
    chunk, extract, test_rule_on_examples, validate_rule,
};

#[must_use]
pub fn hash_content(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuildReport {
    pub chunks: usize,
    pub published_terms: Vec<String>,
    pub published_facts: Vec<String>,
    pub held_facts: Vec<Rejected>,
    pub kind_choices: Vec<String>,
    pub proposed_rules: Vec<String>,
    pub rejected: Vec<Rejected>,
    pub derived: usize,
    pub problems: Vec<String>,
}

pub struct Builder<'a> {
    pub store: &'a Store,
    pub embedder: &'a dyn Embedder,
    pub chat: &'a dyn ChatModel,
    pub merger: &'a dyn TermMerger,
    pub tester: &'a dyn RuleTester,
    pub reasoner: &'a dyn Reasoner,
    pub progress: &'a dyn Fn(usize, usize),
    pub options: ChunkOptions,
    pub frame: FrameOptions,
}

fn find_replaced_fact(
    ontology: &vg_store::Ontology,
    new: &Triple,
    path: &str,
    text: &str,
) -> Option<vg_model::FactId> {
    let replaced = ontology.list_superseded();
    ontology
        .facts
        .iter()
        .filter(|old| !replaced.contains(&old.id))
        .filter(|old| {
            old.evidence.source
                == Source::Document {
                    path: path.to_owned(),
                }
        })
        .filter(|old| !is_grounded(&old.evidence.quote, text))
        .find(|old| {
            old.triple.as_ref().is_some_and(|old| {
                let shares_one_end = (old.subject == new.subject) != (old.object == new.object);
                shares_one_end
                    && vg_model::normalize_predicate(&old.predicate)
                        == vg_model::normalize_predicate(&new.predicate)
            })
        })
        .map(|old| old.id.clone())
}

fn shorten_quote(quote: &str) -> String {
    const SHOWN_CHARS: usize = 120;
    let flat = quote.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= SHOWN_CHARS {
        return flat;
    }
    let head: String = flat.chars().take(SHOWN_CHARS).collect();
    format!("{head}…")
}

fn repair_quote(quote: &mut String, text: &str) {
    if is_grounded(quote, text) {
        return;
    }
    let unescaped = quote.replace("\\n", "\n").replace("\\t", " ");
    if is_grounded(&unescaped, text) {
        *quote = unescaped;
    } else if let Some(sentence) = find_sentence_meant_by(&unescaped, text) {
        *quote = sentence;
    }
}

fn repair_quotes(mut extraction: vg_model::Extraction, text: &str) -> vg_model::Extraction {
    for term in &mut extraction.terms {
        repair_quote(&mut term.quote, text);
    }
    for relation in &mut extraction.relations {
        repair_quote(&mut relation.quote, text);
    }
    for rule in &mut extraction.rules {
        repair_quote(&mut rule.quote, text);
    }
    extraction
}

fn name_subjects_by_their_code(mut extraction: vg_model::Extraction) -> vg_model::Extraction {
    for relation in &mut extraction.relations {
        if let Some(code) = find_code_that_holds(&relation.subject, &relation.quote) {
            relation.subject = code;
        }
    }
    extraction
}

fn add_terms_named_only_by_relations(
    mut extraction: vg_model::Extraction,
    text: &str,
) -> vg_model::Extraction {
    let mut named: BTreeSet<String> = extraction
        .terms
        .iter()
        .flat_map(|term| std::iter::once(&term.name).chain(&term.aliases))
        .map(|name| name.to_lowercase())
        .collect();
    for relation in &extraction.relations {
        if !is_sentence_of(&relation.quote, text) {
            continue;
        }
        let quote = relation.quote.to_lowercase();
        for end in [&relation.subject, &relation.object] {
            let name = end.trim().to_lowercase();
            if name.is_empty() || !quote.contains(&name) || !named.insert(name) {
                continue;
            }
            extraction.terms.push(ExtractedTerm {
                name: end.trim().to_owned(),
                aliases: Vec::new(),
                parent: String::new(),
                quote: relation.quote.clone(),
            });
        }
    }
    extraction
}

fn lend_quotes_to_terms(mut extraction: vg_model::Extraction, text: &str) -> vg_model::Extraction {
    for term in &mut extraction.terms {
        if is_sentence_of(&term.quote, text) {
            continue;
        }
        let name = term.name.to_lowercase();
        let lender = extraction.relations.iter().find(|relation| {
            (relation.subject.to_lowercase() == name || relation.object.to_lowercase() == name)
                && relation.quote.to_lowercase().contains(&name)
                && is_sentence_of(&relation.quote, text)
        });
        if let Some(relation) = lender {
            term.quote.clone_from(&relation.quote);
        }
    }
    extraction
}

impl Builder<'_> {
    pub fn build_document(&self, path: &str, text: &str) -> Result<BuildReport, BuildError> {
        let mut report = BuildReport::default();
        let make_evidence = |quote: &str| Evidence {
            source: Source::Document {
                path: path.to_owned(),
            },
            quote: quote.to_owned(),
        };

        let chunks = chunk(text, self.embedder, self.options)?;
        report.chunks = chunks.len();
        let mut terms: Vec<ExtractedTerm> = Vec::new();
        let mut relations: Vec<ExtractedRelation> = Vec::new();
        let mut rules: Vec<RuleDraft> = Vec::new();
        for (index, piece) in chunks.iter().enumerate() {
            (self.progress)(index + 1, chunks.len());
            let extraction = match extract(self.chat, piece, self.options.asks_for_missed) {
                Ok(extraction) => extraction,
                Err(BuildError::BadModelOutput(message)) => {
                    report.rejected.push(Rejected {
                        what: format!("chunk {} of {}", index + 1, chunks.len()),
                        reason: format!("the model output was unusable: {message}"),
                    });
                    continue;
                }
                Err(other) => return Err(other),
            };
            let extraction = repair_quotes(extraction, piece);
            let extraction = name_subjects_by_their_code(extraction);
            let extraction = add_terms_named_only_by_relations(extraction, piece);
            let extraction = lend_quotes_to_terms(extraction, piece);
            let mut keep = |what: String, quote: &str, states_a_relation: bool| {
                let reason = if !is_grounded(quote, piece) {
                    "the quote is not in the text"
                } else if is_heading(quote, piece) {
                    "the quote is a section heading, not a sentence"
                } else if states_a_relation && is_code_line(quote, piece) {
                    "the quote is a line of a code block, not a sentence"
                } else {
                    return true;
                };
                report.rejected.push(Rejected {
                    what,
                    reason: format!("{reason}: \"{}\"", shorten_quote(quote)),
                });
                false
            };
            terms.extend(
                extraction
                    .terms
                    .into_iter()
                    .filter(|c| keep(format!("term {}", c.name), &c.quote, false)),
            );
            relations.extend(extraction.relations.into_iter().filter(|r| {
                keep(
                    format!("relation {} {} {}", r.subject, r.predicate, r.object),
                    &r.quote,
                    true,
                )
            }));
            rules.extend(
                extraction
                    .rules
                    .into_iter()
                    .filter(|r| keep(format!("rule {}", r.statement), &r.quote, false)),
            );
        }

        let merged = self.merger.merge(terms)?;
        let existing = self.store.load()?;
        let rejected = replay_rejections(self.store)?;
        let mut names: BTreeMap<String, TermId> = BTreeMap::new();
        let mut labels: BTreeMap<TermId, String> = BTreeMap::new();
        for known in &existing.terms {
            labels.insert(known.id.clone(), known.label.clone());
            for name in known.list_names() {
                names.insert(name.to_lowercase(), known.id.clone());
            }
        }
        let mut fresh: Vec<(ExtractedTerm, TermId)> = Vec::new();
        for term in merged {
            let Ok(id) = TermId::make(&term.name) else {
                report.rejected.push(Rejected {
                    what: format!("term {:?}", term.name),
                    reason: "the name cannot be an identifier".into(),
                });
                continue;
            };
            if rejected.terms.contains(id.read_text()) {
                report.rejected.push(Rejected {
                    what: format!("term {}", term.name),
                    reason: "a person rejected this term before".into(),
                });
                continue;
            }
            let known = names.get(&term.name.to_lowercase()).cloned();
            let is_new = known.is_none() && !labels.contains_key(&id);
            let owner = known.unwrap_or_else(|| id.clone());
            for name in std::iter::once(&term.name).chain(&term.aliases) {
                names
                    .entry(name.to_lowercase())
                    .or_insert_with(|| owner.clone());
            }
            if is_new {
                labels.insert(id.clone(), term.name.clone());
                fresh.push((term, id));
            }
        }
        let resolve = |name: &str| names.get(&name.to_lowercase()).cloned();

        let to_judge: Vec<TermToJudge> = fresh
            .iter()
            .map(|(term, id)| TermToJudge {
                id: id.clone(),
                label: term.name.clone(),
                quote: term.quote.clone(),
            })
            .collect();
        let judged = judge_kinds(
            self.embedder,
            self.chat,
            &existing.kinds,
            &to_judge,
            self.frame,
        )?;
        let mut kinds: BTreeMap<TermId, KindId> = BTreeMap::new();
        for judgment in judged {
            if judgment.is_agreed() {
                if let Some(kind) = judgment.by_model {
                    kinds.insert(judgment.term, kind);
                }
                continue;
            }
            let id = ProposalId::make(&format!("kind of {}", judgment.term))?;
            report.kind_choices.push(judgment.label.clone());
            self.store.save_proposal(&Proposal {
                id: id.clone(),
                created_at: read_clock(),
                announced: false,
                item: ProposalItem::KindChoice {
                    term: judgment.term,
                    label: judgment.label,
                    by_embedding: judgment.by_embedding,
                    by_model: judgment.by_model,
                },
            })?;
            self.log(
                "proposed",
                "kind_choice",
                id.read_text(),
                "the two models differ",
            )?;
        }

        for (term, id) in fresh {
            let mut aliases: Vec<String> = Vec::new();
            for alias in &term.aliases {
                if alias != &term.name && !aliases.contains(alias) {
                    aliases.push(alias.clone());
                }
            }
            let item = Term {
                parent: resolve(&term.parent).filter(|parent| parent != &id),
                kind: kinds.remove(&id),
                id,
                label: term.name,
                aliases,
                evidence: make_evidence(&term.quote),
            };
            self.store.publish_term(&Published::wrap_verified(
                item.clone(),
                CodeVerified::make_by_filter(),
            ))?;
            self.log("published", "term", item.id.read_text(), "code_verified")?;
            report.published_terms.push(item.label);
        }

        let ontology = self.store.load()?;
        let held: Vec<String> = self
            .store
            .list_held_facts()?
            .into_iter()
            .map(|held| held.fact.id.to_string())
            .collect();
        for relation in relations {
            let what = format!(
                "relation {} {} {}",
                relation.subject, relation.predicate, relation.object
            );
            let (Some(subject), Some(object)) =
                (resolve(&relation.subject), resolve(&relation.object))
            else {
                report.rejected.push(Rejected {
                    what,
                    reason: "the subject or object is not a known term".into(),
                });
                continue;
            };
            if subject == object {
                continue;
            }
            let statement = format!(
                "{} {} {}",
                ontology.label_of(&subject),
                relation.predicate.trim(),
                ontology.label_of(&object)
            );
            let triple = Triple {
                subject,
                predicate: relation.predicate.trim().to_owned(),
                object,
            };
            let mut fact =
                Fact::make_from_triple(triple.clone(), statement, make_evidence(&relation.quote))?;
            fact.valid_from = Some(format_date(read_clock()));
            if rejected.facts.contains(fact.id.read_text()) {
                report.rejected.push(Rejected {
                    what,
                    reason: "a person rejected this fact before".into(),
                });
                continue;
            }
            if ontology.facts.iter().any(|known| known.id == fact.id)
                || report.published_facts.contains(&fact.statement)
            {
                continue;
            }
            let is_held = held.contains(&fact.id.to_string())
                || report
                    .held_facts
                    .iter()
                    .any(|other| other.what == fact.statement);
            fact.supersedes = find_replaced_fact(&ontology, &triple, path, text);
            match find_problem(&ontology, &fact) {
                Some(_) if is_held => {}
                None => {
                    if is_held {
                        self.store.release_held(&fact.id)?;
                        report
                            .held_facts
                            .retain(|other| other.what != fact.statement);
                    }
                    self.store.publish_fact(&Published::wrap_verified(
                        fact.clone(),
                        CodeVerified::make_by_filter(),
                    ))?;
                    self.log("published", "fact", fact.id.read_text(), "code_verified")?;
                    report.published_facts.push(fact.statement);
                }
                Some((reason, reversed)) => {
                    self.log("held", "fact", fact.id.read_text(), &reason)?;
                    report.held_facts.push(Rejected {
                        what: fact.statement.clone(),
                        reason: reason.clone(),
                    });
                    self.store.hold_fact(&HeldFact {
                        fact,
                        reason,
                        reversed,
                        held_at: read_clock(),
                    })?;
                }
            }
        }

        let pending = self.store.list_proposals()?;
        for draft in rules {
            let statement = draft.statement.clone();
            let quote = draft.quote.clone();
            let checked = draft
                .take_items(make_evidence(&quote), Basis::ModelExtracted)
                .map_err(BuildError::from)
                .and_then(|(action, rule)| validate_rule(&action, &rule).map(|()| (action, rule)))
                .and_then(|(action, rule)| {
                    test_rule_on_examples(self.tester, &action, &rule).map(|()| (action, rule))
                });
            let (action, rule) = match checked {
                Ok(items) => items,
                Err(err) => {
                    report.rejected.push(Rejected {
                        what: format!("rule {statement}"),
                        reason: err.to_string(),
                    });
                    continue;
                }
            };
            let id = ProposalId::make(rule.id.read_text())?;
            if ontology.rules.contains_key(&rule.id) || pending.iter().any(|p| p.id == id) {
                continue;
            }
            self.store.save_proposal(&Proposal {
                id: id.clone(),
                created_at: read_clock(),
                announced: false,
                item: ProposalItem::Rule { action, rule },
            })?;
            self.log("proposed", "rule", id.read_text(), "model_extracted")?;
            report.proposed_rules.push(statement);
        }

        let inference = self.reasoner.expand(&self.store.load()?.terms_ttl)?;
        self.store.write_inferred(&inference.triples_ttl)?;
        report.derived = inference.derived;
        report.problems = inference.problems;
        Ok(report)
    }

    fn log(&self, event: &str, kind: &str, id: &str, reason: &str) -> Result<(), BuildError> {
        self.store.log_change(&ChangeRecord {
            at: read_clock(),
            event: event.into(),
            kind: kind.into(),
            id: id.into(),
            reason: reason.into(),
        })?;
        Ok(())
    }
}
