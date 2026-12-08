# English entity and relation extraction from unstructured text: state of the art as of late 2026

Reading notes for the report writer.

- Research date: 2026-12-02. Scope: English only.
- How numbers were obtained: each number below was read from the paper's own HTML (arXiv HTML or ar5iv) through a fetch tool that summarizes the page. Table numbers are given where the tool reported them. Where the tool said a table header was garbled, or where I could not open the paper body, the item is marked "not verified" or "header mapping uncertain".
- "Measured" items are under Cited Findings. My own reasoning is only under Inferences.
- Items older than 2023 are marked (background).
- Metric warning that applies everywhere: "RE F1" means very different things. (a) Relation classification (RC): gold entity pair given, pick a label. (b) End-to-end triple extraction: find entities and relations, exact match. (c) Strict (Rel+): entity types must also match. Numbers across these settings are not comparable.

## 1. Method families and what each reaches on standard benchmarks

### Takeaway
On benchmarks with in-domain training data, fine-tuned encoders and fine-tuned seq2seq models still set the top scores (CoNLL04 end-to-end about 75 to 79 F1, NYT about 93 to 95, Re-DocRED about 80, SciERC strict about 42). Zero-shot or few-shot LLM prompting is far below on end-to-end triple extraction (CoNLL04 27 to 37 F1 for GPT-4 in one study), although part of that gap is an artifact of exact-match scoring against incomplete gold labels.

### Cited Findings

