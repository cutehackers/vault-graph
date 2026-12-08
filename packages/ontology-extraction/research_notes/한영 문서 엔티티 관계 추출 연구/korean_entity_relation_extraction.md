# Korean and Korean-English mixed-text entity and relation extraction: fact sheet (as of 2026-12-02)

Reading rules for this file:
- "Verified" means the number was read from the cited page during this research session. "Snippet only" means it came from a search-result excerpt and the full text was not opened. "Not verified" means the source could not be opened (PDF-only, paywall, 403).
- Scores from different papers use different splits, label sets and metrics. Do not compare across rows unless the row says the setup is the same.
- Status of the numbers the team already had:
  - KLUE-RE KLUE-RoBERTa-large 71.13 and XLM-R-large 58.39: confirmed (KLUE paper, Table 32, test set).
  - GLiNER zero-shot Korean 24.87 to 37.26 versus Korean fine-tune 75.99: confirmed, with a caveat. The source is a Hugging Face model card (self-reported, KoNNE dev set, threshold 0.5), not a paper.
  - Morpheme segmentation +3.1 to 4.3 F1 on Korean NER: confirmed, with a caveat. The gain is morpheme CoNLL-U format versus syllable format with XLM-R+CRF. Against the eojeol format, the same paper measures only +1.44 for XLM-R.
  - ChatGPT zero-shot KLUE-RE 52.56 on 300 samples (2023) and SRL 66.88 to 80.33 (ACL 2014): not re-opened in this session. No contradicting source was found.

## Korean NER: datasets, best reported scores, and which modelling choices matter

### Takeaway
In-language fine-tuned encoders reach 85 to 92 entity F1 on standard Korean NER sets, and the largest measured modelling effect is how the text is segmented before tagging: morpheme-aware pre-tokenization moved KLUE-NER entity F1 from 68.75 to 84.84 in the KLUE authors' own ablation. Most Korean NER corpora other than KLUE carry non-commercial or unclear licences.

