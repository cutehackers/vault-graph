use std::collections::BTreeMap;

use vg_model::{
    Basis, CodeVerified, Concept, ConceptId, Evidence, ExtractedConcept, ExtractedRelation,
    Proposal, ProposalId, ProposalItem, Published, Relation, RuleDraft, Source,
};
use vg_reason::Reasoner;
use vg_store::{ChangeRecord, Store, now};

use crate::filter::grounded;
use crate::{
    BuildError, ChatModel, ChunkOptions, Embedder, Rejected, RuleTester, TermMerger, chunk,
    extract, self_test, validate_rule,
};

/// A stable hash of a document's content (FNV-1a, 64 bit), as hex text.
/// `vg build` uses it to skip documents that did not change.
#[must_use]
pub fn content_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// What one run of `vg build` did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuildReport {
    /// Number of chunks, which is also the number of generative model calls.
    pub chunks: usize,
    /// Concepts published to `terms.ttl`.
    pub published_concepts: Vec<String>,
    /// Relations published to `terms.ttl`.
    pub published_relations: usize,
    /// Rules put into the review queue.
    pub proposed_rules: Vec<String>,
    /// Items the filter stage refused.
    pub rejected: Vec<Rejected>,
    /// Triples the reasoner derived.
    pub derived: usize,
    /// Contradictions the reasoner reported.
    pub problems: Vec<String>,
}

/// Runs the four build stages with the given parts.
pub struct Builder<'a> {
    /// Where the results go.
    pub store: &'a Store,
    /// Stage 1 and the default stage 3: embeddings.
    pub embedder: &'a dyn Embedder,
    /// Stage 2: the generative model.
    pub chat: &'a dyn ChatModel,
    /// Stage 3: the decision model slot.
    pub merger: &'a dyn TermMerger,
    /// Stage 3: tries each rule on its own examples.
    pub tester: &'a dyn RuleTester,
    /// Stage 4: the reasoner.
    pub reasoner: &'a dyn Reasoner,
    /// Called before each model call with the chunk number and the chunk count.
    pub progress: &'a dyn Fn(usize, usize),
    /// Limits of stage 1.
    pub options: ChunkOptions,
}