Supervised span and sequence models
- PL-Marker (background, 2021), Table 3: SciERC NER 69.9, Rel 53.2, strict Rel+ 41.6. ACE05 with ALBERT-XXL: NER 91.1, Rel 73.0, Rel+ 71.1. PURE on SciERC: 68.9 / 50.1 / 36.8. Source: [Packed Levitated Marker, arXiv 2109.06067](https://arxiv.org/abs/2109.06067)
- Re-DocRED supervised: DREEAM 80.73 F1 (Ign F1 79.66), KD-RoBERTa-large 78.28. These values are as quoted in GLiREL Table 6, not read from the DREEAM paper itself. Source: [GLiREL, arXiv 2501.03172](https://arxiv.org/abs/2501.03172)
- Re-DocRED paper Table 6: KD-DocRE 78.28 test F1 on Re-DocRED versus 64.07 on DocRED. ATLOP 77.56 versus 63.20. With distant-supervision pretraining KD-DocRE reaches 81.04. Source: [Revisiting DocRED, arXiv 2205.12696](https://arxiv.org/abs/2205.12696) (background, 2022)
- Re-TACRED: LUKE 90.3 micro-F1. TACREV: SuRE-PEGASUS 83.3. TACRED: DeepStruct 76.8. As quoted in Table 2 of the SumAsk paper. Source: [Revisiting LLMs as Zero-shot Relation Extractors, arXiv 2310.05028](https://arxiv.org/abs/2310.05028)

Generative seq2seq (REBEL, UIE, USM, InstructUIE)
- REBEL (BART-large, 460M): CoNLL04 75.4 micro-F1 with pretraining and 71.2 without, NYT 93.4 / 93.1. UIE (Lu et al. 2022, 770M): CoNLL04 72.6 / 71.4, NYT 93.5. USM (Lou et al. 2023, 355M): CoNLL04 78.8 / 75.9, NYT 94.1 / 94.0. As quoted in ReLiK Table 2. The tool flagged the column header (with or without pretraining) as garbled, so header mapping is uncertain. Source: [ReLiK, arXiv 2408.00103](https://arxiv.org/abs/2408.00103)
- Wadhwa et al. Table 2: REBEL CoNLL04 75.44, ADE 82.21, NYT 92.00. Fine-tuned Flan-T5-large 75.28 / 83.15 / 91.03. Flan-T5-large fine-tuned with GPT-3 chain-of-thought explanations 80.76 / 92.17 / 95.23. Source: [Revisiting Relation Extraction in the era of LLMs, arXiv 2305.05003](https://arxiv.org/abs/2305.05003)
- InstructUIE (Flan-T5 11B) zero-shot NER average over 7 out-of-domain sets: 47.2 F1. Source: [GLiNER, arXiv 2311.08526](https://arxiv.org/abs/2311.08526), Table 1
- GoLLIE (CodeLlama 7B / 13B / 34B, fine-tuned with annotation guidelines) Table 2 supervised: ACE05 RE 63.6 / 67.5 / 70.1 versus UIE SoTA 66.1. CoNLL03 NER 92.8 / 93.0 / 93.1. Zero-shot average over unseen datasets (Table 3): 55.3 / 56.0 / 57.2 versus 42.3 for the same model trained without guidelines. Source: [GoLLIE, arXiv 2310.03668](https://arxiv.org/abs/2310.03668)

Zero-shot encoders (GLiNER, GLiREL, ReLiK)
- GLiNER Table 1, zero-shot NER F1 averaged over MIT Movie, MIT Restaurant and 5 CrossNER domains: GLiNER-L (0.3B) 60.9, GLiNER-M (90M) 55.4, GLiNER-S (50M) 52.7, GoLLIE-7B 58.0, UniNER-13B 55.6, UniNER-7B 53.7, ChatGPT 47.5, InstructUIE-11B 47.2. Table 2, 20-dataset zero-shot average: GLiNER-L 47.8, UniNER-7B 45.7, ChatGPT 36.5. Source: [GLiNER, arXiv 2311.08526](https://arxiv.org/abs/2311.08526)
- ReLiK Table 2: ReLiK-Large (33M retriever + 434M reader) NYT 95.0, CoNLL04 75.0 (78.1 in the second column). ReLiK-Small (33M + 141M) NYT 94.4, CoNLL04 71.7 (75.8). Closed IE on the REBEL dataset: ReLiK-L relation micro-F1 75.6 and entity linking 85.1, versus GenIE 68.9 / 79.7 and KnowGL 70.7 / 82.7. Precision and recall were not reported. Entity linking out-of-domain average: ReLiK-L 60.2 F1 versus 86.4 on AIDA in-domain. Speed: REBEL closed IE inference 17 minutes for ReLiK-B versus 10 hours for prior SoTA. Source: [ReLiK, arXiv 2408.00103](https://arxiv.org/abs/2408.00103)
- GLiREL Table 1, zero-shot relation classification with entities given, macro P / R / F1. FewRel m=5 unseen relations: 94.56 / 89.17 / 81.21 (with synthetic pretraining 96.84 / 93.41 / 94.20). m=15: 75.76 / 71.34 / 70.40 (with pretraining 88.14 / 84.69 / 84.48). GPT-4o on FewRel: m=5 96.75 / 83.05 / 89.20, m=15 84.42 / 65.76 / 70.70. Wiki-ZSL m=15: GLiREL 60.91 F1 (73.91 with pretraining), GPT-4o 41.57. Source: [GLiREL, arXiv 2501.03172](https://arxiv.org/abs/2501.03172)
- GLiREL stated limits: label count capped by the 512-token DeBERTa window, results depend on label order and number, entity pairs grow quadratically, entities must come from an upstream component. Source: [GLiREL, arXiv 2501.03172](https://arxiv.org/abs/2501.03172)

LLM prompting with a schema
- Han et al. Table 1, GPT-4 (GPT-3.5 in parentheses). End-to-end triple extraction on CoNLL04: zero-shot 26.53 (17.84), few-shot ICL 37.28 (24.30), versus SoTA 78.8. NYT-multi triples: 12.74 zero-shot, 19.55 ICL, versus 86.8. Relation classification with entities given on CoNLL04: 82.07 zero-shot, 92.92 ICL. NER CoNLL03: 72.30 zero-shot, 78.50 ICL, versus 94.6. Source: [An Empirical Study on Information Extraction using LLMs, arXiv 2305.14450](https://arxiv.org/abs/2305.14450)
- Wadhwa et al. Table 2: few-shot GPT-3 CoNLL04 76.53, ADE 82.66, NYT 61.79 (Appendix Table 3 of the same paper says 68.55 for NYT, an internal inconsistency). Scores are after human re-judging style evaluation described in the paper. Source: [arXiv 2305.05003](https://arxiv.org/abs/2305.05003)
- SumAsk Table 2, zero-shot ChatGPT micro-F1: TACRED 79.6, TACREV 75.1, Re-TACRED 73.8, versus vanilla prompting 31.3 / 30.4 / 28.0. The paper itself says the high micro-F1 mostly reflects the no-relation share. Table 3 without no-relation on TACRED: SumAsk P 62.2, R 53.8, F1 57.7. Vanilla P 33.8, R 39.2, F1 36.3. FewRel m=15: SumAsk 42.87 F1, vanilla 26.70. Source: [arXiv 2310.05028](https://arxiv.org/abs/2310.05028)
- QA4RE Table 1, zero-shot P / R / F1 on a 1,000-example sample. text-davinci-003 with QA reformulation: TACRED 47.7 / 78.6 / 59.4, Re-TACRED 56.2 / 67.2 / 61.2, SemEval 41.7 / 45.0 / 43.3. NLI-DeBERTa baseline: TACRED 42.9 / 76.9 / 55.1. Source: [QA4RE, arXiv 2305.11159](https://arxiv.org/abs/2305.11159)
- GPT-RE Table 2, relation classification with entity pair given: GPT-3 with random demonstrations SemEval 70.04, TACRED 32.49, SciERC 17.92, ACE05 9.04. With a fine-tuned retriever choosing demonstrations: 91.90 / 72.14 / 69.00 / 68.73, versus fine-tuned PURE 89.90 / 69.72 / 68.45 / 70.09. Source: [GPT-RE, arXiv 2305.02105](https://arxiv.org/abs/2305.02105)
- Text2KGBench Table 2, ontology-given fact extraction. Vicuna-13B on Wikidata-TekGen: P 0.38, R 0.34, F1 0.35, ontology conformance 0.83, subject / relation / object hallucination 0.17 / 0.17 / 0.17. On DBpedia-WebNLG: P 0.34, R 0.27, F1 0.30, conformance 0.93. Alpaca-LoRA-13B: F1 0.27 and 0.25. Source: [Text2KGBench, arXiv 2308.02357](https://arxiv.org/abs/2308.02357)

Pipeline extract-define-canonicalize and GraphRAG-style
- EDC Tables 3 to 5, target-schema alignment, partial-match P / R / F1. WebNLG (159 relation types): EDC+refinement GPT-4 0.814 / 0.831 / 0.820, Mistral-7B 0.756 / 0.775 / 0.762, fine-tuned REGEN baseline 0.755 / 0.788 / 0.767. REBEL 1,000-sample subset (200 relation types): EDC+R GPT-4 0.599 / 0.606 / 0.601, Mistral-7B 0.525 / 0.550 / 0.531, GenIE 0.381 / 0.391 / 0.385. Wiki-NRE (45 types): EDC+R GPT-4 0.712 / 0.715 / 0.713, GenIE 0.482 / 0.486 / 0.484. Exact-match F1 for EDC+R GPT-4: 0.800 / 0.574 / 0.709. Source: [EDC, arXiv 2404.03868](https://arxiv.org/abs/2404.03868)
- KGGen MINE-1 (share of 15 planted facts per article that can be inferred from the retrieved subgraph, judged by an LLM): KGGen 66.07%, GraphRAG 47.80%, OpenIE 29.84%. By extraction model: Claude Sonnet 3.5 73%, GPT-4o 66%, Gemini 2.0 Flash 44%. Triple validity on 100 sampled triples: KGGen 98, OpenIE 55, GraphRAG 0. Judge agreed with manual labels 90.2% on 60 pairs. Source: [KGGen, arXiv 2502.09956](https://arxiv.org/abs/2502.09956)
- AutoSchemaKG Table 2, extraction by Llama-3-8B-Instruct, judged by DeepSeek-V3 as LLM judge with no human validation mentioned. Entity-entity triples: ATLAS-Wiki P 99.13 / R 90.10 / F1 94.09, ATLAS-Pes2o (papers) 97.66 / 89.89 / 93.03, ATLAS-CC (web) 95.65 / 84.64 / 88.82. The abstract claims 95% schema alignment with human schemas while the introduction says 92%. Stated limitation: struggles with extremely technical domains. Source: [AutoSchemaKG, arXiv 2505.23628](https://arxiv.org/abs/2505.23628)
- GraphRAG: one prompt extracts entities (name, type, description) and relationships (source, target, description, strength). Entity types are a prompt parameter. Names are reconciled by exact string match. The paper reports no precision or recall for the extracted graph. On HotPotQA, GPT-4 extracted almost twice as many entity references from 600-token chunks as from 2,400-token chunks. Source: [From Local to Global, arXiv 2404.16130](https://arxiv.org/abs/2404.16130)
- CrossRE Table 4, relation classification with entity pair given, 17 relation types, trained and tested per domain. Micro-F1 / macro-F1: news 46.36 / 16.52, politics 58.26 / 20.33, natural science 40.10 / 25.29, music 75.96 / 39.19, literature 67.70 / 37.74, AI 45.40 / 30.66, average 55.63 / 28.29. No cross-domain train/test matrix is reported. Source: [CrossRE, arXiv 2210.09345](https://arxiv.org/abs/2210.09345) (background, 2022)

### Inferences
- Corrections to the team's prior list. (1) EDC canonicalization reduces relation names but also slightly lowers human-judged precision (see section 3). (2) KGGen's MINE-1 is a recall-like retention score, not precision. Its "GraphRAG 0 of 100 valid triples" figure looks like a format artifact (GraphRAG edges are free-text descriptions) and should not be read as GraphRAG precision. (3) GLiREL's 54.13 on Re-DocRED also assumes entities are given, and falls to 25.08 with predicted coreference (section 2). (4) Wadhwa's "about half of false positives are valid" holds for CoNLL04 and ADE but is 36.9% on NYT.
- LLM-judged precision above 95% (AutoSchemaKG, KGGen validity) and exact-match precision of 0.34 to 0.38 (Text2KGBench) describe the same class of system under two scoring rules. Neither should be used as the expected precision for a new corpus.
- Encoder models reach LLM-level or better zero-shot scores at 100 to 1000 times fewer parameters when the task is "classify a given span or pair". The gap opens when the system must also find the entities.

### Gaps
- UIE and InstructUIE own-paper tables (2203.12277, 2304.08085) were not opened. Their numbers above are as quoted by ReLiK and GLiNER.
- DREEAM (2302.08675) own table not opened. Value is second-hand.
- No verified WebNLG number for REBEL or for GLiREL. No verified LightRAG extraction-quality number. I found no paper that measures LightRAG or GraphRAG triple precision with human judges.
- Ilves et al. (KG-LLM workshop at LREC 2026) evaluate Gemini 3 Pro, GPT-5.1, Claude Opus 4.5 and Mistral 7B on DocRED with a 6-entity-type, 96-relation schema. Only the abstract could be read. Per-model F1: not verified. Source: [ACL Anthology 2026.kallm-1.21](https://aclanthology.org/2026.kallm-1.21/)

## 2. Sentence-level versus document-level gap, and the cost of coreference and entity-linking errors

### Takeaway
With gold entities, supervised document-level RE (Re-DocRED about 78 to 81 F1) is not far below sentence-level RE. The large losses come from two places: finding and clustering mentions end to end (about 20 F1 points in JEREX, more than half the score in GLiREL), and LLM prompting at document scale (13 to 52 F1 on Re-DocRED).

### Cited Findings
- JEREX on DocRED (background, 2021). Table 1 end-to-end: mention localization 92.99 F1, coreference 82.79, entity classification 80.10, relation 40.38. Table 4 with gold inputs from the previous step: coreference 90.54, entity classification 95.66, relation 59.46. Source: [JEREX, arXiv 2102.05980](https://arxiv.org/abs/2102.05980)
- GLiREL Table 6 on Re-DocRED: 54.13 F1 with gold coreference clusters, 25.08 with its own predicted coreference. Entities are assumed given in both. Source: [GLiREL, arXiv 2501.03172](https://arxiv.org/abs/2501.03172)
- LLM-based DocRE on Re-DocRED as collected in GLiREL Table 6: CoR 37.1 ± 9.2, GenRDK 41.3 ± 8.9, AutoRE 51.91, LoRA fine-tuned Llama-2-7B-Chat 53.02, LMRC-Llama-2-13B 74.63. Source: [GLiREL, arXiv 2501.03172](https://arxiv.org/abs/2501.03172)
- In-context LLMs on Re-DocRED (Table 6 of the robustness paper): GPT-3.5 Turbo 13.66 F1 at 1-shot and 16.00 at 3-shot. GPT-4 Turbo 28.35 and 32.41, run on one fifth of the documents. Source: [On the Robustness of Document-Level Relation Extraction Models, arXiv 2406.07444](https://arxiv.org/abs/2406.07444)
- Same paper, Table 7: when entity names are swapped for other names of the same type, the best supervised model drops from 79.31 to 57.04 F1 on Re-DocRED. Relative drops are 21% to 31% across models. Drops come mainly from recall, and the relative drop for cross-sentence relations is about twice that for intra-sentence relations. Share of test mentions seen in training falls from 27.34% to 6.89%. Source: [arXiv 2406.07444](https://arxiv.org/abs/2406.07444)
- EDC Appendix F: on Re-DocRED, strict micro-F1 rises from 0.132 to 0.234 when coreference resolution and chunking are added before extraction. Source: [EDC, arXiv 2404.03868](https://arxiv.org/abs/2404.03868)
- Label incompleteness: about 64.6% of triples were missing from original DocRED. A model trained on DocRED and tested on Re-DocRED gets P 92.08, R 32.07, F1 47.57. Trained on Re-DocRED: P 89.76, R 69.40, F1 78.28 (Table 9). No-relation pairs are 94.0% of Re-DocRED pairs. Source: [Revisiting DocRED, arXiv 2205.12696](https://arxiv.org/abs/2205.12696)
- Entity linking falls sharply out of domain: ReLiK-L 86.4 InKB micro-F1 on AIDA versus 60.2 averaged over out-of-domain sets (Table 1). Source: [ReLiK, arXiv 2408.00103](https://arxiv.org/abs/2408.00103)
- Financial reports with an ontology: residual subject hallucination stayed higher than object hallucination (for example 1.6% versus 0.24%). The authors attribute it to coreference, where the model replaces a pronoun or implied subject with an explicit name. Source: [LLM-based Triplet Extraction from Financial Reports, arXiv 2602.11886](https://arxiv.org/abs/2602.11886)
- SciER (full-text scientific papers) Table 3: supervised relation classification with gold entities 77.11 F1 (PL-Marker) versus end-to-end strict 59.24. So entity errors cost about 18 points there. Source: [SciER, arXiv 2410.21155](https://arxiv.org/abs/2410.21155)

### Inferences
- Entity and coreference errors cost roughly 18 to 30 F1 points in every end-to-end measurement found (JEREX 59.5 to 40.4, SciER 77.1 to 59.2, GLiREL 54.1 to 25.1). A design that needs cross-sentence relations should budget for this before tuning the relation step.
- The 79 to 57 drop under entity renaming suggests supervised DocRE scores partly reflect memorized entity names. Documents full of internal project names behave like the renamed set, so the lower number is the safer planning figure.
- For LLM prompting, splitting a long document into small chunks and resolving references first is supported by two independent measurements (EDC appendix, GraphRAG chunk-size result), though both are small.

### Gaps
- No 2025 to 2026 study was found that feeds predicted versus gold coreference into a frontier LLM and reports the Re-DocRED difference.
- The share of inter-sentence triples in Re-DocRED was not found in the opened text.
- No measurement of coreference cost on wikis, specs or design notes was found.

## 3. Schema-guided (closed relation list) versus open extraction

### Takeaway
Open extraction produces 2 to 3 times more distinct relation names than a canonicalized set and is judged more "factual" per triple, but its output cannot be scored with exact match and is less specific. A closed list gives scorable, consistent labels but LLMs over-assign listed relations to pairs that have none.

### Cited Findings
- EDC Table 2, human-judged precision and distinct relation count, GPT-3.5 extraction. WebNLG: open KG precision 0.982 with 529 relations, EDC self-canonicalized 0.956 with 200, CESI clustering 0.724 with 280. REBEL: open 0.903 / 667, EDC 0.867 / 225, CESI 0.504 / 307. Wiki-NRE: open 0.909 / 204, EDC 0.898 / 106, CESI 0.753 / 114. Two annotators, agreement 0.94. Source: [EDC, arXiv 2404.03868](https://arxiv.org/abs/2404.03868)
- EDC ablation Table 1 (GPT-3.5, partial F1): giving the extractor retrieved schema hints raises WebNLG from 0.746 to 0.794 and REBEL from 0.506 to 0.559. Without the schema retriever the refinement step gives 0.752 and 0.517. Source: [EDC, arXiv 2404.03868](https://arxiv.org/abs/2404.03868)
- GenRES Table 1, GPT-3.5-Turbo-Instruct on CDR, closed versus semi-open versus open. Factualness 64.4 / 62.0 / 96.8. Granularity 92.0 / 78.5 / 54.2. Completeness 58.4 / 56.7 / 47.8. Topical similarity 11.9 / 35.5 / 77.6. Open extraction scores 0.0 on exact-match P / R / F1 on NYT10m. Closed setting also received gold entity pairs. Source: [GenRES, arXiv 2402.10744](https://arxiv.org/abs/2402.10744)
- GenRES human study: inter-annotator agreement (tie-discounted) factualness 82.7%, granularity 92.7%, completeness 88.2%, topical similarity 81.0%, uniqueness 93.0%. Source: [GenRES, arXiv 2402.10744](https://arxiv.org/abs/2402.10744)
- Over-assignment under a closed list. DEPTH Table 3, share of no-relation instances that the model labels with a relation: Qwen2.5-14B zero-shot 97.0% on SciERC, 55.6% on TACRED, 80.7% average over 8 datasets. With in-context examples 53.6% average. InstructUIE (Flan-T5 11B) 18.4% average. Source: [DEPTH, arXiv 2508.14391](https://arxiv.org/abs/2508.14391)
- GPT-RE: no-relation share is 90.16% of SciERC pairs and 79.40% of TACRED. The paper reports a "strong inclination" of GPT-3 to label null pairs with a relation. Source: [GPT-RE, arXiv 2305.02105](https://arxiv.org/abs/2305.02105)
- Wadhwa et al.: few-shot Flan-T5 produced more than 120 unique out-of-schema relation names on CoNLL04 (4 gold types). With chain-of-thought fine-tuning, one. Non-conforming outputs 13.9% on ADE and 12.5% on CoNLL04, falling to 0.8% and 1.1%. Source: [arXiv 2305.05003](https://arxiv.org/abs/2305.05003)
- Ontology conformance when a schema is given: Vicuna-13B 0.83 to 0.93 (Text2KGBench). Gemini-2.5 Flash 100%, Llama 4 Maverick 89.4% to 92.7% with a manually written ontology and 100% with a compact document-specific induced ontology. Sources: [Text2KGBench, arXiv 2308.02357](https://arxiv.org/abs/2308.02357); [arXiv 2602.11886](https://arxiv.org/abs/2602.11886)
- KGGen: on a 1M-character book, GraphRAG produced 981 relations with 966 distinct edge types. KGGen clustering reduced entities from 4,602 to 3,573 (22.4%) and edges from 3,180 to 2,448 (23%). Source: [KGGen, arXiv 2502.09956](https://arxiv.org/abs/2502.09956)
- Gold labels undercount valid triples. Human re-judging found 50.27% of CoNLL04 false positives, 51.67% of ADE false positives and 36.9% of NYT false positives were correct. For false negatives 36.6%, 32.61%, 22.97%. Source: [arXiv 2305.05003](https://arxiv.org/abs/2305.05003)
- Han et al.: "unannotated spans" account for 33.94% of GPT-4 error cases in CoNLL04 triple extraction and 11.65% in CoNLL03 NER. Source: [arXiv 2305.14450](https://arxiv.org/abs/2305.14450)
- Ilves et al. 2026 abstract: automatic triple F1 "systematically underestimates extraction quality" on DocRED under a closed 96-relation schema. Source: [ACL Anthology 2026.kallm-1.21](https://aclanthology.org/2026.kallm-1.21/)

### Inferences
- The team's prior that canonicalization is free is not supported. EDC's own table shows a 1 to 4 point precision loss from merging relation names, and a clustering-only method (CESI) loses 15 to 40 points.
- Two opposite errors need separate measurement: open extraction drifts toward vague, hard-to-score relations, and closed extraction invents a listed relation for unrelated pairs. A closed list therefore needs an explicit "no relation" path and a measured false-assignment rate.
- High human agreement in EDC (0.94) and GenRES (81 to 93%) was obtained on "is this triple reasonable given the sentence" style questions. It does not contradict the low agreement reported for schema-free OpenIE gold construction (1802.05574, already known to the team). Judging one output triple is easier than agreeing on the full set of triples.

### Gaps
- No paper was found that runs the same LLM with and without a closed relation list on technical documents and reports human-judged precision for both.
- No measurement of human agreement on open versus closed outputs from the same annotators was found.

## 4. Entity extraction on technical and scientific text

### Takeaway
Supervised NER on scientific and software text sits at about 70 to 87 F1 in domain and loses 5 to 10 points on new documents. Zero-shot models score about 25 to 62 F1 on technical label sets, and term extraction across domains stays around 40 to 60 F1 for every method family.

### Cited Findings
- SciERC (background, 2018): 500 abstracts, 6 entity types including "Generic" and "Other-ScientificTerm", 7 relation types. Annotator kappa: entities 76.9%, relations 67.8%, coreference 63.8%. SciIE model: entity 64.2 F1, relation 39.3, coreference 48.2. SemEval-2017 Task 10: span identification 58.6 (best shared-task system 55), keyphrase extraction 46.0 (44), relation 27.8 (28). Source: [SciERC, arXiv 1808.09602](https://arxiv.org/abs/1808.09602)
- SciERC NER, current supervised: PL-Marker 69.9 F1 (background, 2021). Source: [arXiv 2109.06067](https://arxiv.org/abs/2109.06067)
- SciER (106 full-text papers, 3 entity types, 9 relation types, 24,518 entities). Table 3 NER F1 in-domain / out-of-domain: HGERE 86.85 / 81.32, PL-Marker 83.31 / 73.93, PURE 81.60 / 71.99. Few-shot LLMs in pipeline mode: Llama3-70B 76.02 / 63.98, Qwen2-72B 71.44 / 61.72, GPT-3.5 Turbo 66.27 / 55.82. Annotator agreement: entities 94.2% on the first 100 documents and 74.1% on the 6 out-of-domain documents. Source: [SciER, arXiv 2410.21155](https://arxiv.org/abs/2410.21155)
- SciER zero-shot NER as quoted in a later paper (Table 1): Gemini 2.0 69.85, Qwen2.5-32B 56.67, DeepSeek-V3 42.45, Qwen2.5-7B 41.24. Source: [MimicSFT and R2GRPO, arXiv 2505.22068](https://arxiv.org/abs/2505.22068)
- StackOverflow NER (background, 2020): 15,372 sentences, 20 entity types, token-level Cohen's kappa 0.62 before adjudication. Table 2 test P / R / F1: fine-tuned BERT 77.02 / 45.92 / 57.54, BERTOverflow 68.77 / 67.47 / 68.12, SoftNER 78.42 / 79.79 / 79.10. On GitHub text SoftNER drops to 61.08 F1. SoftNER's gain came mostly from fixing segmentation errors (89.36% fewer than BERTOverflow) rather than type errors (13.54% fewer). Source: [Code and Named Entity Recognition in StackOverflow, arXiv 2005.01634](https://arxiv.org/abs/2005.01634)
- Zero-shot NER on CrossNER AI and Science domains (GLiNER Table 1): GLiNER-L 57.2 / 62.6, GoLLIE-7B 59.1 / 55.5, UniNER-13B 54.2 / 63.5, ChatGPT 52.4 / 67.0. Source: [GLiNER, arXiv 2311.08526](https://arxiv.org/abs/2311.08526)
- GoLLIE zero-shot on FabNER (manufacturing): 24.8 / 25.4 / 26.3 F1 for 7B / 13B / 34B, versus 6.1 without guidelines. Per-label failures: catch-all labels such as "Misc" stay near 5 F1, fine-versus-coarse overlaps such as Scientist versus Person stay near 6 F1. Source: [GoLLIE, arXiv 2310.03668](https://arxiv.org/abs/2310.03668)
- UniversalNER: 43-dataset zero-shot average UniNER-7B 41.7, UniNER-13B 43.4, ChatGPT 34.9. Allowing partial span matches raises averages by about 3 points (ChatGPT 47.5 to 50.9, UniNER-7B 53.4 to 56.7 on the 7-dataset set). Removing negative sampling in training drops the average from 53.4 to 31.5. A paraphrased type name ("city" versus "place") causes misses. Source: [UniversalNER, arXiv 2308.03279](https://arxiv.org/abs/2308.03279)
- Nested mentions (Han et al. Table 1, GPT-4 zero-shot / few-shot versus SoTA): ACE05 24.68 / 44.68 versus 87.5, GENIA 46.22 / 56.97 versus 81.5. Flat CoNLL03: 72.30 / 78.50 versus 94.6. Soft span matching adds 1.99 on CoNLL03 and 8.83 on ACE05. Source: [arXiv 2305.14450](https://arxiv.org/abs/2305.14450)
- Fine-tuned small open LLMs (3B to 9B, LoRA) reach 93.15 to 93.85 on CoNLL03 and up to 88.02 on nested ACE05, but 79.73 at best on GENIA versus 83.75 for BERT-MRC. Asking for character offsets in JSON collapses F1 to 53.91 flat and 34.53 nested, versus 91.91 and 82.85 for inline bracket tagging. Source: [Assessment of Generative NER in the Era of LLMs, arXiv 2601.17898](https://arxiv.org/abs/2601.17898)
- Term extraction. RoBERTa-large tagger: ACTER heart-failure (cross-domain) 61.2 F1, ACL RD-TEC 2.0 (in-domain) 87.4. Best 10-shot LLM: Gemma-2-9B 60.2 on ACTER and 80.7 on ACL RD-TEC. Llama-3.1-8B 58.0 and 78.1. Source: [Enhancing ATE with LLMs via Syntactic Retrieval, arXiv 2506.21222](https://arxiv.org/abs/2506.21222)
- Term extraction across 7 domains, corpus-level F1 (DiSTER Table 2): cross-domain supervised tagger average 24.96, few-shot Llama 37.98, Llama fine-tuned on GPT-4o pseudo-labels 51.52, GPT-4o teacher zero-shot 51.70. On ACL RD-TEC: 10.55 / 40.93 / 65.37 / 62.66. Failure modes reported: few-shot models often return nothing (median predicted terms per document 0 on one domain), spans are too long (median 27 characters versus 11 gold), taggers include stop words, supervised scores swing by over 30 points with the validation split. Source: [DiSTER, arXiv 2510.06838](https://arxiv.org/abs/2510.06838)
- An LREC 2026 paper reports GPT-5 and Mistral on ACTER at F1 0.36 to 0.72 across four domains and three languages. Seen only as a search snippet: not verified. Source: [ACL Anthology 2026.lrec-1.605](https://aclanthology.org/2026.lrec-1.605/)

### Inferences
- Human agreement is the ceiling. Kappa 0.62 on StackOverflow entities and 76.9% on SciERC entities mean that an automatic score above roughly 75 to 80 F1 on similar technical label sets cannot be distinguished from annotator disagreement.
- Three failure modes recur across sources: span boundaries (partial-match gains of 2 to 9 points, SoftNER's segmentation result, DiSTER's long spans), nested mentions (LLM prompting at about half of supervised F1), and class-level concepts versus named instances (SciERC needed a "Generic" type, GoLLIE's Misc and Scientist/Person failures, the "cough is a term in one domain and generic in another" observation in 2506.21222).
- Output format matters more than model choice for small LLMs doing NER. Inline tagging or name lists work. Character offsets do not.

### Gaps
- No verified zero-shot number for GLiNER or a frontier LLM on StackOverflow NER was found. UniversalNER includes that dataset but reports the per-domain score only in a figure.
- No benchmark was found for entity extraction on enterprise wikis, specs or design notes. All "technical" evidence here is scientific papers, StackOverflow, GitHub, or manufacturing abstracts.
- SemEval-2017 Task 10 own paper was not opened. Its numbers above are as quoted by SciERC.

## 5. Small local LLMs (about 4B to 30B) versus fine-tuned encoders and frontier API models

### Takeaway
Prompted without training, 7B to 14B open models are clearly below both fine-tuned encoders and frontier models on relation extraction (for example 7 strict F1 for Qwen2.5-7B on SciER versus 61 supervised and 38 for Gemini 2.0). After task fine-tuning, the same size class matches or beats encoders. No opened paper reported the effect of quantization.

### Cited Findings
- SciER zero-shot, NER / Rel / strict Rel+ F1: Qwen2.5-7B 41.24 / 7.09 / 7.09, Qwen2.5-32B 56.67 / 17.10 / 17.10, DeepSeek-V3 42.45 / 18.76 / 18.76, Gemini 2.0 69.85 / 38.38 / 38.12, supervised HGERE 86.85 / 62.32 / 61.10. Qwen2.5-7B after plain supervised fine-tuning: 80.76 / 42.22 / 41.01. With the paper's MimicSFT plus reinforcement learning: 84.36 / 66.81 / 65.95, above HGERE on relations. Single run, no variance reported. Source: [arXiv 2505.22068](https://arxiv.org/abs/2505.22068)
- SciER few-shot pipeline, 70B-class open models: Llama3-70B strict 36.74, Qwen2-72B 41.22, GPT-3.5 Turbo 24.94, supervised 61.10. Relation classification with gold entities: Qwen2-72B 60.21 versus PL-Marker 77.11. Pipeline prompting beats joint prompting for every LLM. Source: [SciER, arXiv 2410.21155](https://arxiv.org/abs/2410.21155)
- DEPTH Table 4, relation classification micro-F1 with Qwen2.5-14B-Instruct: zero-shot average over 8 datasets 37.8 (SciERC 17.3), in-context 56.4 (SciERC 43.7), supervised fine-tuning 63.3 (SciERC 51.9), DEPTH 85.9. Table 7 on SciERC: DEPTH with Llama-3.2-3B 77.4 F1, Llama-3.1-8B 82.5, Qwen2.5-14B 83.1. Internal inconsistency: Table 4 lists 76.3 for DEPTH on SciERC while Tables 6 and 7 list 83.1. Source: [DEPTH, arXiv 2508.14391](https://arxiv.org/abs/2508.14391)
- EDC with Mistral-7B as extractor versus GPT-4, partial F1: WebNLG 0.762 versus 0.820, REBEL 0.531 versus 0.601, Wiki-NRE 0.663 versus 0.713. The canonicalization steps used GPT-3.5 in the paper's setup. Source: [EDC, arXiv 2404.03868](https://arxiv.org/abs/2404.03868)
- Text2KGBench: Vicuna-13B fact-extraction F1 0.30 to 0.38 with ontology given. Source: [arXiv 2308.02357](https://arxiv.org/abs/2308.02357)
- GenRES Table 2, document-level open extraction on CDR, factualness / completeness: LLaMA-2-7B 62.0 / 25.7, Vicuna-7B 84.7 / 30.7, Mistral-7B-Instruct 93.5 / 40.0, OpenChat-3.5 97.4 / 31.8, Zephyr-7B 70.1 / 29.3, Vicuna-33B 97.3 / 32.0, LLaMA-2-70B 96.6 / 51.0, GPT-4 97.9 / 46.3, GPT-4-Turbo 96.8 / 48.8. Source: [GenRES, arXiv 2402.10744](https://arxiv.org/abs/2402.10744)
- Flan-T5 zero-shot relation classification with QA reformulation (QA4RE Tables 7 and 8), average F1 over 4 datasets: 80M 25.0, 250M 26.4, 780M 41.8, 3B 54.3, 11B 55.1, versus text-davinci-003 55.8. Source: [QA4RE, arXiv 2305.11159](https://arxiv.org/abs/2305.11159)
- Constrained closed IE with 4 shots (SynthIE-text-small, Table 1): LLaMA-7B F1 23.5, 13B 30.6, 33B 36.0, versus GenIE T5-base 34.8. Source: [Grammar-Constrained Decoding, arXiv 2305.13971](https://arxiv.org/abs/2305.13971)
- Few-shot comparison of LLMs and small fine-tuned models (Ma et al. Tables 3 and 10): TACREV 100-shot GPT-4 59.3 versus small-model SoTA 72.6. FewNERD 20-shot GPT-4 57.8 versus 61.9. TACRED 100-shot InstructGPT 53.8 versus 63.1. LLMs lead only at very low shot counts (CoNLL03 5-shot ChatGPT 77.8 versus 52.5). The text says LLaMA-13B and Vicuna-13B "significantly lag behind proprietary LLMs" with numbers only in a figure. Source: [LLM Is Not a Good Few-shot Information Extractor, arXiv 2303.08559](https://arxiv.org/abs/2303.08559)
- NER after LoRA fine-tuning (CoNLL03): LLaMA3.2-3B, Qwen3-4B, Gemma3-4B, Granite4-3B, LLaMA3.1-8B, Qwen2.5-7B, Granite3.3-8B, Gemma2-9B all land between 93.15 and 93.85, versus encoder baselines 91.70 to 93.64. Five-shot prompting is described as "far below" fine-tuning, numbers only in a figure. Source: [arXiv 2601.17898](https://arxiv.org/abs/2601.17898)
- Zero-shot NER, parameter count versus score (GLiNER Table 1): GLiNER-L 0.3B 60.9, GoLLIE 7B 58.0, UniNER 13B 55.6, ChatGPT 47.5. Source: [GLiNER, arXiv 2311.08526](https://arxiv.org/abs/2311.08526)
- AutoSchemaKG ran its whole extraction with Llama-3-8B-Instruct and reports 95.65 to 99.13 entity-entity precision by LLM judge. Source: [AutoSchemaKG, arXiv 2505.23628](https://arxiv.org/abs/2505.23628)
- Triple extraction on financial reports with ontology: Llama 4 Maverick produced 7.3% and 10.6% out-of-ontology relations where Gemini-2.5 Flash produced 0%. Source: [arXiv 2602.11886](https://arxiv.org/abs/2602.11886)

### Inferences
- For relation extraction the ordering in the evidence is: fine-tuned encoder or fine-tuned small LLM, then frontier API model prompted, then small local LLM prompted. For "is this triple faithful to the sentence" style scores (GenRES factualness, AutoSchemaKG) a good 7B model is already near frontier models, and the difference shows up in completeness and in obeying a schema.
- Scores for the same size class vary by tens of points with the model family and release year (LLaMA-2-7B 62.0 factualness versus Mistral-7B 93.5). Results for 2023 models should not be carried over to current 4B to 30B models without a new measurement.
- Small local LLMs benefit from grammar or schema constraints more than large ones do in the one study that tested sizes (LLaMA-7B 11.9 to 23.5 F1).

### Gaps
- No opened paper compared quantized against full-precision weights for extraction. The NER study states no quantization details.
- No single benchmark was found that runs current open models (Gemma 3 or 4, Qwen3, Llama 4), fine-tuned encoders and current frontier models on the same relation extraction test. The comparison above is stitched from several papers.
- A BioNLP 2025 workshop paper benchmarks zero-shot triplet extraction across small and large models. Not opened: not verified.

## 6. Techniques claimed to raise triple precision, with measured effect sizes

### Takeaway
The largest verified gains come from changing what the model is asked (classify or verify candidates one at a time, pick demonstrations by retrieval, fine-tune) rather than from asking the model to check itself. Constrained decoding roughly doubles precision for small models on closed IE but can hurt when it suppresses reasoning. NLI-style filtering trades recall for precision and has only thin published evidence.

### Cited Findings

Constrained decoding and output format
- Grammar-constrained decoding, closed IE on SynthIE-text-small, 4 shots, P / R / F1 (Table 1). LLaMA-7B: 10.2 / 14.3 / 11.9 unconstrained, 27.9 / 20.2 / 23.5 constrained. LLaMA-13B: 10.3 / 17.0 / 12.9 to 36.2 / 26.5 / 30.6. LLaMA-33B: 14.1 / 23.1 / 17.5 to 39.3 / 33.2 / 36.0. Vicuna-13B: 13.4 / 15.2 / 14.4 to 38.7 / 19.8 / 26.1. Entity disambiguation accuracy for LLaMA-7B: 37.4 to 77.2 with input-dependent grammar. Source: [arXiv 2305.13971](https://arxiv.org/abs/2305.13971)
- Negative result. JSON mode on reasoning tasks: GSM8K GPT-3.5 Turbo 76.6 to 49.3, LLaMA-3-8B 74.7 to 48.9. Last Letter LLaMA-3-8B 70.1 to 28.0. On classification tasks JSON mode often helps (DDXPlus Gemma-2-9B 22.9 to 53.0, LLaMA-3-8B 12.0 to 23.4) but not always (Task 280 LLaMA-3-8B 65.3 to 39.5). One cause found: the JSON keys put "answer" before "reason". Source: [Let Me Speak Freely?, arXiv 2408.02442](https://arxiv.org/abs/2408.02442)
- Negative result. Character-offset JSON for NER: 53.91 F1 flat and 34.53 nested, versus 91.91 and 82.85 for inline bracket tagging (fine-tuned 3B to 9B models). Source: [arXiv 2601.17898](https://arxiv.org/abs/2601.17898)

Span grounding and evidence checks
- Checking that subject and object appear in the source chunk: a strict regex check flagged 65.2% of subjects and 22.5% of objects as hallucinated. With an LLM judge for the failures the rates were 1.6% and 0.24%. Most regex flags were surface-form changes. The audit covered 10 judge decisions. Source: [arXiv 2602.11886](https://arxiv.org/abs/2602.11886)
- DEPTH (sentence simplification around the entity pair plus a trained reward model plus a refinement pass), SciERC ablation Table 6, P / R / F1 / hallucination rate: full 79.1 / 87.4 / 83.1 / 12.6. Without simplification 71.0 / 78.1 / 74.4 / 21.9. Without the reward model 66.4 / 68.6 / 67.5 / 31.4. Without refinement 72.5 / 84.9 / 78.2 / 15.1. This method trains components, so it is not zero-shot. Source: [DEPTH, arXiv 2508.14391](https://arxiv.org/abs/2508.14391)

NLI or entailment verification and reformulation
- Zero-shot TACRED, P / R / F1 without the no-relation class (SumAsk Table 3 and QA4RE Table 1): NLI-DeBERTa 42.9 / 76.9 / 55.1. SumAsk with ChatGPT (summarize the pair, turn each candidate relation into a yes/no question, sample 5 times and vote) 62.2 / 53.8 / 57.7. Vanilla ChatGPT 33.8 / 39.2 / 36.3. QA4RE with text-davinci-003 47.7 / 78.6 / 59.4. Sources: [arXiv 2310.05028](https://arxiv.org/abs/2310.05028); [arXiv 2305.11159](https://arxiv.org/abs/2305.11159)
- QA reformulation average gain over 4 datasets: +8.2 F1 for text-davinci-003, +7.7 for Flan-T5 3B, +8.6 for Flan-T5 11B. Negative: −7.4 for text-davinci-001, and SemEval F1 falls for Flan-T5 Small, Base and Large. Source: [QA4RE, arXiv 2305.11159](https://arxiv.org/abs/2305.11159)
- On NYT overlapping triples SumAsk has P 55.7 and R 78.3, so per-relation yes/no asking over-accepts unless a threshold is added. Cost grows as samples × relations × sentences. Source: [arXiv 2310.05028](https://arxiv.org/abs/2310.05028)
- LLM validation of KG statements against retrieved documents on BioRED (1,719 positive and 1,719 generated negative statements): precision 88%, recall 44%. The authors conclude human oversight is needed. Abstract only. Source: [Traceable LLM-based validation of statements in knowledge graphs, arXiv 2409.07507](https://arxiv.org/abs/2409.07507)
- PERSEUS (CEUR-WS 2025) reports an 11% precision gain on CaRB from an NLI entailment gate after LLM open IE, with a recall cost. Seen only as a search snippet, PDF could not be parsed: not verified. Source: [CEUR-WS Vol-4246 paper 5](https://ceur-ws.org/Vol-4246/llms4kgoe-5.pdf)

Self-consistency, self-verification, reranking, ensembles
- Zero-shot NER with GPT-3.5 (Table 1): no demonstrations 53.62 average F1 over 4 datasets. Using self-consistency votes to pick reliable self-labeled demonstrations 58.20 (+4.58). Self-verification scores were worse than vote-based scores on CoNLL03 (68.09 versus 74.99) because the model never rated a sample below 3. Negative: with Llama-2-13B the same method dropped CoNLL03 from 42.24 to 23.55 and WikiGold from 28.57 to 8.94. More iterations did not reliably help. Source: [Self-Improving for Zero-Shot NER with LLMs, arXiv 2311.08921](https://arxiv.org/abs/2311.08921)
- Small model proposes, LLM reranks only the hard cases: +2.4 F1 on average (abstract and Section 5.3), +2.1 when the filter is an ensemble of small models. On the reranked subset GPT-4 gains +8.8 (FewNERD), +17.7 (TACREV), +26.8 (ACE05). Source: [arXiv 2303.08559](https://arxiv.org/abs/2303.08559)
- EDC refinement (second extraction pass with retrieved schema and first-pass output as hints): +4 to +5 partial F1 with GPT-3.5 (WebNLG 0.746 to 0.794, REBEL 0.506 to 0.559). A second refinement pass adds 0.003 to 0.005. Source: [EDC, arXiv 2404.03868](https://arxiv.org/abs/2404.03868)
- GraphRAG "gleaning" (ask the model whether it missed entities, then extract again) raises the count of entity references. The paper gives no precision measurement for it. Source: [arXiv 2404.16130](https://arxiv.org/abs/2404.16130)

Demonstration retrieval and reasoning
- GPT-RE: replacing random demonstrations with ones retrieved by a fine-tuned relation model moves GPT-3 from 17.92 to 69.00 on SciERC and from 32.49 to 72.14 on TACRED. Sentence-embedding retrieval alone gives 20.96 and 33.45. Adding reasoning text to demonstrations adds about 2 F1 with embedding retrieval and under 1 with the fine-tuned retriever. The retriever needs in-domain training data. Source: [GPT-RE, arXiv 2305.02105](https://arxiv.org/abs/2305.02105)
- Definitions and guidelines in the prompt: GoLLIE zero-shot 42.3 to 55.3 average F1 (+13.0). Of that, removing candidate examples from guidelines costs 5.4. Paraphrasing, masking and shuffling were not significant. Source: [GoLLIE, arXiv 2310.03668](https://arxiv.org/abs/2310.03668)
- SciER: label definitions and guideline notes improved all tasks for Llama3-70B, and pipeline prompting beat joint prompting. Exact values only in a figure. Source: [SciER, arXiv 2410.21155](https://arxiv.org/abs/2410.21155)

Fine-tuning on in-domain examples
- NuNER (125M encoder, few-shot fine-tuning, Table 3, token-level macro F1 averaged over 4 datasets): 39.37 at 1 example per type, 59.60 at 4, 64.78 at 8, 67.84 at 16, 71.53 at 64. Plain RoBERTa: 24.46, 44.65, 52.56, 58.12, 65.42. Against in-context GPT-3.5, NuNER overtakes at 16 to 32 words per entity type. Against GPT-4 at 8 words per type NuNER is still lower (78.67 versus 85.35 on MIT Restaurant). Source: [NuNER, arXiv 2402.15343](https://arxiv.org/abs/2402.15343)
- Fine-tuned Flan-T5-large on GPT-3-generated explanations: CoNLL04 75.28 to 80.76, ADE 83.15 to 92.17. Source: [arXiv 2305.05003](https://arxiv.org/abs/2305.05003)
- Qwen2.5-7B on SciER: zero-shot strict relation F1 7.09, after supervised fine-tuning on the SciER training set 41.01. Source: [arXiv 2505.22068](https://arxiv.org/abs/2505.22068)
- Qwen2.5-14B over 8 relation datasets: zero-shot 37.8, in-context 56.4, supervised fine-tuning 63.3 average micro-F1. Fine-tuning cut the false-assignment rate on no-relation pairs from 80.7% to 42.5%. Source: [DEPTH, arXiv 2508.14391](https://arxiv.org/abs/2508.14391)
- A 2025 paper claims a 1B LLaMA-based model fine-tuned on "a few hundred to one thousand samples per task" beats strong baselines on JSON, KG and NER extraction. Abstract only, no numbers: not verified. Source: [arXiv 2509.08381](https://arxiv.org/abs/2509.08381)

### Inferences
- Ranked by verified effect size on relation precision: (1) per-candidate verification or QA reformulation, roughly +14 to +28 precision points zero-shot on TACRED (33.8 to 47.7 or 62.2). (2) Constrained decoding to a closed entity and relation vocabulary, +18 to +26 precision points for 7B to 33B models, measured on one synthetic benchmark. (3) In-domain fine-tuning, the only technique shown to move small models to supervised level. (4) Self-consistency and second-pass refinement, about +2 to +5 F1. (5) Self-verification by the same model, weakest, consistent with what the team already knows.
- Structured output should keep any reasoning or evidence field before the answer field. The JSON-mode degradation was traced to answer-first key order, and offsets should be avoided in favor of quoting the span text and matching it afterward.
- Exact-substring grounding checks are a cheap filter for invented entities but over-reject by a wide margin (65% flagged versus under 2% real). They need a fuzzy or judged fallback, otherwise the measured "hallucination rate" is mostly normalization.
- Evidence for NLI filters on LLM-extracted triples is thin: one abstract (P 88, R 44) and one unverified workshop number. The team should measure this itself rather than assume a size.

### Gaps
- No verified ablation was found that isolates "require an evidence quote per triple" and reports precision with and without it.
- No verified study of multi-model ensembles (voting across different LLMs) for triple precision was found.
- No study was found that reports precision gain per few hundred in-domain relation examples as a learning curve for a current small LLM. The NuNER curve is for NER only.
- AEVS (MDPI Computers 2026) and an SSW 2026 ontology-aware validator were surfaced by search but not opened: not verified.

## 7. Achievable precision and recall for relation triples on out-of-domain technical documents without in-domain training

### Takeaway
No paper measures this directly on specs, wikis or design notes. The closest measured evidence (scientific full text, zero-shot or few-shot, strict matching) puts end-to-end triple F1 at about 7 to 41, while lenient per-triple faithfulness judgments of the same kind of output run from about 85% to 99%.

### Cited Findings
- SciER, strict end-to-end relation F1 without training on SciER. Zero-shot: Qwen2.5-7B 7.09, Qwen2.5-32B 17.10, Gemini 2.0 38.12. Zero-shot pipeline Qwen2-72B 25.76 in-domain test and 28.13 out-of-domain test. Few-shot pipeline best: Qwen2-72B 41.22 and 37.13. Supervised with in-domain training: 61.10 in-domain and 58.32 out-of-domain. Sources: [arXiv 2505.22068](https://arxiv.org/abs/2505.22068); [SciER, arXiv 2410.21155](https://arxiv.org/abs/2410.21155)
- Supervised models moved to new documents of the same genre lose about 10 NER F1 (PURE 81.60 to 71.99, PL-Marker 83.31 to 73.93) and 1 to 3 strict relation F1. Source: [SciER, arXiv 2410.21155](https://arxiv.org/abs/2410.21155)
- Relation annotator agreement on scientific text: SciERC kappa 67.8%, SciER 70.8% to 73.8%. Sources: [arXiv 1808.09602](https://arxiv.org/abs/1808.09602); [arXiv 2410.21155](https://arxiv.org/abs/2410.21155)
- SciERC relation classification with gold entities, no fine-tuning of the LLM: GPT-3 with random demonstrations 17.92 micro-F1, Qwen2.5-14B zero-shot 17.3, Qwen2.5-14B in-context 43.7, QA4RE text-davinci-003 51.7 and SumAsk ChatGPT 55.8 (both reproduced by the DEPTH authors). Sources: [GPT-RE, arXiv 2305.02105](https://arxiv.org/abs/2305.02105); [DEPTH, arXiv 2508.14391](https://arxiv.org/abs/2508.14391)
- Zero-shot relation classification with entities given, general domain, without the no-relation class: precision 43 to 62, recall 54 to 79 on TACRED. Sources: [arXiv 2310.05028](https://arxiv.org/abs/2310.05028); [arXiv 2305.11159](https://arxiv.org/abs/2305.11159)
- Zero-shot document-level extraction with a schema, general domain: GPT-4 Turbo 28 to 32 F1 on Re-DocRED. Source: [arXiv 2406.07444](https://arxiv.org/abs/2406.07444)
- Ontology-given fact extraction with a 13B model, exact match: P 0.34 to 0.38, R 0.27 to 0.34. Source: [Text2KGBench, arXiv 2308.02357](https://arxiv.org/abs/2308.02357)
- Lenient judgments of open or lightly constrained output: human-judged precision 0.90 to 0.98 for GPT-3.5 open triples on WebNLG, REBEL and Wiki-NRE sentences (EDC Table 2). LLM-judged entity-entity precision 97.66 on scientific papers with recall 89.89 (AutoSchemaKG). GenRES factualness on biomedical abstracts 93.5 to 98 for the better models and 62 to 85 for weaker 7B models. Sources: [EDC, arXiv 2404.03868](https://arxiv.org/abs/2404.03868); [AutoSchemaKG, arXiv 2505.23628](https://arxiv.org/abs/2505.23628); [GenRES, arXiv 2402.10744](https://arxiv.org/abs/2402.10744)
- Precision is not stable over time or source: on June 2023 Reuters headlines GPT-3 precision fell from 78.31 to 62.01 and fine-tuned Flan-T5 from 81.22 to 74.70. Source: [arXiv 2305.05003](https://arxiv.org/abs/2305.05003)
- Exact-match scoring undercounts: 37% to 52% of "false positives" were judged correct by humans (Wadhwa), and a 2026 DocRED study says triple F1 "systematically underestimates extraction quality". Sources: [arXiv 2305.05003](https://arxiv.org/abs/2305.05003); [ACL Anthology 2026.kallm-1.21](https://aclanthology.org/2026.kallm-1.21/)
- AutoSchemaKG lists "extremely technical domains" as a limitation. KGGen says domain-specific fields may limit extraction quality. Sources: [arXiv 2505.23628](https://arxiv.org/abs/2505.23628); [arXiv 2502.09956](https://arxiv.org/abs/2502.09956)

### Inferences
- A defensible planning range for a closed relation list on technical documents with no in-domain training, scored strictly against complete human labels: end-to-end triple F1 roughly 25 to 40 with a strong frontier model and careful prompting, and roughly 5 to 25 with a prompted small local model. This is my extrapolation from SciER and Re-DocRED, not a measured result for specs or wikis.
- "Is each emitted triple supported by the text" precision can plausibly reach 85% to 95% for a good model, because that is what lenient human and LLM judges report. The cost is unknown recall and vague or redundant relations. The two numbers answer different questions and both should be reported.
- Relation annotator agreement of about 68 to 74% bounds what any evaluation on such text can resolve. A target above that level cannot be verified with a single annotator.
- Any precision claim needs the judging protocol stated: exact match versus human versus LLM judge, whether the no-relation class is included, and whether entities were given.

### Gaps
- No benchmark of relation extraction on software specs, enterprise wikis or design notes was found. This is the main unanswered question.
- No paper was found that reports human-judged precision and recall together for the same LLM output on technical documents.
- Results for the newest frontier models on SciER or SciERC end-to-end extraction were not found. The best verified zero-shot frontier number is Gemini 2.0 at 38.12 strict F1.