### Cited Findings
- KLUE-NER has 31,008 sentences (21,008 train, 5,000 dev, 5,000 test), six entity types (PS, LC, OG, DT, TI, QT), sources WIKITREE news and NSMC reviews. Tags are character-level BIO because an eojeol often contains an entity plus a particle. Verified — [KLUE paper, arXiv 2105.09680, Section 3 NER](https://ar5iv.labs.arxiv.org/html/2105.09680)
- KLUE-NER pre-labelling used a BERT-CRF trained on KMOU-NER, and sentences with no pseudo-labelled entity were dropped (about 80% of WIKITREE and 41% of NSMC kept). The NER section reports no inter-annotator agreement number. Verified — [KLUE paper, arXiv 2105.09680](https://ar5iv.labs.arxiv.org/html/2105.09680)
- KLUE-NER test results, entity F1 / character F1 (Table 32): mBERT-base 76.50 / 89.23, XLM-R-base 80.37 / 92.12, XLM-R-large 82.27 / 93.22, KR-BERT-base 74.58 / 90.13, KoELECTRA-base 86.11 / 92.56, KLUE-BERT-base 83.97 / 91.39, KLUE-RoBERTa-small 83.65 / 91.14, KLUE-RoBERTa-base 84.60 / 91.44, KLUE-RoBERTa-large 85.00 / 91.86. KoELECTRA-base has the best entity F1 and XLM-R-large the best character F1. Verified — [KLUE paper, arXiv 2105.09680, Table 32](https://ar5iv.labs.arxiv.org/html/2105.09680)
- KLUE tokenizer ablation (Table 34): plain BPE gives NER entity F1 68.75 and character F1 89.47. Morpheme-based subword (morpheme pre-tokenization then BPE) gives 84.84 and 91.03. The entity F1 gap is 16.09 points while the character F1 gap is 1.56 points, which shows that the loss is in span boundaries. Verified (the model used for the ablation was not read) — [KLUE paper, arXiv 2105.09680, Table 34](https://ar5iv.labs.arxiv.org/html/2105.09680)
- KLUE data licence is CC BY-SA 4.0. Verified — [KLUE GitHub repository](https://github.com/KLUE-benchmark/KLUE)
- "Korean Named Entity Recognition Based on Language-Specific Features" (Natural Language Engineering 2023, arXiv 2305.06330) lists the usual corpora: NAVER NER 90,000 sentences (eojeol-based, official test set not available), KIPS 2016 with 3,660 sentences and KIPS 2017 with 3,555/501/2,569 (morpheme-based), MODU 2019 with 150,082 sentences and MODU 2021 with 68,400/1,085/8,685 (syllable-based), KLUE 21,008/5,000/5,000 (syllable-based). Verified — [arXiv 2305.06330, Table 3](https://ar5iv.arxiv.org/html/2305.06330)
- Same paper, NAVER data, morpheme CoNLL-U format versus eojeol format (Table 6): CRF 71.50 versus 49.15, XLM-R+CRF 88.16 versus 86.72. Verified — [arXiv 2305.06330, Table 6](https://ar5iv.arxiv.org/html/2305.06330)
- Same paper, morpheme CoNLL-U versus syllable format with XLM-R+CRF (Table 8): MODU 2019 88.03 versus 84.91 (+3.12), MODU 2021 81.72 versus 78.10 (+3.62), KLUE 91.72 versus 88.15 (+3.57), ETRI 97.59 versus 93.28 (+4.31). The KLUE row uses the authors' own split, so 91.72 is not comparable with the KLUE leaderboard. Verified — [arXiv 2305.06330, Table 8](https://ar5iv.arxiv.org/html/2305.06330)
- Same paper, POS features add little on top of a pretrained encoder: XLM-R+CRF 88.16 to 88.41 with UPOS, 88.37 with UPOS+XPOS. BIOES was worse than BIO (85.70 versus 88.16). Verified — [arXiv 2305.06330, Tables 5 and 7](https://ar5iv.arxiv.org/html/2305.06330)
- Same paper, particles after entities: JX follows PER in 12.72% of cases and ORG in 12.49%, JKB follows LOC in 16.72%. Particles are excluded from entity spans except when they are inside a name, such as the genitive 의 in a work title. Verified — [arXiv 2305.06330, Table 2 and Section 4](https://ar5iv.arxiv.org/html/2305.06330)
- KoNNE dev set, self-reported on model cards (threshold 0.5): gliner-bi-ko-xlarge-v1 81.07 F1, gliner-bi-ko-small-v1 77.67, gliner_ko 75.99, Pororo 63.50, GLiNER Multi 37.26, GLiNER Large-v2 24.87. Verified as model-card numbers — [lots-o/gliner-bi-ko-small-v1](https://huggingface.co/lots-o/gliner-bi-ko-small-v1); [taeminlee/gliner_ko](https://huggingface.co/taeminlee/gliner_ko)
- Licences of those Korean GLiNER models: gliner_ko is CC BY-NC 4.0 (non-commercial). gliner-bi-ko-small-v1 is tagged CC BY-SA 4.0, and its card lists 모두의 말뭉치 and KoNNE as data sources. Verified — [taeminlee/gliner_ko](https://huggingface.co/taeminlee/gliner_ko); [lots-o/gliner-bi-ko-small-v1](https://huggingface.co/lots-o/gliner-bi-ko-small-v1)
- KMOU NER corpus licence: the repository says "DO NOT use this dataset for commercial use". Snippet only — [kmounlp/NER](https://github.com/kmounlp/NER)
- ETRI NE tag set and tagged corpus guideline document forbids copying or distribution for commercial purposes. Snippet only — [ETRI 개체명인식 가이드라인](https://nanum.etri.re.kr/file/002.개체명인식_가이드라인.pdf)
- KBMC (Korean Bio-Medical Corpus, LREC-COLING 2024) is a medical NER set built with ChatGPT assistance. The abstract claims a 20% rise in medical NER performance over training on general Korean NER data only. The arXiv page shows CC BY-SA 4.0. Exact F1 not shown on the abstract page — [arXiv 2403.16158](https://arxiv.org/abs/2403.16158v1)
- Two Korean-language studies report KLUE-RoBERTa at 64.0 F1 on a 모두의 말뭉치-based NER setup and 10 to 15 points above KoELECTRA. Snippet only — [DBpia NODE12288548](https://www.dbpia.co.kr/journal/articleDetail?nodeId=NODE12288548); [KIIT 46439](https://www.ki-it.com/xml/46439/46439.pdf)

### Inferences
- The KLUE Table 34 result and the NLE 2023 Table 8 result agree in direction: when tokens do not break at morpheme boundaries, the model finds the entity but cuts the span in the wrong place. Character F1 hides this error and strict entity F1 exposes it.
- For an LLM extractor the same problem appears as "entity string includes the josa" or "entity string truncated", so strict string match will under-report and loose match will over-report. A particle-stripping normaliser before matching is the cheap remedy implied by these results.
- A commercial product cannot train on NAVER NER, KMOU, ETRI or the Korean GLiNER checkpoint (gliner_ko) without a licence check. KLUE (CC BY-SA 4.0) is the only large general set confirmed as commercially usable in this session, with share-alike obligations.

### Gaps
- 모두의 말뭉치 (NIKL) and AI Hub licence terms were not found in a citable page. Both require an account and a per-dataset agreement, so commercial terms must be checked on corpus.korean.go.kr and aihub.or.kr directly.
- NAVER NER licence: not verified in this session.
- KoBEST: no NER or RE task was found in it. Not verified against the KoBEST paper in this session.
- Kim et al., IEEE Access 2021 ("Enhancing Korean NER with linguistic tokenization strategies") could not be opened (403). A search excerpt says the paper concludes that syllable units with SentencePiece are the most consistent choice. Numbers not verified.
- arXiv 2311.03928 (morpheme-aware subword plus sub-character decomposition) could not be read (PDF only).
- No paper was found that measures how much Korean spacing errors lower NER F1.

## Korean relation extraction, document-level RE, open IE and SRL

### Takeaway
KLUE-RE remains the only large general Korean sentence-level RE benchmark, its best published encoder baseline is 71.13 micro-F1, and no independent re-annotation or revised version was found. Korean document-level and open-IE resources exist but are small, domain-bound, non-commercial or auto-labelled.

### Cited Findings
- KLUE-RE: 32,470 train, 7,765 dev, 7,766 test. 30 classes (18 person relations, 11 organisation relations, no_relation). Sources are Wikipedia, WIKITREE and Policy News. Verified — [KLUE paper, arXiv 2105.09680](https://ar5iv.labs.arxiv.org/html/2105.09680)
- KLUE-RE sampling differs between splits. Train mixes KB-based sampling (pairs from about 800k KB triples plus Wikipedia and Namuwiki infoboxes) with uniform sampling. Dev and test use only uniform sampling. no_relation is 29.36% of train (9,534 of 32,470) and 59.64% of dev and test. Verified — [KLUE paper, arXiv 2105.09680, RE section](https://ar5iv.labs.arxiv.org/html/2105.09680)
- KLUE-RE inter-annotator agreement is Krippendorff's alpha 0.701, three workers per example with majority vote. Some classes are tiny: per:place_of_death has 40 training examples and org:dissolved has 66. Verified — [KLUE paper, arXiv 2105.09680, RE section](https://ar5iv.labs.arxiv.org/html/2105.09680)
- KLUE-RE test micro-F1 (no_relation excluded) / AUC (Table 32): mBERT-base 57.88 / 53.82, XLM-R-base 57.46 / 54.98, XLM-R-large 58.39 / 61.15, KR-BERT-base 62.74 / 60.94, KoELECTRA-base 62.85 / 58.94, KLUE-BERT-base 66.44 / 66.17, KLUE-RoBERTa-small 60.89 / 58.96, KLUE-RoBERTa-base 67.65 / 68.55, KLUE-RoBERTa-large 71.13 / 72.98. Verified — [KLUE paper, arXiv 2105.09680, Table 32](https://ar5iv.labs.arxiv.org/html/2105.09680)
- KLUE tokenizer ablation for RE (Table 34): BPE 64.39 micro-F1, morpheme-based subword 65.25. The effect is 0.86 points, far smaller than for NER. Verified — [KLUE paper, arXiv 2105.09680, Table 34](https://ar5iv.labs.arxiv.org/html/2105.09680)
- A Korean competition write-up reports 73.732 micro-F1 on a KLUE-RE leaderboard with typed entity markers on klue/roberta-large. This is a blog, not a paper. Snippet only — [청계산셰르파 KLUE-RE](https://cheonggyemountain-sherpa.github.io/KLUE_RE/)
- K-EPIC (Applied Sciences 2021) shows that entity position markers are required. Weighted F1 on KLUE-RE without markers is 20 to 24, and with start markers KLUE-BERT reaches 60.77 (best micro-F1 61.23). On BERT-Ko-RE, KLUE-BERT goes from 37.95 to 81.43. The KLUE dev set was used as test. Verified — [K-EPIC, Applied Sciences 11(23):11472, Tables 4 and 5](https://www.mdpi.com/2076-3417/11/23/11472)
- K-EPIC tokenizer result: KorBERT with a morpheme tokenizer versus KorBERT with WordPiece gives 58.54 versus 32.50 weighted F1 on KLUE-RE and 77.14 versus 64.43 on BERT-Ko-RE. Verified — [K-EPIC, Applied Sciences 11(23):11472](https://www.mdpi.com/2076-3417/11/23/11472)
- A Korean-language paper reports 68.57 F1 on KLUE-RE with NE tags plus a dependency-parse graph. Snippet only — [KoreaScience CFKO202226455346713](https://koreascience.or.kr/article/CFKO202226455346713.pdf)
- HistRED (ACL 2023): Korean and Hanja document-level RE from Yeonhaengnok. 5,816 documents at sequence level 2, 10 entity types, 20 relation types, 9,965 relation annotations. Licence CC BY-NC-ND 4.0 (non-commercial, no derivatives). Verified — [HistRED, arXiv 2307.04285](https://ar5iv.labs.arxiv.org/html/2307.04285)
- HistRED Korean-only F1 with KLUE encoder by context length (Tables 5 and 6): SL0 62.58, SL1 56.90, SL2 49.75, SL4 37.27, SL8 20.24. The bilingual Korean+Hanja model: 63.48, 58.53, 50.98, 41.38, 23.52. KoBERT falls from 58.69 to 6.27. Verified — [HistRED, arXiv 2307.04285, Tables 5 and 6](https://ar5iv.labs.arxiv.org/html/2307.04285)
- TREK ("A large-scale dataset for Korean document-level relation extraction from encyclopedia texts", Applied Intelligence 54, 2024) is built from a Korean encyclopedia through NE annotation, sentence-level relation annotation, document-level construction with distant supervision, and human inspection. A search excerpt gives sentence-level RE F1 82.88 and NER F1 88.64 for the encoder components. Full text not opened (paywall), numbers not verified — [Springer 10.1007/s10489-024-05605-9](https://link.springer.com/article/10.1007/s10489-024-05605-9)
- Correction to the brief: RED-FM (the human-filtered set) has no Korean. Its seven languages are ar, de, en, es, fr, it, zh. Korean exists only in SREDFM, the automatically annotated set (18 languages, about 1M Korean instances, Korean test split 0.8K sentences and 4.4K triplets). Verified — [REDFM, ACL 2023, arXiv 2306.09802, Section 3.2 and Tables 3, 7, 9](https://arxiv.org/html/2306.09802v2)
- mREBEL on the SREDFM Korean test split: micro-F1 42.5 (P 48.5, R 37.7). This test split is automatically labelled, and the model was pretrained on SREDFM. Verified — [REDFM, arXiv 2306.09802, Table 7](https://arxiv.org/html/2306.09802v2)
- SMiLER Korean (supervised fine-tuning): end-to-end RE micro-F1 62.5 and 61.7 for two mREBEL variants versus 51.0 for HERBERTa. Relation classification with given entities 93.1 to 94.7 versus mT5-base 83.2. Verified — [REDFM, arXiv 2306.09802, Table 5](https://arxiv.org/html/2306.09802v2)
- mREBEL licence: the Hugging Face tag says CC BY-NC-SA 4.0 while the card body says CC BY-SA 4.0. Treat as non-commercial until clarified. Verified as inconsistent — [Babelscape/mrebel-large](https://huggingface.co/Babelscape/mrebel-large)
- Korean open IE: "BERT 기반 한국어 개방형 정보 추출" (KIISE Transactions on Computing Practices 26(9), 2020) treats open IE as sequence labelling, trains only on automatically built noisy data, and reports 2 to 3 points of F1 over a rule-based system. No absolute F1 on the abstract page. Verified at abstract level — [KCI ART002625059](https://www.kci.go.kr/kciportal/ci/sereArticleSearch/ciSereArtiView.kci?sereArticleSearchBean.artiId=ART002625059)
- Other Korean IE resources surfaced: OASYS (human-annotated Korean Wikipedia benchmark paired with Korean DBpedia plus 458K auto-generated triple-sentence pairs), Korean ECMT (LREC 2020, entity linking + coreference + RE on one corpus), KoCHET (cultural heritage NER/RE/entity typing). Snippet only — [arXiv 2207.07597](https://arxiv.org/pdf/2207.07597); [LREC 2020.lrec-1.27](https://aclanthology.org/2020.lrec-1.27); [arXiv 2209.00367](https://arxiv.org/pdf/2209.00367)
- Korean SRL on Korean PropBank (19,302 train and 3,733 test sentences, LDC2006T03), gold predicates: Stacked BiLSTM-CRF 78.57, Highway BiLSTM-CRF 78.84, structured SVM with syntax 79.54, BERT-BiLSTM-CRF 83.62, plus frameset features 84.95, plus position and distance features 85.77, plus both 86.36. Verified — [Bae and Lee, Applied Sciences 12(12):5995, 2022](https://www.mdpi.com/2076-3417/12/12/5995/html)
- Same SRL paper: position and distance-to-predicate features gave +2.15 F1 on Korean and +1.58 on English. Morpheme analysis is applied before BPE, with no ablation. Verified — [Bae and Lee 2022](https://www.mdpi.com/2076-3417/12/12/5995/html)
- Older Korean SRL numbers: structured SVM 76.96 F1 for argument identification and classification, CRF 76.25, RNN Search with CopyNet 79.42 label-level and 71.58 eojeol-level, a Biaffine model 76.21 (2022), and 74.90 on the Ulsan University corpus. Snippet only — [KoreaScience CFKO201631951960495](https://koreascience.kr/article/CFKO201631951960495.pdf); [KoreaScience JAKO202216857807376](https://koreascience.kr/article/JAKO202216857807376.pdf)

### Inferences
- KLUE-RE has three documented properties that depress and distort scores: moderate annotator agreement (alpha 0.701), a train/test mismatch in how pairs were sampled and in the no_relation rate (29% versus 60%), and classes with under 100 examples. These come from the KLUE paper itself. No TACRED-Revisited-style audit of KLUE-RE exists in what was searched.
- HistRED is the only verified Korean measurement of how context length affects RE: F1 falls by about two thirds between a single sentence and eight-sentence windows even with in-domain training.
- Korean PropBank is LDC-licensed, so SRL models trained on it inherit LDC terms. That limits SRL as a commercial preprocessing step.

### Gaps
- No revised or re-annotated KLUE-RE was found. KLUE GitHub issues were not readable through the fetch tool.
- TREK statistics, baselines and licence: not verified (Springer paywall, ResearchGate 403).
- No absolute F1 for Korean open IE was found. No Korean equivalent of CaRB or BenchIE was found.
- UCorpus and Sejong SRL results with pretrained encoders were not found.
- BM-RE: no source located under that name.

## Linguistic properties of Korean and their measured effect on extraction

### Takeaway
Measured effects exist for agglutination (particle and ending attachment, through tokenization), for honorific and title suffixes on names, for context length, and for spacing errors at the morphological-analysis stage. No measurement was found for pro-drop, free word order or head-final order on entity or relation extraction accuracy.

### Cited Findings
- Agglutination, NER: morpheme-aware tokenization raises KLUE-NER entity F1 from 68.75 to 84.84. Verified — [KLUE paper, Table 34](https://ar5iv.labs.arxiv.org/html/2105.09680)
- Agglutination, NER with a feature-based model: eojeol format 49.15 versus morpheme format 71.50 for CRF. The pretrained encoder narrows the gap to 86.72 versus 88.16. Verified — [arXiv 2305.06330, Table 6](https://ar5iv.arxiv.org/html/2305.06330)
- Agglutination, RE: a morpheme tokenizer versus WordPiece in the same KorBERT gives 58.54 versus 32.50 weighted F1 on KLUE-RE. The authors show mBERT failing to separate 총리 from 는. Verified — [K-EPIC](https://www.mdpi.com/2076-3417/11/23/11472)
- Agglutination, RE, counter-evidence: in KLUE's own ablation the tokenizer changes RE micro-F1 by only 0.86 points (64.39 to 65.25). Verified — [KLUE paper, Table 34](https://ar5iv.labs.arxiv.org/html/2105.09680)
- Case particles as entity-type cues: the distribution of particles after PER, ORG and LOC differs (JKB after LOC 16.72%). Verified — [arXiv 2305.06330, Table 2](https://ar5iv.arxiv.org/html/2305.06330)
- Free word order: K-EPIC authors argue it matters less because particles mark roles, and that the entity start marker works best because the particle follows the stem. They present this as a hypothesis and did not test it. Verified as stated opinion — [K-EPIC](https://www.mdpi.com/2076-3417/11/23/11472)
- Honorifics and titles attached to names: on K-NameDiag (3,000 Korean dialogues, 6,105 name and nickname mentions), base-prompt F1 was Claude Sonnet 4.5 74.74, GPT-5 78.92, Gemini 2.5 Pro 76.55. For the "name plus title" subtype, recall under the base prompt was 3.5%, 9.0% and 15.5%, and rose to 83 to 94% after a prompt that tells the model to split the compound. Names that are also common nouns stayed at or below 25.5% recall under every prompt. Verified — [Wang et al., Applied Sciences 15(24):12977, 2025](https://www.mdpi.com/2076-3417/15/24/12977)
- Context length: HistRED Korean RE F1 62.58 at one unit of context versus 20.24 at eight. Verified — [HistRED, Tables 5 and 6](https://ar5iv.labs.arxiv.org/html/2307.04285)
- Spacing and typos at the morphological-analysis stage: Kiwi's own evaluator scores 0.862 / 0.853 on web text and 0.754 / 0.721 on web text with typos. Turning on typo correction raises the average from 0.853 / 0.839 to 0.892 / 0.888 and about doubles per-sentence time. Verified — [Kiwi README](https://github.com/bab2min/Kiwi)
- Spacing, Khaiii: v0.4 was made more robust to spacing errors and lost accuracy on clean Sejong text (large model 97.11 to 96.71 F). Verified — [kakao/khaiii](https://github.com/kakao/khaiii)
- Spacing, POS tagging: a multi-task POS tagger robust to spacing errors was proposed because POS errors on badly spaced sentences propagate to later modules. Snippet only — [ACM TALLIP 10.1145/3591206](https://api.crossref.org/works/10.1145%2F3591206)
- Sub-character models: KR-BERT reports its sub-character variants had the highest NER F1 and handle OOV and incorrect spacing better. Snippet only — [KR-BERT, arXiv 2008.03979](https://arxiv.org/pdf/2008.03979)
- Pro-drop: a BERT-based Korean zero-anaphora resolution model exists (ETRI Journal 43(2), 2021). The abstract page gives no numbers. A search excerpt of the same paper says subjects are omitted far more often than objects. Verified at abstract level only — [KoreaScience JAKO202153254541245](https://koreascience.or.kr/article/JAKO202153254541245.page)
- Typological distance in annotation itself: on the Korean PUD set of Universal NER v2, inter-annotator agreement was 0.945 for PER, 0.613 for LOC and 0.443 for ORG. Gemini 2.5 Flash Lite, Claude Sonnet 4 and GPT-5 Mini all produced 30 to 60% fewer entities than humans on Korean and Hebrew. Verified — [Universal NER v2, arXiv 2604.12744, Table 4 and Section 4](https://arxiv.org/html/2604.12744)

### Inferences
- The two tokenizer results for RE conflict in size (26 points in K-EPIC, 0.86 in KLUE). The likely reason is that K-EPIC compares two different pretrained checkpoints while KLUE retrains the same model with both tokenizers. The KLUE number is the cleaner estimate: tokenization matters a lot for span boundaries and little for classifying a relation once the entities are marked.
- For an LLM pipeline, the honorific result suggests that naming the Korean attachment patterns in the prompt (name+title, name+님/씨, noun+josa) recovers most of the lost recall, and that names which are also ordinary nouns stay hard.
- Pro-drop should hurt sentence-level triple extraction because the subject is not in the sentence, and the HistRED length curve shows that widening the window to recover it is itself costly. This is reasoning from two separate facts, not a measured result.

### Gaps
- No paper measures RE or NER accuracy with and without zero-pronoun recovery in Korean.
- No ablation isolates free word order, head-final order or noun compounding for Korean extraction.
- No paper injects spacing errors into a Korean NER or RE test set and reports the F1 drop.

## Morphological analysers: accuracy, speed, licence, and whether they help

### Takeaway
Kiwi has the best published disambiguation accuracy among open analysers (in its author's own evaluation) and an Apache-2.0 licence in current versions. Evidence that an analyser helps downstream extraction is strong for tokenization inside encoder training and absent for LLM pipelines.

### Cited Findings
- Kiwi paper (Min-chul Lee, Korean Journal of Digital Humanities 1(1), 2024) disambiguation accuracy in %, columns are verb regular/irregular, ambiguous nouns, verb/adjective, long-distance: Kiwi SBG 89.6 / 89.1 / 90.7 / 77.4, Kiwi KNLM 82.1 / 89.1 / 90.7 / 58.1, Bareun 2.2.1 67.2 / 81.8 / 79.6 / 64.5, Khaiii 0.4 55.2 / 67.3 / 61.1 / 48.4, Kkma 2.0 52.2 / 70.9 / 46.3 / 41.9, MeCab 2.1.1 46.3 / 60.0 / 53.7 / 54.8, Komoran 3.0 46.3 / 54.5 / 40.7 / 41.9, Hannanum 46.3 / 47.3 / n.a., Okt 46.3 / 52.7 / n.a. The test sets were built by the Kiwi author. Verified — [Kiwi paper, KJDH 2024](https://www.accesson.kr/kjdh/v.1/1/109/43508?lang=en)
- Same paper, sentence splitting, average normalised F1: Kiwi 87.40, KSS+MeCab 85.23, KSS+PeCab 84.87, Bareun 83.69, Hannanum 73.72, Okt 69.68, period baseline 66.78. Speed in sentences per second: Okt 3,124.7, Hannanum 2,585.0, Kiwi 481.5, KSS+MeCab 436.3, Bareun 215.0, KSS+PeCab 1.9. Verified — [Kiwi paper, KJDH 2024](https://www.accesson.kr/kjdh/v.1/1/109/43508?lang=en)
- Same paper, Kiwi analysis speed: default KNLM 3.5-gram 114.88 KB/s, 38.12 KB/s with typo correction. Training data: about 10M eojeol of Sejong plus about 3M eojeol of 모두의 말뭉치. Verified — [Kiwi paper, KJDH 2024](https://www.accesson.kr/kjdh/v.1/1/109/43508?lang=en)
- Kiwi licence: Apache-2.0 for current versions including model files. Version 0.23.2 and earlier are LGPL (the kiwipiepy 0.21 docs say LGPL v3). Kiwi README accuracy claim: about 87% on web text and 94% on written text. Base language model 34 MB, memory 278 MB, 694 MB with typo correction. Verified — [Kiwi README](https://github.com/bab2min/Kiwi); [kiwipiepy 0.21.0 docs](https://bab2min.github.io/kiwipiepy/v0.21.0/kr/)
- Khaiii: Apache-2.0, CNN model trained on about 850k Sejong sentences. Self-reported F on Sejong: v0.3 large 97.11, v0.3 base 95.30, v0.4 large 96.71, v0.4 base 94.96. Speed for 10,000 sentences (903 KB): base about 10.5 s, large about 78.8 s. Latest version mentioned is v0.4. Verified — [kakao/khaiii](https://github.com/kakao/khaiii)
- MeCab-ko licence is listed as GPL / LGPL / BSD, Komoran as Apache 2.0, Kkma as GPL v2. Snippet only, from an older KoNLPy reference page — [KoNLPy references](https://konlpy-ko.readthedocs.io/ko/latest/references/)
- Bareun: closed model served through an API key or a Docker image, trained on about 100M eojeol built from 78M BIG KINDS news articles. A 2023 news report says it is free for individuals and for press research and that commercial use is paid. Snippet only — [Science Times report](https://www.sciencetimes.co.kr/news/%EC%96%B8%EB%A1%A0%EC%9E%AC%EB%8B%A8-%ED%98%95%ED%83%9C%EC%86%8C%EB%B6%84%EC%84%9D%EA%B8%B0-%EC%B6%9C%EC%8B%9Cai-%EC%A0%80%EB%84%90%EB%A6%AC%EC%A6%98%EC%9D%98-%ED%86%A0%EB%8C%80/?cat=19577); [bareunpy on PyPI](https://pypi.org/project/bareunpy/)
- Downstream effect, general NLU: "An Empirical Study of Tokenization Strategies for Various Korean NLP Tasks" (AACL 2020, arXiv 2010.02534) used MeCab-ko. Morpheme-aware subword was best on KorNLI (76.61 versus 75.15 for BPE), KorSTS (78.11 versus 77.47), NSMC (89.66 versus 89.38), PAWS-X (74.00 versus 72.10) and MT (Ko-En BLEU 40.34 versus 38.77). Plain BPE was best on KorQuAD F1 (86.66 versus 86.35). Pure morpheme tokens without subwords were worse than BPE on MT (37.37). Verified — [arXiv 2010.02534](https://ar5iv.labs.arxiv.org/html/2010.02534)
- Downstream effect, NER and RE: see KLUE Table 34 (NER +16.09 entity F1, RE +0.86) and NLE 2023 Tables 6 and 8 above — [KLUE paper](https://ar5iv.labs.arxiv.org/html/2105.09680); [arXiv 2305.06330](https://ar5iv.arxiv.org/html/2305.06330)
- A practitioner note observes that Kiwi keeps "홈택스" as one token where MeCab splits it, and that Kiwi still splits "부가가치세". Single-example observation, snippet only — [wikidocs 389787](https://wikidocs.net/389787)

### Inferences
- All verified downstream gains come from using the analyser inside tokenization for a model that is then trained or fine-tuned. Nothing found measures an analyser as a pre- or post-processing step around an LLM extractor.
- The strongest reason to add Kiwi to an LLM pipeline is normalisation rather than accuracy of extraction itself: stripping josa and eomi from extracted spans, splitting sentences (87.40 normalised F1) and matching surface variants of one entity. That use is supported by the span-boundary evidence, but has no direct measurement.
- Kiwi's accuracy lead is self-reported on test sets its author built. An independent comparison on the team's own documents is needed before treating it as settled.

### Gaps
- No independent, same-corpus benchmark covering Kiwi, MeCab-ko, Khaiii, Komoran, Bareun and Okt was found.
- Okt licence and accuracy: not verified in this session.
- No evidence on whether analysers improve Korean term or keyphrase extraction.
- Khaiii maintenance status could not be confirmed.

## Code-mixed Korean-English text and technical documents

### Takeaway
No dataset or benchmark was found for entity or relation extraction on Korean sentences that embed English identifiers, product names or code symbols. The nearest evidence is from sentence-level NLU on synthetic Korean-English code-switching and from parenthetical term mining and translation.

### Cited Findings
- Koglish (ConCSE, arXiv 2409.00120): code-switched sets built by translating noun phrases of English sentences into Korean, covering GLUE, STS and NLI tasks. Models trained on English and tested on code-switched text lose accuracy on the GLUE average: mBERT-base 82.74 to 72.92, XLM-R-base 81.66 to 76.21, XLM-R-large 85.37 to 82.19, mBART-large 85.34 to 76.31. Training on code-switched text recovers part of it (XLM-R-large 82.64). No licence stated on the arXiv page. Verified — [ConCSE, arXiv 2409.00120](https://arxiv.org/html/2409.00120)
- Parenthetical Terminology Translation (arXiv 2410.00683): English-to-Korean translation that outputs "Korean term(English term)". 1,398 sentence pairs, 699 terms, AI domain with out-of-domain physics and biology tests. Share of terms correctly parenthesised: Llama-3-KoEn-8B fine-tuned 0.974, M2M100 fine-tuned 0.958, GPT-4o one-shot 0.751, Llama3-8B one-shot 0.523. The paper generates such pairs and does not extract or align existing ones. Licence shown CC BY-NC-SA 4.0. Verified — [arXiv 2410.00683](https://arxiv.org/html/2410.00683v1)
- "Mining Parenthetical Translations from the Web by Word Alignment" (ACL 2008) notes that Korean and Japanese text annotates terms with English in parentheses, and mines 26,753,972 translation pairs by treating the pattern as a partially parallel corpus. Snippet only — [ACL P08-1113](https://aclanthology.org/P08-1113.pdf)
- A Korean-English patent terminology workflow (MT Summit 2005 workshop) extracts term pairs from parentheses in patents and needed expert review because a share of pairs had errors on one side. A related study says free use of parentheses causes many extraction errors and that about 80% of English words in Korean newspapers are abbreviations, for example 북미자유무역협정 (NAFTA). Snippet only — [MT Summit 2005 WPT](https://aclanthology.org/2005.mtsummit-wpt.9.pdf); [IJCNLP I05-2012](https://aclanthology.org/I05-2012.pdf)
- English-Korean technical term constituent alignment reports about 6% alignment error rate on manually analysed data and about 14% on automatically analysed data. Snippet only — [IEICE E89-D(12):2972](https://dl.acm.org/doi/10.1093/ietisy/e89-d.12.2972)
- MultiCoNER has a code-mixed track where the entity is in one language and the rest of the sentence in another, and Korean is among the task languages. Whether the code-mixed track contains Korean-English pairs was not confirmed. Snippet only — [MultiCoNER, arXiv 2208.14536](https://arxiv.org/pdf/2208.14536)
- An English-Korean parallel NER set (MRL 2021) has 381K news articles of which about 1,400 (10K sentences) are manually labelled, with agreement of 91% for English and 88% for Korean. It is parallel, not code-mixed. Verified at abstract level — [ACL 2021.mrl-1.19](https://aclanthology.org/2021.mrl-1.19)
- Korean technical documents: a KIISE 2020 paper classifies patents and R&D reports with BERT. It is classification, not term extraction. Snippet only — [KoreaScience JAKO202014264110274](https://koreascience.or.kr/article/JAKO202014264110274.pdf)

### Inferences
- The Koglish result puts a rough size on the cost of code-switching for multilingual encoders: 3 to 10 points on sentence-level tasks, smaller for larger models. Extraction tasks depend more on token boundaries, so the cost there may be larger. That is not measured.
- "한국어(English)" pairs are a known, exploitable alignment signal since at least 2005, and the documented failure is noise: parentheses also hold abbreviations, glosses, units and asides. A pair found this way needs a check (transliteration similarity, repeated co-occurrence) before the two strings are merged as one entity.
- Because there is no public benchmark for this text type, the team's own human-labelled sheet is the only way to measure it.

### Gaps
- No NER, RE or term-extraction benchmark for Korean prose with embedded English identifiers or code symbols was found.
- No Korean technical-domain term extraction or keyphrase extraction paper with F1 was found in KCI, DBpia or KoreaScience search results.
- No measurement of how tokenizers or morphological analysers treat Latin-script tokens with attached josa (for example "API를", "Kubernetes에서").

## Cross-lingual transfer to Korean without Korean training data

### Takeaway
Zero-shot transfer into Korean loses roughly 30 points on NER and leaves end-to-end RE near 40 to 60 F1. Multilingual encoders fine-tuned on Korean data are close to Korean-specific encoders on NER and about 13 points behind on RE.

### Cited Findings
- WikiANN, XLM-R-large (T-NER, Table 4): trained on English and tested on Korean 58.1 F1, trained on Korean 89.6. Other source languages into Korean: Arabic 70.7, Russian 68.1, Spanish 61.8, Japanese 57.1. Verified — [T-NER, arXiv 2209.12616, Table 4](https://ar5iv.labs.arxiv.org/html/2209.12616)
- A second source gives WikiANN zero-shot Korean F1 of 48.46 for XLM-R-base, 57.75 for XLM-K and 61.88 for KMLM on XLM-R-large. Snippet only — [KMLM, arXiv 2111.10962](https://arxiv.org/pdf/2111.10962)
- English-to-Korean zero-shot NER on news with model transfer, embedding projection and annotation projection: best model 51 F1. Verified at abstract level — [ACL 2021.mrl-1.19](https://aclanthology.org/2021.mrl-1.19)
- With Korean fine-tuning, multilingual versus Korean encoders on KLUE: NER entity F1 XLM-R-large 82.27 versus KoELECTRA-base 86.11 and KLUE-RoBERTa-large 85.00. RE micro-F1 XLM-R-large 58.39 versus KLUE-RoBERTa-large 71.13. Verified — [KLUE paper, Table 32](https://ar5iv.labs.arxiv.org/html/2105.09680)
- GLiNER zero-shot on KoNNE dev: GLiNER Multi 37.26 F1, GLiNER Large-v2 (English) 24.87, versus Korean-trained GLiNER 75.99 to 81.07. Verified as model-card numbers — [lots-o/gliner-bi-ko-small-v1](https://huggingface.co/lots-o/gliner-bi-ko-small-v1)
- mREBEL: Korean is covered only through automatically labelled SREDFM. Micro-F1 on the SREDFM Korean test split is 42.5. After supervised fine-tuning on SMiLER, Korean end-to-end RE is 61.7 to 62.5. Verified — [REDFM, arXiv 2306.09802, Tables 5 and 7](https://arxiv.org/html/2306.09802v2)
- ChatGPT zero-shot on Korean MultiCoNER NER: 30.0 F1 with an English prompt and 32.2 with a Korean prompt, versus 88.6 for the supervised DAMO system. Verified — [ChatGPT Beyond English, arXiv 2304.05613, Table 3](https://arxiv.org/html/2304.05613v1)
- Universal NER v2 states that XLM-R-large transfer to Japanese and Korean is lower than to European languages and "remains challenging". Numbers are only in a figure. Verified as a statement — [arXiv 2604.12744, Section 4.1](https://arxiv.org/html/2604.12744)
- A 2026 multilingual zero-shot NER paper (Otter) reports macro F1 across seven benchmarks of 0.489 for Otter cross-encoder, 0.431 for GLiNER-x-base and 0.427 for GLiNER-multi-v2.1. No per-language Korean number in the part read. Verified — [arXiv 2601.06347, Table 4](https://arxiv.org/html/2601.06347)

### Inferences
- Two regimes need to be kept apart. "No Korean training data at all" costs about 30 F1 on NER (58.1 versus 89.6). "Multilingual backbone, Korean fine-tuning" costs 3 to 4 F1 on NER and about 13 on RE.
- Russian and Arabic transfer into Korean better than English or Japanese on WikiANN, which suggests script and word-order similarity are not the main drivers in that dataset. WikiANN is noisy and auto-labelled, so this should not be over-read.

### Gaps
- No Korean extraction transfer numbers were found for mDeBERTa, multilingual-e5 or BGE-M3 as backbones. BGE-M3 appears only as the label encoder in a Korean-trained GLiNER.
- No Korean numbers were found for multilingual UIE-style extractors.
- Per-language Korean numbers for GLiNER-x and Otter were not in the text that could be read.

## Korean LLM-based information extraction, 2023 to 2026

### Takeaway
Published evaluations of LLMs on Korean extraction are few and mostly zero-shot. They put GPT-class zero-shot NER at 30 to 32 F1 on fine-grained types and 75 to 79 F1 on person names, and zero-shot relation classification at 52 to 70 F1. No paper was found that fine-tunes an open-weights LLM on KLUE-RE or KLUE-NER and reports F1.

### Cited Findings
- ChatGPT zero-shot on SMiLER Korean relation extraction: 65.3 F1 with an English prompt and 70.1 with a Korean prompt, versus 83.2 for supervised mT5-IL. For English the same model scores 61.9 and 61.8 versus 96.0 supervised. Verified — [ChatGPT Beyond English, arXiv 2304.05613, Table 5](https://arxiv.org/html/2304.05613v1)
- ChatGPT zero-shot on Korean MultiCoNER: 30.0 and 32.2 F1 versus 88.6 supervised. Verified — [arXiv 2304.05613, Table 3](https://arxiv.org/html/2304.05613v1)
- "거대 언어 모델을 활용한 한국어 제로샷 관계 추출 비교 연구" (HCLT 2023, pp. 648-653, Korea University): for Korean zero-shot RE, a plain task-instruction prompt scored higher than Chain-of-Thought and Self-Refine. Numbers are in the PDF, which could not be read. Verified at abstract level — [KoreaScience CFKO202306643317864](https://koreascience.kr/article/CFKO202306643317864.page)
- "생성형 대규모 언어 모델과 프롬프트 엔지니어링을 통한 한국어 텍스트 기반 정보 추출 데이터셋 구축 방법" (KIPS Transactions on Software and Data Engineering 12(11), 2023): the abstract claims 25.47% higher performance than KLUE-RoBERTa-large on relation extraction when using an LLM-built dataset. The benchmark, metric and LLM are not named on the abstract page. Verified at abstract level, setup not verified — [KoreaScience JAKO202334555965636](https://koreascience.kr/article/JAKO202334555965636.view)
- K-NameDiag (Applied Sciences 2025), Korean person names and nicknames in dialogue: base prompt F1 Claude Sonnet 4.5 74.74, GPT-5 78.92, Gemini 2.5 Pro 76.55. An error-driven prompt adds 6.45 to 8.94 points (GPT-5 85.37, Gemini 85.49, Claude 81.62). Adding chain-of-thought, role-play and few-shot on top gave mixed changes (GPT-5 87.73). The data is LLM-generated dialogue. Verified — [Applied Sciences 15(24):12977](https://www.mdpi.com/2076-3417/15/24/12977)
- Universal NER v2 Korean PUD: Gemini 2.5 Flash Lite, Claude Sonnet 4 and GPT-5 Mini under-annotate Korean, with 30 to 60% fewer entities than human annotators. Verified — [arXiv 2604.12744](https://arxiv.org/html/2604.12744)
- Korean emergency-department clinical NER: fine-tuned KULLM models beat baselines and passed 0.80 F1, while one-shot KULLM was near failure under exact-span scoring. Snippet only, full text blocked — [PMC12657458](https://pmc.ncbi.nlm.nih.gov/articles/PMC12657458/)
- Instruction-tuning resources for Korean LLMs exist (KIT-19, 19 tasks; DaG LLM, 41 tasks in 13 categories). Whether they include NER or RE and what they score was not confirmed. Snippet only — [KIT-19, arXiv 2403.16444](https://arxiv.org/pdf/2403.16444)
- Outside Korean, for scale: a zero-shot end-to-end RE study in Chinese reports a best F1 of 0.367 for gpt-4-turbo. Snippet only — [arXiv 2502.05694](https://arxiv.org/pdf/2502.05694)

### Inferences
- Zero-shot LLM results on Korean look much better for relation classification with given entity pairs (65 to 70 on SMiLER) than for entity recognition with fine-grained types (30 to 32 on MultiCoNER). The entity step is the weaker half.
- On SMiLER, ChatGPT scores higher on Korean than on English (65.3 versus 61.9). The gap to supervised is therefore a dataset effect more than a language effect in that benchmark.
- The one consistent prompt-engineering result across the Korean papers is that reasoning-style prompts (CoT, Self-Refine) did not beat plain instructions for RE, and that prompts naming specific Korean error patterns did help for names.
- Under-annotation (low recall) is the documented failure direction of frontier LLMs on Korean NER, not over-generation.

### Gaps
- No peer-reviewed evaluation of GPT-4-class or Claude-class models on KLUE-NER or KLUE-RE full test sets was found.
- No paper fine-tuning Llama, EXAONE, SOLAR, Polyglot-Ko or similar on Korean RE with reported F1 was found.
- No Korean event-extraction evaluation of LLMs was found.
- The HCLT 2023 and KIPS 2023 numbers need the PDFs. Both files were downloaded by the fetch tool but could not be converted to text in this environment.

## Realistic accuracy for Korean relation triples on out-of-domain documents without in-domain training

### Takeaway
No paper measures this directly. The surrounding evidence bounds end-to-end strict triple F1 at roughly 30 to 50 for zero-shot systems, with relation classification over given entity pairs at 50 to 70.

### Cited Findings
- Relation classification, entities given, zero-shot LLM: 65.3 to 70.1 F1 on SMiLER Korean. Verified — [arXiv 2304.05613, Table 5](https://arxiv.org/html/2304.05613v1)
- End-to-end triples from a model pretrained on automatically labelled Korean Wikipedia: mREBEL 42.5 micro-F1 on SREDFM Korean test (precision 48.5, recall 37.7). This is in-distribution for the model. Verified — [REDFM, arXiv 2306.09802, Table 7](https://arxiv.org/html/2306.09802v2)
- End-to-end triples after supervised fine-tuning on the target set: 61.7 to 62.5 on SMiLER Korean. Verified — [REDFM, arXiv 2306.09802, Table 5](https://arxiv.org/html/2306.09802v2)
- Sentence-level classification with in-domain training tops out at 71.13 on KLUE-RE, where annotators themselves agree at alpha 0.701. Verified — [KLUE paper](https://ar5iv.labs.arxiv.org/html/2105.09680)
- Multi-sentence context with in-domain training: 49.75 at two units and 20.24 at eight units on HistRED Korean. Verified — [HistRED, Tables 5 and 6](https://ar5iv.labs.arxiv.org/html/2307.04285)
- Entity step without Korean training: 24.87 to 37.26 (GLiNER, KoNNE), 30.0 to 32.2 (ChatGPT, MultiCoNER), 51 (English-to-Korean transfer, news), 58.1 (XLM-R-large, WikiANN). Verified — [lots-o model card](https://huggingface.co/lots-o/gliner-bi-ko-small-v1); [arXiv 2304.05613](https://arxiv.org/html/2304.05613v1); [ACL 2021.mrl-1.19](https://aclanthology.org/2021.mrl-1.19); [T-NER Table 4](https://ar5iv.labs.arxiv.org/html/2209.12616)
- Zero-shot end-to-end RE in another non-English language (Chinese): best 0.367 F1 with gpt-4-turbo. Snippet only — [arXiv 2502.05694](https://arxiv.org/pdf/2502.05694)
- Human agreement ceiling signals for Korean: KLUE-RE alpha 0.701, Korean PUD ORG agreement 0.443, LOC 0.613. Verified — [KLUE paper](https://ar5iv.labs.arxiv.org/html/2105.09680); [arXiv 2604.12744, Table 4](https://arxiv.org/html/2604.12744)

### Inferences
- An end-to-end triple is correct only if both entity spans and the relation are correct. With entity F1 in the 30 to 60 range and relation classification at 50 to 70 given correct entities, strict triple F1 for a zero-shot system on unseen Korean documents should be expected at 30 to 50. The mREBEL 42.5 and the Chinese 36.7 figures sit inside that range.
- Human agreement of about 0.70 on a closed 30-relation schema means that scores above about 70 on a fixed schema are within annotator disagreement. For an open schema defined by the team, the achievable ceiling is set by how well two of the team's own annotators agree, and that should be measured first.
- Frontier models from 2025 to 2026 are stronger than the 2023 ChatGPT used in most of these numbers. The only late evidence found (K-NameDiag, UNER v2) still shows recall as the weak side on Korean, so precision-first use of extracted triples is the safer premise.
- Strict span match under-reports Korean extraction because of attached particles. Reporting both strict and particle-normalised scores is supported by the entity F1 versus character F1 gap in KLUE (68.75 versus 89.47 under the same tokenizer).

### Gaps
- No published benchmark measures Korean open-schema triple extraction on technical or mixed Korean-English documents, with or without in-domain training.
- No 2025 to 2026 frontier-model number for Korean end-to-end RE was found.
- The 30 to 50 range above is an inference from adjacent results, not a measured value.