impl Builder<'_> {
    /// Builds the ontology from one document.
    ///
    /// Concepts and relations that pass the code checks are published at
    /// once. Rules go to the review queue and block nothing until approved.
    ///
    /// # Errors
    /// Fails when a model, the store or the reasoner fails.
    pub fn build_document(&self, path: &str, text: &str) -> Result<BuildReport, BuildError> {
        let mut report = BuildReport::default();
        let evidence = |quote: &str| Evidence {
            source: Source::Document {
                path: path.to_owned(),
            },
            quote: quote.to_owned(),
        };

        // Stage 1 and 2. Grounding is checked per chunk, against the text the model saw.
        let chunks = chunk(text, self.embedder, self.options)?;
        report.chunks = chunks.len();
        let mut concepts: Vec<ExtractedConcept> = Vec::new();
        let mut relations: Vec<ExtractedRelation> = Vec::new();
        let mut rules: Vec<RuleDraft> = Vec::new();
        for (index, piece) in chunks.iter().enumerate() {
            (self.progress)(index + 1, chunks.len());
            let extraction = match extract(self.chat, piece) {
                Ok(extraction) => extraction,
                // One unusable answer must not lose the rest of a large document.
                Err(BuildError::BadModelOutput(message)) => {
                    report.rejected.push(Rejected {
                        what: format!("chunk {} of {}", index + 1, chunks.len()),
                        reason: format!("the model output was unusable: {message}"),
                    });
                    continue;
                }
                Err(other) => return Err(other),
            };
            let mut keep = |what: String, quote: &str| {
                let ok = grounded(quote, piece);
                if !ok {
                    report.rejected.push(Rejected {
                        what,
                        reason: "the quote is not in the text".into(),
                    });
                }
                ok
            };
            concepts.extend(
                extraction
                    .concepts
                    .into_iter()
                    .filter(|c| keep(format!("concept {}", c.name), &c.quote)),
            );
            relations.extend(extraction.relations.into_iter().filter(|r| {
                keep(
                    format!("relation {} {} {}", r.subject, r.predicate, r.object),
                    &r.quote,
                )
            }));
            rules.extend(
                extraction
                    .rules
                    .into_iter()
                    .filter(|r| keep(format!("rule {}", r.statement), &r.quote)),
            );
        }

        // Stage 3: merge terms, then the code checks.
        let merged = self.merger.merge(concepts)?;
        let existing = self.store.load()?;
        let mut names: BTreeMap<String, ConceptId> = BTreeMap::new();
        for known in &existing.concepts {
            for name in std::iter::once(&known.label).chain(&known.aliases) {
                names.insert(name.to_lowercase(), known.id.clone());
            }
        }
        let mut fresh: Vec<(ExtractedConcept, ConceptId)> = Vec::new();
        for concept in merged {
            let Ok(id) = ConceptId::new(&concept.name) else {
                report.rejected.push(Rejected {
                    what: format!("concept {:?}", concept.name),
                    reason: "the name cannot be an identifier".into(),
                });
                continue;
            };
            let is_new = !names.values().any(|known| known == &id);
            for name in std::iter::once(&concept.name).chain(&concept.aliases) {
                names
                    .entry(name.to_lowercase())
                    .or_insert_with(|| id.clone());
            }
            if is_new {
                fresh.push((concept, id));
            }
        }
        let resolve = |name: &str| names.get(&name.to_lowercase()).cloned();

        for (concept, id) in fresh {
            let item = Concept {
                parent: resolve(&concept.parent).filter(|parent| parent != &id),
                id,
                label: concept.name,
                aliases: concept.aliases,
                evidence: evidence(&concept.quote),
            };
            self.store.publish_concept(&Published::verified(
                item.clone(),
                CodeVerified::by_filter(),
            ))?;
            self.log("published", "concept", item.id.as_str(), "code_verified")?;
            report.published_concepts.push(item.label);
        }

        for relation in relations {
            let (Some(subject), Some(object)) =
                (resolve(&relation.subject), resolve(&relation.object))
            else {
                report.rejected.push(Rejected {
                    what: format!(
                        "relation {} {} {}",
                        relation.subject, relation.predicate, relation.object
                    ),
                    reason: "the subject or object is not a known concept".into(),
                });
                continue;
            };
            let item = Relation {
                subject,
                predicate: relation.predicate,
                object,
                evidence: evidence(&relation.quote),
            };
            self.store
                .publish_relation(&Published::verified(item, CodeVerified::by_filter()))?;
            report.published_relations += 1;
        }

        let pending = self.store.proposals()?;
        for draft in rules {
            let statement = draft.statement.clone();
            let quote = draft.quote.clone();
            let checked = draft
                .into_items(evidence(&quote), Basis::ModelExtracted)
                .map_err(BuildError::from)
                .and_then(|(action, rule)| validate_rule(&action, &rule).map(|()| (action, rule)))
                .and_then(|(action, rule)| {
                    self_test(self.tester, &action, &rule).map(|()| (action, rule))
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
            let id = ProposalId::new(rule.id.as_str())?;
            if existing.rules.contains_key(&rule.id) || pending.iter().any(|p| p.id == id) {
                continue;
            }
            self.store.save_proposal(&Proposal {
                id: id.clone(),
                created_at: now(),
                announced: false,
                item: ProposalItem::Rule { action, rule },
            })?;
            self.log("proposed", "rule", id.as_str(), "model_extracted")?;
            report.proposed_rules.push(statement);
        }

        // Stage 4: expand what the published terms imply.
        let inference = self.reasoner.expand(&self.store.load()?.terms_ttl)?;
        self.store.write_inferred(&inference.triples_ttl)?;
        report.derived = inference.derived;
        report.problems = inference.problems;
        Ok(report)
    }

    fn log(&self, event: &str, kind: &str, id: &str, reason: &str) -> Result<(), BuildError> {
        self.store.log_change(&ChangeRecord {
            at: now(),
            event: event.into(),
            kind: kind.into(),
            id: id.into(),
            reason: reason.into(),
        })?;
        Ok(())
    }
}
