# Open-source tools, pretrained models and datasets for a local Korean / Korean-English entity-and-relation extractor (checked 2026-12-02)

Method note for the report writer. Licence, last-push date, star count, parameter count, download count and split sizes were read on 2026-12-02 from the GitHub REST API (`api.github.com/repos/<repo>`), the Hugging Face Hub API (`huggingface.co/api/models|datasets/<id>`, `datasets-server.huggingface.co/size|info`), PyPI JSON (`pypi.org/pypi/<pkg>/json`) and raw LICENSE/README files. The linked URL is the human-readable page for the same object. "Downloads" on Hugging Face means the Hub's rolling last-month counter. Nothing was downloaded. Items marked "not verified" could not be opened or confirmed. Items under "Inferences" are my reasoning, not source statements.

## 1. Extraction toolkits and pipelines

### Takeaway
No off-the-shelf supervised model does joint entity+relation extraction for Korean with a commercial-friendly licence and a published Korean score. The usable building blocks are (a) Apache-2.0 zero-shot encoders (GLiNER multi v2.1, GLiNER2 / GLiNER2.5 multi, GLiNER-relex) whose Korean quality is unpublished and, for GLiNER multi, measured as poor on a Korean set, and (b) LLM-prompt pipelines (LangExtract, GraphRAG, LightRAG, Graphiti, KGGen, iText2KG, AutoSchemaKG) whose quality depends entirely on the local LLM. The models with published relation scores (mREBEL, ReLiK, GLiREL, Triplex) are all non-commercial or licence-ambiguous.

### Cited Findings

Zero-shot encoder models (GLiNER family)

- GLiNER library: Apache-2.0, 4,317 stars, last push 2026-11-11, PyPI `gliner` 0.2.30 released 2026-10-31, Python >=3.10 — [GitHub](https://github.com/urchade/GLiNER), [PyPI](https://pypi.org/project/gliner/)
- `urchade/gliner_multi-v2.1`: Apache-2.0, tagged "multilingual" with no language list, trained on `urchade/pile-mistral-v0.1`, 30,308 downloads, last modified 2025-12-08. The card's table says 209M parameters while the safetensors metadata reports 288,949,504. The card reports no multilingual evaluation numbers — [model card](https://huggingface.co/urchade/gliner_multi-v2.1)
- `urchade/gliner_multi` (v1) is CC BY-NC 4.0 (non-commercial) — [model card](https://huggingface.co/urchade/gliner_multi)
- Measured Korean result for generic GLiNER: on the KoNNE dev set at threshold 0.5, "Gliner Multi" scores F1 37.26 and "Gliner Large-v2" F1 24.87, versus 75.99 for the Korean fine-tune `gliner_ko` and 63.50 for Pororo — [taeminlee/gliner_ko card](https://huggingface.co/taeminlee/gliner_ko)
- `knowledgator/gliner-x-large` (864.6M params) and `gliner-x-base` (493.9M params): Apache-2.0, multilingual, last modified 2026-04-29. The language tag list I could read starts with European languages (da, sv, no, cs, pl, lt, et, lv, es, fi, en, de, fr, ...) and was truncated, so Korean coverage is not verified — [gliner-x-large](https://huggingface.co/knowledgator/gliner-x-large), [gliner-x-base](https://huggingface.co/knowledgator/gliner-x-base)
- `knowledgator/gliner-multitask-large-v0.5`: Apache-2.0, language tag English only, 853 downloads — [model card](https://huggingface.co/knowledgator/gliner-multitask-large-v0.5)
- `knowledgator/gliner-relex-large-v1.0`: Apache-2.0, 466,576,896 params, joint zero-shot entity and relation extraction in one forward pass through `model.inference(..., return_relations=True)`, ONNX export supported, no benchmark scores and no language list on the card, examples are English only, last modified 2026-03-22, 3,209 downloads — [model card](https://huggingface.co/knowledgator/gliner-relex-large-v1.0)
- GLiNER2 (Fastino): Apache-2.0, 2,513 stars, last push 2026-11-23, PyPI `gliner2` 2.2.0 released 2026-11-20. Does NER, relation extraction (`extract_relations`), classification, structured JSON extraction, joint entity-relation extraction and long-document extraction. Local training with `ExtractorTrainer` and LoRA adapters (about 2–10 MB) is supported. README says "CPU first ... no GPU required" — [GitHub README](https://github.com/fastino-ai/GLiNER2), [PyPI](https://pypi.org/project/gliner2/)
- GLiNER2 checkpoints: `gliner2-base-v1` 205M (English), `gliner2-large-v1` 340M, `gliner2-multi-v1` about 205M on mDeBERTa-v3-base (HF language tags: fr, en, es, de, it, pt), and the newer boundary-architecture `gliner2.5-small-v1` 74M, `gliner2.5-base-v1` 194M, `gliner2.5-multi-v1` 287M on mDeBERTa-v3-base. All Apache-2.0. GLiNER2.5 cards were last modified 2026-11-05 — [GitHub README](https://github.com/fastino-ai/GLiNER2), [gliner2-multi-v1](https://huggingface.co/fastino/gliner2-multi-v1), [gliner2.5-multi-v1](https://huggingface.co/fastino/gliner2.5-multi-v1)
- `gliner2.5-multi-v1` card names no specific languages (Korean is not named), reports no benchmark numbers, and lists CPU, CUDA and MPS as device options — [model card](https://huggingface.co/fastino/gliner2.5-multi-v1)
- GLiNER2 paper (EMNLP 2025 System Demonstrations): zero-shot CrossNER average F1 0.590 for GLiNER2 versus 0.615 for GLiNER-M and 0.599 for GPT-4o. Zero-shot classification average accuracy 0.72 versus 0.84 for GPT-4o. CPU classification latency 130–208 ms for 5–50 labels. Trained on 254,334 examples (135,698 real documents annotated by GPT-4o plus 118,636 synthetic). The paper does not evaluate relation extraction and makes no multilingual claim — [arXiv 2507.18546](https://arxiv.org/html/2507.18546v1)
- GLiREL: relation classification over given entity spans (it needs NER output as input), spaCy component `nlp.add_pipe("glirel", after="ner")`. README states the code is CC BY-NC-SA 4.0 (non-commercial). PyPI metadata for `glirel` 1.2.1 (2025-04-11) says Apache-2.0. The repository has no LICENSE file and the `jackboyla/glirel-large-v0` card has no licence tag. Last push 2026-03-30, 298 stars — [GitHub README](https://github.com/jackboyla/GLiREL), [PyPI](https://pypi.org/project/glirel/), [model card](https://huggingface.co/jackboyla/glirel-large-v0)
- GLiREL paper: DeBERTa-v3-large encoder, about 467M params, trained on English FineWeb text annotated by Mistral-7B (63,493 texts). With synthetic pretraining, macro F1 is 83.28 / 83.67 / 73.91 on Wiki-ZSL (m=5/10/15) and 94.20 / 87.60 / 84.48 on FewRel. Stated limits: 512-token input shared by text and labels, quadratic growth of entity pairs, poor Re-DocRED result with predicted coreference — [arXiv 2501.03172](https://arxiv.org/html/2501.03172)

Supervised / seq2seq relation and linking models

- REBEL / mREBEL (Babelscape): seq2seq triplet extraction with entity types. Repository has no licence file, last push 2023-11-09. `Babelscape/mrebel-large` (611M params) and `mrebel-base` (484M) carry the HF tag CC BY-NC-SA 4.0 and list Korean among 18 languages, but the card body text says "CC BY-SA 4.0" while linking to the BY-NC-SA deed. `rebel-large` (406M, English) is CC BY-NC-SA 4.0. Cards last modified 2023-06 — [GitHub](https://github.com/Babelscape/rebel), [mrebel-large card](https://huggingface.co/Babelscape/mrebel-large), [rebel-large card](https://huggingface.co/Babelscape/rebel-large)
- mREBEL Korean score: on the SREDFM Korean test set (0.8K sentences, 4.4K triplets, 400 relation types, silver labels) mREBEL400T gets precision 48.5, recall 37.7, micro-F1 42.5, macro-F1 17.3. Overall micro-F1 across 18 languages is 52.7. Korean has no human-revised RED-FM test set — [RED-FM paper, arXiv 2306.09802](https://arxiv.org/html/2306.09802)
- The mREBEL card warns that the `translation` pipeline it uses is not supported in transformers v5, so the model must be loaded directly or with a v4.x release — [mrebel-large card](https://huggingface.co/Babelscape/mrebel-large)
- ReLiK (Sapienza): retriever-reader for entity linking, relation extraction and closed IE. README says "data and software are licensed under Creative Commons Attribution-NonCommercial-ShareAlike 4.0". PyPI metadata says "Apache" and the `relik-ie/*` model cards are tagged apache-2.0. Reported NYT micro-F1 95.0 (ReLiK Large) versus REBEL 93.1. English examples only. PyPI `relik` 1.0.7 (2024-09-12) requires Python >=3.10,<3.12. Last push 2025-07-29 — [GitHub README](https://github.com/SapienzaNLP/relik), [PyPI](https://pypi.org/project/relik/), [relik-relation-extraction-small card](https://huggingface.co/relik-ie/relik-relation-extraction-small)
- UIE (universal-ie/UIE): no licence file, last push 2022-07-30 — [GitHub](https://github.com/universal-ie/UIE)
- InstructUIE: MIT, 398 stars, last push 2025-02-28 — [GitHub](https://github.com/BeyonderXX/InstructUIE)
- DeepKE (ZJU): MIT, 4,485 stars, last push 2026-07-13, but PyPI `deepke` 2.2.7 dates from 2023-09-21. Covers NER, RE, attribute and event extraction plus LLM modules (DeepKE-LLM, OneKE, KnowLM). Languages stated are Chinese and English only. OneKE is built on Chinese-Alpaca-2-13B — [GitHub README](https://github.com/zjunlp/DeepKE), [PyPI](https://pypi.org/project/deepke/)
- OneKE repo: MIT, last push 2025-07-28. IEPile repo: LICENSE file is CC BY-NC-SA 4.0 — [OneKE](https://github.com/zjunlp/OneKE), [IEPile](https://github.com/zjunlp/IEPile)
- OpenNRE: MIT, 4,465 stars, last push 2024-01-10, no `opennre` package on PyPI — [GitHub](https://github.com/thunlp/OpenNRE)
- Stanza: Apache-2.0 (LICENSE file), 1.15.1 released 2026-11-14. Its NER model table lists 33 languages and Korean is not among them — [GitHub](https://github.com/stanfordnlp/stanza), [NER models page](https://stanfordnlp.github.io/stanza/ner_models.html)
- spaCy: MIT, 3.8.18 released 2026-10-26. `spacy-llm` 0.7.4 (MIT) released 2026-03-24 — [spaCy PyPI](https://pypi.org/project/spacy/), [spacy-llm PyPI](https://pypi.org/project/spacy-llm/)

Small generative models trained for triples or structured extraction

- Triplex (SciPhi): fine-tune of Phi-3 3.8B, extracts triples for user-given entity types and predicates. Licence CC BY-NC-SA 4.0 with a stated waiver for organisations under USD 5M annual revenue. Runs through Ollama or llama.cpp with `SciPhi/Triplex:Q4_K_M`. Languages not stated. Only textual claims are "98% cost reduction" and outperforming GPT-4 "at 1/60th the cost"; chart figures are not in text. Citation year 2024 — [model card](https://huggingface.co/SciPhi/Triplex)
- `EmergentMethods/Phi-3-mini-4k-instruct-graph` (3.8B params): CC BY-NC-SA 4.0, English, last modified 2024-08-15 — [model card](https://huggingface.co/EmergentMethods/Phi-3-mini-4k-instruct-graph)
- NuExtract (NuMind): MIT. `NuExtract-1.5` is 3.82B params and tagged multilingual. `NuExtract-2.0-2B` is 2.21B params. `NuExtract-2.0-4B` (3.75B) is based on Qwen2.5-VL-3B-Instruct. Cards last modified 2026-05-19 — [NuExtract-1.5](https://huggingface.co/numind/NuExtract-1.5), [NuExtract-2.0-2B](https://huggingface.co/numind/NuExtract-2.0-2B), [NuExtract-2.0-4B](https://huggingface.co/numind/NuExtract-2.0-4B)
- A web search surfaced a community LoRA adapter `rst0070/tiny-graph-extractor-qwen3.5-0.8b-lora` for (subject, relation, object) extraction; the Hub API call for it failed, so licence and quality are not verified — [search hit](https://huggingface.co/rst0070/tiny-graph-extractor-qwen3.5-0.8b-lora)

LLM-prompt pipelines

- LangExtract (Google): Apache-2.0, 39,430 stars, last push 2026-12-01, PyPI 1.7.2 released 2026-11-07. Few-shot, schema-by-example extraction with character-offset grounding (`char_interval`; ungrounded extractions get `None`). No dedicated relation feature; relations are modelled as an extraction class or attributes. Ollama is supported without an API key, but the README says Ollama does not support `output_schema`. README does not discuss CJK tokenisation — [GitHub README](https://github.com/google/langextract), [PyPI](https://pypi.org/project/langextract/)
- KGGen (Stanford STAIR): README says MIT, but the repository has no LICENSE file and the GitHub API reports no licence. 1,302 stars, last push 2026-03-24, PyPI `kg-gen` 0.4.0 released 2025-09-30. Uses LiteLLM and DSPy, local example `ollama_chat/deepseek-r1:14b`, has an entity/edge clustering step. README gives no MINE scores — [GitHub README](https://github.com/stair-lab/kg-gen), [PyPI](https://pypi.org/project/kg-gen/)
- EDC (Extract-Define-Canonicalize): MIT, 200 stars, last push 2024-08-13 — [GitHub](https://github.com/clear-nus/edc)
- Microsoft GraphRAG: MIT, 36,804 stars, last push 2026-12-01, PyPI 3.3.0 released 2026-10-08, Python >=3.11,<3.14. Models are called through LiteLLM and the model "must support returning structured outputs adhering to a JSON schema". Docs say proxied models such as Ollama "frequently" give malformed JSON and that OpenAI models are the most tested. Example config uses entity types organization, person, geo, event — [GitHub](https://github.com/microsoft/graphrag), [models config docs](https://microsoft.github.io/graphrag/config/models/)
- LightRAG: MIT, 40,981 stars, last push 2026-12-01, PyPI `lightrag-hku` 1.5.8 released 2026-11-23. Indexing extracts entities and relations with descriptions per chunk. README says "For local deployment, Qwen3-30B-A3B-Instruct is a reasonable minimum" and that a model under about 50 tokens/s may time out. `SUMMARY_LANGUAGE` sets the language of entity/relation names and summaries (examples: Chinese, English). Korean is not mentioned — [GitHub README](https://github.com/HKUDS/LightRAG), [PyPI](https://pypi.org/project/lightrag-hku/)
- nano-graphrag: MIT, 4,015 stars, last push 2026-01-27, PyPI 0.0.8.2 from 2024-10-19 — [GitHub](https://github.com/gusye1234/nano-graphrag), [PyPI](https://pypi.org/project/nano-graphrag/)
- AutoSchemaKG / `atlas-rag`: MIT per GitHub API, 852 stars, last push 2026-04-29, PyPI 0.0.5.post1 from 2026-01-14. Extracts entity and event triples and induces a schema by conceptualisation. Example runs local `meta-llama/Llama-3.1-8B-Instruct`. README says a multilingual guide covers "Chinese, Japanese, Korean, and more" without Korean scores — [GitHub README](https://github.com/HKUST-KnowComp/AutoSchemaKG), [PyPI](https://pypi.org/project/atlas-rag/)
- iText2KG / ATOM: Apache-2.0 per GitHub API, 981 stars, last push and PyPI 1.1.0 on 2026-09-04. ATOM splits text into atomic facts and extracts (subject, predicate, object, t_start, t_end). Entity merge by exact match or embedding cosine (threshold 0.8). Works with any LangChain chat model. Self-reported gains: about 31% factual exhaustivity, 93.8% lower latency than Graphiti — [GitHub README](https://github.com/AuvaLab/itext2kg), [PyPI](https://pypi.org/project/itext2kg/)
- Graphiti (Zep): Apache-2.0 per GitHub API, 33,232 stars, last push 2026-12-01, PyPI `graphiti-core` 0.32.1 released 2026-11-24. Extracts entity nodes and temporally valid fact edges, supports Pydantic-defined entity and edge types. Needs Neo4j, FalkorDB, Neptune or an embedded backend. README says it "works best with LLM services that support Structured Output" and that very small local models often return JSON that does not match the schema — [GitHub README](https://github.com/getzep/graphiti), [PyPI](https://pypi.org/project/graphiti-core/)
- LlamaIndex and LangChain: `llama-index-core` 0.14.26 released 2026-11-13. `langchain-experimental` 0.4.2 (MIT) released 2026-05-22. A Korean tutorial documents LangChain's `LLMGraphTransformer` with allowed node and relationship types — [llama-index-core PyPI](https://pypi.org/project/llama-index-core/), [langchain-experimental PyPI](https://pypi.org/project/langchain-experimental/), [wikidocs tutorial](https://wikidocs.net/319221)

### Inferences
- The multilingual GLiNER, GLiNER2 and GLiNER2.5 checkpoints use mDeBERTa-v3-base, whose pretraining data includes Korean, so they will tokenise and process Korean. No source gives a Korean score for GLiNER2/2.5 or GLiNER-relex, and the one Korean measurement for generic GLiNER (F1 37.26 on KoNNE) is weak. Treat them as candidates to benchmark or fine-tune, not as ready components.
- The Apache-2.0 route for encoder-based relation extraction is GLiNER2 / GLiNER2.5 or `gliner-relex`. GLiREL, ReLiK and mREBEL each have a non-commercial statement somewhere in their own materials, and where the README and the PyPI/HF metadata disagree the stricter reading is the safe one.
- All encoder models above are PyTorch checkpoints of 74M–865M parameters, so CPU or MPS inference on Apple Silicon should work. Only the GLiNER2.5 card states MPS explicitly. ReLiK is the weakest fit (Python <3.12 pin, FAISS, 2024 release).
- LLM-prompt pipelines (GraphRAG, LightRAG, Graphiti) are tuned for hosted models. Their own docs warn about small local models, and LightRAG's stated 30B-class minimum is a practical ceiling test for a single Mac.
- Stale by last-push date: UIE (2022), REBEL repo (2023), OpenNRE (2024-01), EDC (2024-08), ReLiK (2025-07), InstructUIE (2025-02). Actively maintained in the last month: GLiNER, GLiNER2, LangExtract, GraphRAG, LightRAG, Graphiti.

### Gaps
- USM: I found no open repository or weights and did not verify one way or the other.
- CJK / Korean behaviour of LangExtract's alignment step is not documented in its README.
- EDC, nano-graphrag and LlamaIndex extractor benchmark scores were not opened.
- Triplex last-updated date and its benchmark numbers (chart only) not verified; the Hub API call for the repo returned an unparsable response.
- KGGen MINE score and GraphRAG auto prompt-tuning language option were not on the pages I read.
- Whether spacy-llm ships a relation task was not re-verified today.

## 2. Korean-specific open-source components

### Takeaway
Korean has solid, permissively licensed morphology (Kiwi) and one licence-clean NER pipeline with a published score (spaCy `ko_core_news_lg`, NER F 85.3 on KLUE types), but relation extraction, coreference, entity linking, SRL and OpenIE have no maintained, runnable open-source models that I could find. Community KLUE-RE checkpoints on Hugging Face have double-digit monthly downloads and mostly no licence tag.

### Cited Findings

Morphology and tokenisation

- Kiwi: Apache-2.0 from the version after 0.23.2; "0.23.2 이하 버전은 LGPL 라이센스로 배포되었으며, 해당 버전에는 계속 LGPL이 적용됩니다". Core repo last push 2026-11-23, 813 stars. `kiwipiepy` 0.25.1 released 2026-11-20, Python >=3.9 — [Kiwi README](https://github.com/bab2min/Kiwi), [kiwipiepy PyPI](https://pypi.org/project/kiwipiepy/)
- kiwipiepy features: morphological analysis with Sejong tags, sentence splitting, spacing and typo correction, unregistered-word extraction, user dictionary, Latin text tagged `SL` with a `script` field. It has no named-entity recogniser; proper nouns come from NNP tags and a bundled Wikipedia-title dictionary. The README summary I read says the optimised CoNg model kernels target x86-64 and Arm64 "may run slowly or throw errors" — [kiwipiepy README](https://github.com/bab2min/kiwipiepy)
- MeCab-ko bindings: `python-mecab-ko` 1.3.7, BSD-3-Clause, released 2024-07-14. `mecab-ko` 1.0.3, BSD, released 2026-10-28 — [python-mecab-ko PyPI](https://pypi.org/project/python-mecab-ko/), [mecab-ko PyPI](https://pypi.org/project/mecab-ko/)
- Khaiii (Kakao): Apache-2.0, 1,455 stars, GitHub API reports last push 2026-10-10 — [GitHub](https://github.com/kakao/khaiii)
- KoNLPy: GPL v3 or later (LICENSE file and PyPI), latest PyPI 0.6.0 from 2022-01-02, repo last push 2023-08-28 — [GitHub](https://github.com/konlpy/konlpy), [PyPI](https://pypi.org/project/konlpy/)
- Bareun: the Python client `bareunpy` 2.2.0 is BSD-3-Clause, released 2026-11-24. The vendor site describes a cloud API with login-issued API keys and does not state an open-source licence for the engine — [bareunpy PyPI](https://pypi.org/project/bareunpy/), [bareun.ai](https://bareun.ai/)
- Pororo (Kakao Brain): repository archived, last push 2022-03-23, Apache-2.0, PyPI 0.4.2 from 2021-02-17 requiring Python >=3.6 — [GitHub](https://github.com/kakaobrain/pororo), [PyPI](https://pypi.org/project/pororo/)
- kss (sentence splitter): BSD-3-Clause, 6.0.6 released 2025-11-13 — [PyPI](https://pypi.org/project/kss/)

NER

- KLUE baselines for NER (entity F1 / char F1): KoELECTRA-base 86.11 / 92.56, KLUE-RoBERTa-large 85.00 / 91.86, KLUE-RoBERTa-base 84.60 / 91.44, KLUE-BERT-base 83.97 / 91.39, XLM-R-large 82.27 / 93.22 — [KLUE README](https://github.com/KLUE-benchmark/KLUE)
- spaCy `ko_core_news_lg` 3.8.0: CC BY-SA 4.0, 220 MB, NER F 85.27 (P 86.84, R 83.75), labels DT, LC, OG, PS, QT, TI, trained on UD Korean Kaist v2.8 and KLUE v1.1.0. `ko_core_news_sm` 3.8.0 is 13 MB with NER F 71.52 — [spacy-models meta, lg](https://github.com/explosion/spacy-models/blob/master/meta/ko_core_news_lg-3.8.0.json), [spacy-models meta, sm](https://github.com/explosion/spacy-models/blob/master/meta/ko_core_news_sm-3.8.0.json)
- Most-downloaded Korean NER fine-tunes found by Hub search (downloads last month, licence tag):
  - `Leo97/KoELECTRA-small-v3-modu-ner`: 138,150 downloads, no licence stated, 14.1M params, trained on the NIKL 2021 named-entity corpus, 15 TTA types, validation F1 0.8339 (P 0.8232, R 0.8449) — [model card](https://huggingface.co/Leo97/KoELECTRA-small-v3-modu-ner)
  - `atonlee/koelectra-ko-pii-ner`: 2,640 downloads, Apache-2.0, PII-oriented — [model card](https://huggingface.co/atonlee/koelectra-ko-pii-ner)
  - `monologg/koelectra-base-v3-naver-ner`: 1,324 downloads, no licence tag, last modified 2020-11-30 — [model card](https://huggingface.co/monologg/koelectra-base-v3-naver-ner)
  - `vmaca123/korean-pii-ner-v3`: 740 downloads, CC BY-SA 4.0 — [model card](https://huggingface.co/vmaca123/korean-pii-ner-v3)
  - `ScatterRaven/klue-ner-koelectra`: 403 downloads, Apache-2.0; roughly ten near-identically named `*/klue-ner-koelectra` repos were all uploaded on 2025-08-06 — [model card](https://huggingface.co/ScatterRaven/klue-ner-koelectra)
  - `soddokayo/klue-roberta-large-klue-ner`: 302 downloads, no licence tag — [model card](https://huggingface.co/soddokayo/klue-roberta-large-klue-ner)
  - `bespin-global/klue-roberta-base-ner`: 131 downloads, CC BY-NC 4.0 (non-commercial) — [model card](https://huggingface.co/bespin-global/klue-roberta-base-ner)
- Base encoders: `klue/bert-base` CC BY-SA 4.0 (111M params, 62,343 downloads), `klue/roberta-large` 337M params with no licence in card metadata, `monologg/koelectra-base-v3-discriminator` Apache-2.0 — [klue/bert-base](https://huggingface.co/klue/bert-base), [klue/roberta-large](https://huggingface.co/klue/roberta-large), [koelectra-base-v3](https://huggingface.co/monologg/koelectra-base-v3-discriminator)
- Korean GLiNER fine-tunes:
  - `taeminlee/gliner_ko`: CC BY-NC 4.0 ("trained for research purposes"), KoNNE dev P 72.51 / R 79.82 / F1 75.99, 79 downloads, needs `python-mecab-ko` — [model card](https://huggingface.co/taeminlee/gliner_ko)
  - `lots-o/gliner-bi-ko-xlarge-v1`: CC BY-SA 4.0, bi-encoder with text encoder `team-lucid/deberta-v3-xlarge-korean` and label encoder `BAAI/bge-m3`, datasets listed are NIKL 모두의 말뭉치 and KoNNE, KoNNE dev P 84.73 / R 77.71 / F1 81.07. `gliner-bi-ko-small-v1` F1 77.67. 26 and 20 downloads, last modified 2025-09-23 — [xlarge card](https://huggingface.co/lots-o/gliner-bi-ko-xlarge-v1), [small card](https://huggingface.co/lots-o/gliner-bi-ko-small-v1)

Relation extraction

- KLUE baselines for RE (micro F1 / AUPRC): KLUE-RoBERTa-large 71.13 / 72.98, KLUE-RoBERTa-base 67.65 / 68.55, KLUE-BERT-base 66.44 / 66.17, KoELECTRA-base 62.85 / 58.94, XLM-R-large 58.39 / 61.15 — [KLUE README](https://github.com/KLUE-benchmark/KLUE)
- Hub search for "klue re" and "korean relation" returns only low-use checkpoints: `ainize/klue-bert-base-re` (41 downloads, no licence tag, 2021), `jinmang2/roberta-large-klue-re-tapt-vocab50004` (28), `datawhales/korean-relation-extraction` (26), `chnaaam/korean-relation-extraction` (24) — [ainize/klue-bert-base-re](https://huggingface.co/ainize/klue-bert-base-re), [datawhales](https://huggingface.co/datawhales/korean-relation-extraction), [chnaaam](https://huggingface.co/chnaaam/korean-relation-extraction)

Coreference, SRL, entity linking, OpenIE

- Web search found papers but no maintained runnable Korean coreference model. KoCoNovel (50 novels, 178K tokens, character coreference) publishes data under CC BY-SA 4.0 — [KoCoNovel paper](https://arxiv.org/abs/2404.01140), [KoCoNovel LICENSE](https://github.com/storidient/KoCoNovel)
- "Fast End-to-end Coreference Resolution for Korean" (Findings of EMNLP 2020) is a BERT plus pointer-network model; no code link surfaced in search — [ACL Anthology](https://aclanthology.org/2020.findings-emnlp.237)
- `HBNU-NLP/Korean-CoreferenceResolution` on the Hub is an empty dataset with no card — [dataset page](https://huggingface.co/datasets/HBNU-NLP/Korean-CoreferenceResolution)
- Korean SRL: a 2024 LREC-COLING paper converts the Sejong verb dictionary to a CoNLL-style SRL dataset; code availability not confirmed — [ACL Anthology](https://aclanthology.org/2024.lrec-main.65)
- Korean entity linking: Kim and Choi (CoNLL 2015) describe an unsupervised system; the search result notes the lack of a gold-standard Korean EL dataset at that time — [ACL Anthology](https://aclanthology.org/K15-1014/)
- Hub API searches for "korean coreference", "korean srl" and "korean entity linking" models returned zero results — [Hub model search](https://huggingface.co/models?search=korean+coreference)

Keyphrase and term extraction

- KeyBERT: MIT, 4,225 stars, last push 2026-11-25, PyPI 0.9.0 from 2025-02-07 — [GitHub](https://github.com/MaartenGr/KeyBERT), [PyPI](https://pypi.org/project/keybert/)
- KR-WordRank: LGPL-3.0 (LICENSE file), PyPI 1.0.3 from 2020-07-22, repo last push 2026-11-13 — [GitHub](https://github.com/lovit/KR-WordRank), [PyPI](https://pypi.org/project/krwordrank/)
- soynlp: LGPL-3.0 (LICENSE file), PyPI 0.0.493 from 2019-08-25, repo last push 2026-10-04 — [GitHub](https://github.com/lovit/soynlp), [PyPI](https://pypi.org/project/soynlp/)

### Inferences
- The six KLUE entity types (person, location, organisation, date, time, quantity) do not cover software or technical concepts, so KLUE-trained NER (including spaCy's Korean pipeline) will only supply a baseline and generic entities for technical documents.
- The 30 KLUE-RE classes are person/organisation relations (TACRED-style). A KLUE-RE checkpoint is useful as a benchmark comparator, not as an extractor for technical relations.
- Share-alike terms (CC BY-SA 4.0) on KLUE-derived models and on the `lots-o` GLiNER fine-tunes permit commercial use but may impose share-alike on derivatives; the team needs a licence reading before redistribution.
- `Leo97/KoELECTRA-small-v3-modu-ner` is the most-used Korean NER checkpoint but has no licence and is trained on NIKL data that requires a signed agreement, so its redistribution status is unclear.
- For mixed Korean-English text, Kiwi's `SL` tagging gives a cheap way to isolate Latin-script terms as entity candidates. The Arm64 performance caveat needs a local check because it comes from one README passage.

### Gaps
- Bareun engine licence, pricing and offline availability: not verified (vendor page did not state them).
- Whether Khaiii's 2026-10 "last push" reflects real maintenance was not checked.
- No Korean OpenIE tool found in two searches.
- KeyBERT-with-Korean-embedding accuracy numbers: none found.
- ETRI and other institute analysers (SRL, coreference via API) were not investigated.

## 3. Datasets for training and benchmarking

### Takeaway
Freely redistributable Korean data with entity or relation labels is limited to KLUE (CC BY-SA 4.0; 6 entity types, 30 relation classes) and silver sets (SREDFM-ko, WikiANN-ko). The richer NIKL and AI Hub corpora require an application and forbid or restrict redistribution, and I found no Korean or Korean-English technical-domain IE dataset with open terms.

### Cited Findings

Korean, open licence

- KLUE: CC BY-SA 4.0. NER 21,008 train / 5,000 validation, tags DT, LC, OG, PS, QT, TI. RE 32,470 train / 7,765 validation with 30 labels including `no_relation` (`org:*` and `per:*` types). NLI 24,998 train / 3,000 validation. Only train and validation splits are on the Hub. 5,803 downloads — [HF dataset](https://huggingface.co/datasets/klue/klue), [KLUE repo](https://github.com/KLUE-benchmark/KLUE)
- KorNLI / KorSTS (Kakao Brain): CC BY-SA 4.0. KorNLI has 392,702 (MNLI) and 550,152 (SNLI) machine-translated training pairs and XNLI 2,490 validation / 5,010 test — [HF kor_nli](https://huggingface.co/datasets/kakaobrain/kor_nli), [GitHub](https://github.com/kakaobrain/kor-nlu-datasets)
- SREDFM (Babelscape): CC BY-SA 4.0, 18 languages including Korean, 400 relation types, 13 entity types, more than 40M triplets overall. Korean config: 213,659 train / 917 validation / 803 test rows, about 1M Korean triplets. Labels are automatically produced (silver). The human-revised RED-FM covers only ar, de, en, es, fr, it, zh with 32 relation types — [HF SREDFM](https://huggingface.co/datasets/Babelscape/SREDFM), [RED-FM paper](https://arxiv.org/html/2306.09802), [HF REDFM](https://huggingface.co/datasets/Babelscape/REDFM)
- WikiANN (PAN-X) Korean: 20,000 train / 10,000 validation / 10,000 test, licence field "unknown" — [HF wikiann](https://huggingface.co/datasets/unimelb-nlp/wikiann)
- KoCoNovel coreference: CC BY-SA 4.0, 178K tokens from 50 novels — [paper](https://arxiv.org/abs/2404.01140), [repo](https://github.com/storidient/KoCoNovel)
- `nlp-kmu/kor_ner`: MIT tag on the Hub, 210 downloads — [HF dataset](https://huggingface.co/datasets/nlp-kmu/kor_ner)

Korean, restricted

- HistRED (ACL 2023): CC BY-NC-ND 4.0 (non-commercial, no derivatives). Korean and Hanja text from Joseon travel diaries (Yeonhaengnok), 1K–10K records, 13.5 MB, 1,625 downloads. The GitHub repo has no licence file — [HF dataset](https://huggingface.co/datasets/Soyoung/HistRED), [GitHub](https://github.com/dudrrm/HistRED)
- KMOU NER corpus: "DO NOT use this dataset for commercial use. MIT License for non-commercial use." — [LICENSE](https://github.com/kmounlp/NER)
- KoCHET (cultural heritage NER, RE, entity typing): described in search results as for non-commercial research only (snippet-level, card not opened) — [arXiv 2209.00367](https://arxiv.org/abs/2209.00367), [GitHub](https://github.com/gyeongmin47/kochet)
- NIKL 모두의 말뭉치: the request page lists 개체명 분석 말뭉치 2020 (v2.1), 2021 (v1.0), 2022 (v1.1); 개체명 분석 말뭉치 개체 연결 2021 (v1.2) and 2022 (v1.1) with Wikipedia links; 상호 참조 해결 말뭉치 2019 (v1.0); 의미역 분석 말뭉치 (v1.0) and 2025 (v1.0); 무형 대용어 복원 말뭉치 2020, 2024, 2025; 구문 분석 말뭉치 (v2.0), 2024, 2025; 일상 대화 말뭉치 추출 지식그래프 2025 (v1.0). Access is by application with name, affiliation, nationality, purpose and usage period, administrator review, then a signed 말뭉치 이용 약정서 before download. Organisations must first send an official letter. The page showed a maintenance notice saying applications could not be submitted at the time of reading — [NIKL corpus request page](https://kli.korean.go.kr/corpus/main/requestMain.do)
- AI Hub usage policy: data may be used "인공지능 학습모델의 학습용으로만"; passing it to any party not approved by the performing organisation and NIA is prohibited ("열람하게 하거나 제공, 양도, 대여, 판매하여서는 안됩니다"); overseas entities and overseas transfer need a separate agreement; sale or other commercial use needs separate agreement with the performing organisation; use must credit NIA, including in derivative works — [AI Hub 이용정책](https://www.aihub.or.kr/intrcn/guid/usagepolicy.do?currMenu=151&topMenu=105)

Multilingual sets, Korean coverage checked

- MultiTACRED: languages are ar, de, es, fi, fr, hi, hu, ja, pl, ru, tr, zh. Korean is not included. Licence field "other"; code repo MIT — [HF dataset](https://huggingface.co/datasets/DFKI-SLT/multitacred), [GitHub](https://github.com/DFKI-NLP/MultiTACRED)
- MultiCoNER v2: CC BY 4.0, languages bn, zh, de, en, es, fa, fr, hi, it, pt, sv, uk. Korean is not included — [HF dataset](https://huggingface.co/datasets/MultiCoNER/multiconer_v2)
- Universal NER (UNER): CC BY-SA 4.0, languages ceb, da, de, en, hr, pt, ru, sk, sr, sv, tl, zh. Korean is not included — [HF dataset](https://huggingface.co/datasets/universalner/universal_ner)
- CrossRE: Hub copy is English only; code repo GPL-3.0, last push 2024-08-20 — [HF dataset](https://huggingface.co/datasets/DFKI-SLT/cross_re), [GitHub](https://github.com/mainlp/CrossRE)

English technical-domain comparison sets

- Text2KGBench (ISWC 2023): ontology-driven triple extraction. Wikidata-TekGen has 10 ontologies and 13,474 sentences; DBpedia-WebNLG has 19 ontologies and 4,860 sentences. Code Apache-2.0, data CC BY 4.0 per badges (the README sentence mislabels it as "Attribution-ShareAlike 4.0 International (CC BY 4.0)"). Last push 2024-05-06 — [GitHub README](https://github.com/cenguix/Text2KGBench)
- SciERC: 500 scientific abstracts annotated with entities, relations and coreference clusters, six entity types — [SciERC paper](https://arxiv.org/pdf/1808.09602)
- SemEval-2017 Task 10 (ScienceIE): 500 paragraphs from open-access journals in computer science, physics and materials science; entity types Task, Method, Material. Hub copy licence field "other" — [HF science_ie](https://huggingface.co/datasets/DFKI-SLT/science_ie)
- StackOverflow NER: 1,237 question-answer threads annotated with 20 entity types; repo MIT, last push 2022-12-21 — [paper](https://arxiv.org/pdf/2005.01634), [GitHub](https://github.com/jeniyat/StackOverflowNER)

Korean technical-domain and code-switching

- One search found no dataset combining Korean IT/software text with NER and RE labels. Closest hits: TREK (document-level RE from Korean encyclopedia text), a 2022 method paper on Korean trouble-shooting documents with no data release found, the MRL 2021 Korean-English parallel news NER set built on an AI Hub corpus, and HiKE (Korean-English code-switching speech benchmark with software-engineering topics) — [TREK](https://scholar.korea.ac.kr/item/00b33d74-14b6-4277-81a6-ef9404b34745), [MRL 2021 repo](https://github.com/emorynlp/mrl-2021), [HiKE](https://arxiv.org/abs/2509.24613)

### Inferences
- For a benchmark that can be committed to a repository and shared, KLUE (share-alike) and SREDFM-ko are the only Korean relation sets with clear open terms. SREDFM-ko test labels are silver, and mREBEL itself reaches only micro-F1 42.5 on them, so a low score there mixes model error with label noise.
- NIKL and AI Hub data can be used for internal training or evaluation after agreement, but models or test sets derived from them should not be published without checking the signed agreement. AI Hub's "학습용으로만" wording and third-party ban make it unsuitable as a redistributed benchmark.
- Because no open Korean technical-domain IE set surfaced, a hand-labelled in-domain test set remains necessary. English sets (SciERC, StackOverflow NER, Text2KGBench) are useful for sanity-checking a pipeline's English behaviour, not its Korean behaviour.

### Gaps
- The text of the NIKL 말뭉치 이용 약정서 (commercial use, redistribution, publishing derived models) was not found. Two searches returned nothing authoritative, and the request page does not show it.
- I did not find a specific AI Hub relation-extraction or knowledge-graph dataset page, so names, sizes and per-dataset terms are not verified.
- NIKL corpus sizes are not shown on the request page.
- MultiCoNER v1 (which I recall includes Korean), Multi-CrossRE translations, Korean Wikipedia distant-supervision sets (for example Kbox-based sets mentioned in 2019 Korean papers) and CodeKGC data were not verified; Hub API calls for several of these IDs failed.
- SciERC and SemEval-2017 licences and exact relation-type counts not verified from primary pages. A search snippet gives SciERC 8,089 entities / 4,716 relations / 7 relation types and SemEval-2017 2 relation types, from secondary papers.
- KLUE test sets and TREK licence and size not verified.

## 4. Structured-output infrastructure for local LLM extraction

### Takeaway
All major constrained-decoding libraries are permissively licensed and current, and llama.cpp converts JSON Schema to a grammar natively. The measured evidence on quality is mixed and English-only: one benchmark reports gains of up to 4%, one paper reports reasoning losses that a vendor rebuttal attributes to prompt differences, and tokenisation-misalignment papers show the effect is model- and tokenizer-dependent. I found no study on Korean or on Korean extraction.

### Cited Findings
- llama.cpp: MIT, 136,950 stars, last push 2026-12-02. Converts JSON Schema to GBNF at request time via `response_format` on `/chat/completions` or `-j` / `--json-schema` on the CLI. Stated caveats: "The JSON schema is only used to constrain the model output and is not injected into the prompt"; unsupported schema features "are skipped silently"; `additionalProperties` defaults to false; remote `$ref` is unsupported in the C++ converter — [grammars README](https://github.com/ggml-org/llama.cpp/blob/master/grammars/README.md)
- `llama-cpp-python` 0.3.38, MIT, released 2026-11-23 — [PyPI](https://pypi.org/project/llama-cpp-python/)
- Outlines: Apache-2.0, 16,030 stars, last push 2026-12-01, PyPI 1.3.3 from 2026-08-06 — [GitHub](https://github.com/dottxt-ai/outlines), [PyPI](https://pypi.org/project/outlines/)
- Guidance: MIT, 21,832 stars, last push 2026-05-21, PyPI 0.3.1 from 2026-02-03 — [GitHub](https://github.com/guidance-ai/guidance), [PyPI](https://pypi.org/project/guidance/)
- Instructor: MIT, 14,162 stars, last push 2026-11-30, PyPI 1.18.0 from 2026-11-26 — [GitHub](https://github.com/567-labs/instructor), [PyPI](https://pypi.org/project/instructor/)
- LM Format Enforcer: MIT, 2,044 stars, last push 2026-04-04, PyPI 0.11.3 from 2025-08-24 — [GitHub](https://github.com/noamgat/lm-format-enforcer), [PyPI](https://pypi.org/project/lm-format-enforcer/)
- XGrammar: Apache-2.0, 2,034 stars, last push 2026-12-01, PyPI 0.2.9 from 2026-11-09 — [GitHub](https://github.com/mlc-ai/xgrammar), [PyPI](https://pypi.org/project/xgrammar/)
- JSONSchemaBench (10K real-world schemas; evaluates Guidance, Outlines, llama.cpp, XGrammar, OpenAI, Gemini): reports that constrained decoding "consistently improves the performance of downstream tasks up to 4%", per the v1 preprint as quoted in search results — [arXiv 2501.10868](https://arxiv.org/abs/2501.10868)
- "Let Me Speak Freely?" (Tam et al., arXiv, last revised 2024-10-14): reports a "significant decline" in LLM reasoning under format restrictions, larger with stricter constraints — [arXiv 2408.02442](https://arxiv.org/abs/2408.02442)
- Rebuttal by the Outlines vendor: re-running with matched prompts on Llama-3-8B-Instruct gives structured vs unstructured accuracy of 0.78 vs 0.77 (GSM8K), 0.77 vs 0.73 (Last Letter), 0.44 vs 0.41 (Shuffle Object). It attributes the paper's result to different prompts per condition, an under-specified JSON prompt, an LLM-based answer parser, and conflating JSON mode with constrained generation. It notes the paper itself found structured output better on some classification tasks — [dottxt blog](https://blog.dottxt.ai/say-what-you-mean.html)
- Token-level effects: Hamilton and Mimno (2025) show the same label can map to different tokens depending on a leading space and that equivalent token sets give different results with Llama 3.1 — [arXiv 2502.14969](https://arxiv.org/html/2502.14969v2)
- Park et al. (ICML 2025) describe subword-to-grammar-terminal misalignment as the main source of complexity in grammar-constrained decoding — [arXiv 2502.05111](https://arxiv.org/html/2502.05111v2)
- DOMINO (2024) reports that such misalignment can lead to a significant decrease in downstream accuracy (as summarised in search results; not multilingual-specific) — [arXiv 2403.06988](https://arxiv.org/html/2403.06988v1)
- A later paper reports that a native matcher accepted schema-violating JSON for 124 schemas in a bounded search, so grammar acceptance is not proof of schema conformance (search-result summary) — [arXiv 2610.30920](https://arxiv.org/pdf/2610.30920)
- Pipeline-level dependence on structured output: GraphRAG requires JSON-schema structured output and warns about malformed JSON from proxied local models; Graphiti offers `structured_output_mode` of `json_schema` or `json_object` and warns that very small models fail schema matching; LangExtract says Ollama does not support `output_schema` — [GraphRAG docs](https://microsoft.github.io/graphrag/config/models/), [Graphiti README](https://github.com/getzep/graphiti), [LangExtract README](https://github.com/google/langextract)

### Inferences
- Because llama.cpp does not inject the schema into the prompt, the schema must also be described in the prompt; otherwise the model is steered only by masking, which is the setting where the misalignment papers report losses.
- Constrained decoding guarantees syntactic validity, not correct spans. For Korean, where one word is several subword tokens and JSON string content is unconstrained, the grammar mostly affects structure tokens. Any Korean-specific gain or loss has to be measured locally with a constrained vs unconstrained A/B on the same prompt.
- Silent skipping of unsupported schema features in llama.cpp is a correctness risk for strict ontologies (enum-heavy relation labels are supported in principle, but the converted grammar should be inspected).

### Gaps
- No measured study of constrained decoding on Korean or other CJK extraction tasks was found.
- JSONSchemaBench per-framework coverage numbers and the later-version wording of the "up to 4%" claim were not read from the full paper.
- I did not verify MLX-side constrained decoding support (for example Outlines or XGrammar with MLX backends).

## 5. Fine-tuning feasibility on a single Apple Silicon machine

### Takeaway
MLX-LM is the documented, maintained route for LoRA / QLoRA on Apple Silicon. llama.cpp fine-tuning exists again but is explicitly work-in-progress. Published low-data results suggest that hundreds to about a thousand labelled examples per task can already help a 1B-class model on extraction, and encoder models (GLiNER2) offer a much lighter LoRA path. I found no published example of fine-tuning a small model specifically for Korean IE or Korean triple extraction.

### Cited Findings
- MLX-LM: MIT, 7,811 stars, last push 2026-12-01, PyPI `mlx-lm` 0.32.2 released 2026-10-16, Python >=3.11; `mlx` 0.32.5 released 2026-11-25 — [GitHub](https://github.com/ml-explore/mlx-lm), [PyPI](https://pypi.org/project/mlx-lm/)
- MLX-LM LoRA guide: `--fine-tune-type` accepts `lora` (default), `dora`, `full`. Data is JSONL in `chat`, `tools`, `completions` or `text` format. Default batch size 4 and 16 tuned layers. QLoRA is automatic when the base model is quantised. Memory levers are smaller batch, `--grad-accumulation-steps`, fewer `--num-layers`, `--grad-checkpoint`. Reference point: Mistral 7B with batch size 1 and 4 layers on a 32 GB machine, about 250 tokens/s on an M1 Max 32 GB. `mlx_lm.fuse` can export GGUF only for Mistral, Mixtral and Llama-style models in fp16 — [LORA.md](https://github.com/ml-explore/mlx-lm/blob/main/mlx_lm/LORA.md)
- llama.cpp removed its `finetune` and `train-text-from-scratch` examples in 2024 (PR #8669) — [PR overview](https://app.semanticdiff.com/gh/ggml-org/llama.cpp/pull/8669/overview)
- llama.cpp now has `examples/training` with `llama-finetune`; the README says "finetuning is technically functional (for FP32 models and limited hardware setups) but the code is very much WIP" and "Finetuning of Stories 260K and LLaMA 3.2 1b seems to work with 24 GB of memory" — [examples/training README](https://github.com/ggml-org/llama.cpp/blob/master/examples/training/README.md)
- Unsloth: Apache-2.0, 80,604 stars, last push 2026-12-02, PyPI 2026.11.13. The current README says "Unsloth works on Windows, Linux, WSL and macOS", lists support for "NVIDIA, AMD, Intel GPUs, CPUs" and the Vulkan backend, offers a macOS desktop download, and says it can "Run and train LLMs, MLX, GGUF ..." — [GitHub README](https://github.com/unslothai/unsloth), [PyPI](https://pypi.org/project/unsloth/)
- Community MLX wrappers with an Unsloth-compatible API: `mlx-tune` 0.6.0 (Apache-2.0, 2026-06-23); `unsloth-mlx` 0.4.1 is marked "Deprecated: use mlx-tune instead". These are not affiliated with Unsloth — [mlx-tune PyPI](https://pypi.org/project/mlx-tune/), [unsloth-mlx PyPI](https://pypi.org/project/unsloth-mlx/)
- Low-data evidence: ETLCH, a billion-parameter LLaMA-based model fine-tuned with LoRA on "a few hundred to one thousand samples per task" for JSON extraction, knowledge graph extraction and NER, "outperforms strong baselines across most evaluation metrics" with gains at the lowest data scale (abstract only; no numbers read) — [arXiv 2509.08381](https://arxiv.org/abs/2509.08381)
- Distillation evidence: Distill-SynthKG fine-tunes a smaller LLM on LLM-synthesised document-level KG data and claims it "surpasses all baseline models in KG quality (including models up to eight times larger)" (abstract only) — [arXiv 2410.16597](https://arxiv.org/abs/2410.16597)
- A 2025 study reports LoRA-fine-tuned small open-weight models outperforming GPT-3.5 and 70B-class open models on text-to-RDF triple extraction (search-result summary of the paper) — [paper PDF](https://cris.unibo.it/retrieve/handle/11585/1015584/7df8d69a-bb9c-4cb4-995a-fffe8742a781/1-s2.0-S0306457325001360-main.pdf)
- Encoder alternative: GLiNER2 supports local training with LoRA adapters of roughly 2–10 MB against about 450 MB for a full model; its base training set was 254,334 examples — [GLiNER2 README](https://github.com/fastino-ai/GLiNER2), [GLiNER2 paper](https://arxiv.org/html/2507.18546v1)
- Korean-specific: a 2023 Korean journal paper uses zero-shot LLM prompting to build Korean NER/RE data and reports relation extraction "25.47% higher" than KLUE-RoBERTa-large (search-result summary; setting not verified). A Korean clinical-notes study is summarised as finding supervised fine-tuning consistently better than few-shot prompting — [KoreaScience paper](https://koreascience.kr/article/JAKO202334555965636.pdf)

### Inferences
- A practical single-Mac plan is MLX-LM QLoRA on a 1B–8B instruct model with JSONL `chat` data and `--mask-prompt`, then serving the fused model through MLX. GGUF export from MLX is limited to a few architectures, so serving through llama.cpp may require converting adapters by another route.
- Whether Unsloth trains with GPU acceleration on Apple Silicon is not established by the README lines I read (macOS support and "MLX" are mentioned, the GPU list names NVIDIA, AMD, Intel). Treat MLX-LM as the verified path and Unsloth-on-Mac as something to test.
- The low-data papers are English and benchmark-bound. The defensible reading is "start with a few hundred hand-checked examples and measure", not a guaranteed gain for Korean.
- Fine-tuning a 200–300M encoder (GLiNER2.5-multi) with LoRA is far cheaper in memory and time than LLM LoRA and fits any Apple Silicon machine, but its Korean starting quality is unknown.

### Gaps
- No published case of LoRA fine-tuning a small LLM for Korean IE, KLUE-RE or Korean triple extraction was found in two searches.
- ETLCH and Distill-SynthKG teacher/student sizes, sample counts and released weights were not read beyond the abstracts.
- No MLX training-time or memory figures for 2025–2026 small models (Gemma, Qwen 3.x) were collected.

## 6. Published end-to-end projects that built a knowledge graph from Korean documents

### Takeaway
I found no engineering blog post from NAVER, Kakao, LINE, Samsung SDS, Upstage, Toss or Woowa describing a Korean document-to-knowledge-graph pipeline with reported quality, across four searches. What exists is academic or vendor material that reports qualitative findings or non-F1 metrics.

### Cited Findings
- A Korean journal paper (2024) states that triples extracted directly by an LLM prompt differ from expert manual extraction and proposes refinement steps including relation control, entity generalisation and removal of structural and semantic duplicates (search-result summary) — [KoreaScience](https://koreascience.kr/article/JAKO202426976964300.pdf)
- A Korean oral-history study (KOSIM 2025) applied generative AI to produce RDF triples and reports difficulties caused by colloquial expressions, without quantitative metrics (search-result summary) — [KOSIM article](https://www.accesson.kr/kosim/v.42/3/237/57367)
- A Korean Nuclear Society Spring 2026 paper evaluates six open-source LLMs on triple extraction with ontology-conformance metrics, reporting OC > 0.93 in a 1-shot setting while entity-level hallucination did not track relation conformance; the source-document language is not stated in the snippet — [KNS paper](https://www.kns.org/files/pre_paper/55/26S-290-김보경.pdf)
- An IEEE Access paper (Dec 2025) builds a KG of 2022 Korean traffic accidents from news articles with LLM assistance; no F1 in the snippet — [IEEE Access](https://ieeeaccess.ieee.org/featured-article/llm-assisted-knowledge-graph-construction-for-managing-road-accident-information-from-news-articles/)
- A CIKM '25 paper builds a graph database from Korean listed-company data for LLM multi-hop reasoning; it is not an extraction benchmark — [arXiv 2601.11528](https://arxiv.org/html/2601.11528v1)
- An AWS Korea blog describes POSCO DX using Amazon Bedrock and a Graphiti-based knowledge graph for tacit engineering knowledge (search-result summary; hosted models, not local) — [AWS 기술 블로그](https://aws.amazon.com/ko/blogs/tech/transforming-tacit-engineering-knowledge-into-ai-assets/)
- Korean tutorials cover LangChain `LLMGraphTransformer` and neo4j-graphrag `SimpleKGPipeline`, and recommend manual verification after automatic extraction — [wikidocs 319221](https://wikidocs.net/319221), [wikidocs 336786](https://wikidocs.net/336786)

### Inferences
- The absence of Korean industry write-ups with extraction-quality numbers means there is no external Korean baseline to compare against. The team's own hand-labelled set will be the reference.
- The recurring qualitative findings (duplicate entities, uncontrolled relation labels, hallucinated entities despite schema-conformant relations) match the failure modes that schema-constrained extraction plus an entity-resolution step are meant to address.

### Gaps
- The search tool did not honour site-restricted queries, so tech.kakao.com, d2.naver.com, toss.tech, techblog.woowahan.com, Samsung SDS and Upstage blogs were not searched directly. Absence here is weak evidence.
- None of the papers above were opened in full; all entries in this section rest on search-result summaries.
- Conference talks (if(kakao), DEVIEW) were not found.
