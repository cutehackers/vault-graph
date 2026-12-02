# Evaluating an entity-and-relation extractor without gold data, on Korean and Korean-English text, before trusting an LLM judge (as of 2026-12-02)

Reading guide for the report writer.

- "Read in full text" means I downloaded the paper PDF and read the passage myself. "Search snippet only" means the number came from a search-result summary and I did not open the passage. Treat snippet-only numbers as not verified.
- "Calculation" means I computed the number myself from a standard formula. It is not from the literature.
- The team's own failed attempt (150 relation claims, 89% raw agreement, Cohen's kappa 0.00) is used only to focus the research. It appears only under "Inferences".

## 1. How were guidelines and gold sets built for the major entity/relation datasets, and what agreement and error rates were reported?

### Takeaway
Every dataset that reports usable agreement fixed a closed relation list with written definitions before annotation, trained or qualified annotators on a trial set, double-annotated at least a sample, and resolved disagreements with a third person. Even so, later re-annotation found large error rates: 23.9% wrong labels in TACRED and about 64.6% missing triples in DocRED.

### Cited Findings

ACE 2005
- The LDC catalogue defines four annotation statuses per file: "1P" first-pass complete annotation, "DUAL" dual first-pass annotation, "ADJ" discrepancy resolution/adjudication, "NORM" TIMEX2 normalisation. English: 666 files first pass, 650 dual, 535 adjudicated. The catalogue page gives no agreement score. Source: [LDC2006T06 catalogue page](https://catalog.ldc.upenn.edu/LDC2006T06)
- LDC normally produced adjudicated gold files for only 10-15% of training data. In 2005 the ACE programme required all training and evaluation data ("over a million words") to be dually annotated and adjudicated by a senior annotator. LDC built a "decision point" adjudication tool that shows the adjudicator one decision type at a time (for example all entity-type decisions). Read in full text. Source: [Medero et al., LREC 2006](https://www.ldc.upenn.edu/sites/default/files/lrec2006-efficient-approach-decision-points.pdf)
- Guideline length (page counts of the PDFs I downloaded): English relations guidelines v5.8.3 = 36 pages. English entities guidelines v5.6.6 = 67 pages. Sources: [ACE relations guidelines v5.8.3](https://www.ldc.upenn.edu/sites/www.ldc.upenn.edu/files/english-relations-guidelines-v5.8.3.pdf), [ACE entities guidelines v5.6.6](https://www.ldc.upenn.edu/sites/www.ldc.upenn.edu/files/english-entities-guidelines-v5.6.6.pdf)
- The English events guidelines v5.4.3 have a table of contents running to at least page 63. Search snippet only. Source: [ACE events guidelines v5.4.3](https://www.ldc.upenn.edu/sites/www.ldc.upenn.edu/files/english-events-guidelines-v5.4.3.pdf)

TACRED, TACRED Revisited, Re-TACRED
- Original TACRED was crowd-labelled. Its authors verified 300 random examples (93.3% judged correct) and reported crowd kappa 0.54 on 761 mention pairs. Read in full text (as quoted by the revisiting paper). Source: [Alt et al. 2020, TACRED Revisited](https://arxiv.org/abs/2004.14855)
- TACRED Revisited: linguists re-labelled the 5K hardest dev/test examples (selected by disagreement among 49 models). They used the TAC KBP slot descriptions as the guideline, were trained on a 500-sentence trial annotation, labelled independently in pairs, and a third annotator resolved disagreements. They changed 49.9% of the challenging test labels (960 of 1,923) and 52.1% of the challenging dev labels. In the randomly chosen control group the change rate was 8.9% (test) and 8.1% (dev). Re-annotator kappa was 0.87 (test) and 0.80 (dev). Kappa between the revised labels and the original crowd labels was 0.55 (test). Average model F1 rose from 62.1 to 70.1 on the revised test set. Read in full text. Source: [Alt et al. 2020](https://arxiv.org/abs/2004.14855)
- Re-TACRED re-annotated the whole dataset with crowd workers. 23.9% of labels differ from TACRED. Of the changed labels, 75.3% were no_relation switched to a relation, 16.1% a relation switched to no_relation, 8.6% relation to another relation. Reported agreement: 82.3% average agreement and Fleiss' kappa 0.77 (versus 0.54 originally). Read in full text. Source: [Stoica et al. 2021, Re-TACRED](https://arxiv.org/abs/2104.08398)
- Re-TACRED process changes that the authors credit: (a) annotators see only type-compatible candidate relations, capped at 9 per question, plus an explicit WRONG_TYPES escape label, because about 5% of sentences had wrong entity types (estimated on a 1,000-sentence sample). (b) Relation definitions were rewritten where the TAC KBP text was ambiguous, and two pairs of relations that could not be told apart from one sentence were merged. (c) Workers had to pass a qualification test per relation group with a 100% score, and hand-labelled control sentences were mixed into the work to catch random clicking. Read in full text. Source: [Stoica et al. 2021](https://arxiv.org/abs/2104.08398)

DocRED and Re-DocRED
- DocRED used a "recommend, then revise" scheme: models and distant supervision proposed mentions and relations (19.9 relation instances per document from entity linking and 7.8 from RE models), annotators corrected and supplemented them, and a third pass by selected experienced annotators reviewed the result. Annotators had to pass test tasks first. Human performance measured on 100 test documents was 88.0 F1 for relations. Read in full text. Source: [Yao et al. 2019, DocRED](https://arxiv.org/abs/1906.06127)
- Re-DocRED re-annotated all 4,053 documents. Each candidate triple was judged by two annotators and a third resolved conflicts. Round 1 Fleiss' kappa 0.73 (79.0% of recommended triples accepted). Round 2, on the 1,000 evaluation documents, kappa 0.66 (42.6% accepted). Triples grew from 50,503 to 120,664. The authors state that "approximately 64.6% of all triples are missing in the original DocRED dataset" (12.3 versus 34.7 triples per document on dev). Retraining on the revised data improved models by about 13 F1 points. Read in full text. Source: [Tan et al. 2022, Re-DocRED](https://arxiv.org/abs/2205.12696)
- The cause named by the Re-DocRED authors: annotators only reviewed recommended triples, so anything the recommender missed was never seen by a human. A concurrent study (Huang et al. 2022) annotated 96 documents from scratch with two experts for the same reason. Read in full text (as described in Re-DocRED). Source: [Tan et al. 2022](https://arxiv.org/abs/2205.12696)

SciERC
- One domain expert annotated all documents. 12% of the data was dually annotated by 4 other domain experts. Kappa: entities 76.9%, relations 67.8%, coreference 63.8%. Read in full text. Source: [Luan et al. 2018, SciERC](https://arxiv.org/abs/1808.09602)

KLUE-NER and KLUE-RE (Korean)
- KLUE-NER: six entity types, based on the Korean TTA NER guideline and MUC-7. Sentences were pre-labelled by a model, 51 crowd workers who passed a pilot tagging test corrected them, two linguists checked the result, and six NLP researchers manually fixed remaining errors. Tags are at character level because Korean entities attach to particles inside a whitespace-delimited word. Metrics: entity-level macro F1 and character-level macro F1. Read in full text. Source: [Park et al. 2021, KLUE](https://arxiv.org/abs/2105.09680)
- I found no agreement coefficient for KLUE-NER in the NER section of the paper. Read in full text (absence checked by keyword search over that section). Source: [Park et al. 2021](https://arxiv.org/abs/2105.09680)
- KLUE-RE: 30 classes (18 person relations, 11 organisation relations, no_relation), adapted from TAC KBP. 163 workers qualified by labelling at least 4 of 5 pilot questions correctly. 3 workers labelled each example independently and the majority label became gold. Krippendorff's alpha 0.701. Workers were told to judge only from the sentence, not from outside knowledge, and to label the current relation, not a past one. Metrics: micro F1 excluding no_relation, and AUPRC over all 30 classes. Read in full text. Source: [Park et al. 2021](https://arxiv.org/abs/2105.09680)
- KLUE-RE deliberately mixed two ways of choosing entity pairs: pairs suggested by a knowledge base (likely to hold a relation) and pairs sampled uniformly at random from the sentence (mostly no_relation), so that the label distribution is realistic. Read in full text. Source: [Park et al. 2021](https://arxiv.org/abs/2105.09680)

FewRel
- Distant supervision proposed labels. Each instance was then judged by at least two annotators ("could the relation be deduced only from the sentence"), a third judged disagreements, and the final label needed two matching votes. Of 105 relations with at least 700 instances, the 100 with the highest free-marginal multirater kappa (Randolph 2005) were kept. Read in full text. Source: [Han et al. 2018, FewRel](https://arxiv.org/abs/1810.10147)

CrossRE
- Guidelines were written through seven annotation rounds (two preliminary rounds by in-house NLP experts, five official rounds by a hired linguist plus one NLP expert). Each round was done individually and followed by a group discussion that changed the guideline. The process ran about seven months, and the annotator then spent about 5 months at 0.8 FTE on the rest. Read in full text. Source: [Bassignana & Plank 2022, CrossRE](https://arxiv.org/abs/2210.09345)
- Agreement was reported separately for "is there a relation" and "which relation". On 72 doubly annotated sentences: relation identification 94.16 F1 with direction and 96.44 F1 without. Relation classification 86.65 macro-F1 with direction and 86.39 without. Entity span F1 between the two annotators 94.43. Read in full text. Source: [Bassignana & Plank 2022](https://arxiv.org/abs/2210.09345)
- CrossRE annotators could attach three extra fields to a relation: a free-text EXPLANATION, a SYNTAX AMBIGUITY flag, and an UNCERTAINTY flag for the annotator's own doubt. Read in full text. Source: [Bassignana & Plank 2022](https://arxiv.org/abs/2210.09345)

BioRED
- 600 PubMed abstracts. Every article was annotated by three annotators. Items the three could not agree on went to a senior annotator. Two more biologists judged whether each relation was a novel finding or background. Agreement: entities 97.01%, relations 77.91%, novelty 85.01%. Read in full text. Source: [Luo et al. 2022, BioRED](https://arxiv.org/abs/2204.04263)

Cross-dataset survey
- A survey of 591 dataset papers found that only 22% mention a pilot study, 22% of those with human annotators report an iterative guideline-refinement loop, 52% use agreement and 18% use error-rate estimation for quality checks, and 46% of labelling datasets do not report the adjudication method clearly. The authors judge 30% of the works as subpar. Read in full text. Source: [Klie, Eckart de Castilho & Gurevych 2024, Computational Linguistics](https://aclanthology.org/2024.cl-3.1)

### Inferences
- Normal agreement for relation labelling by trained annotators with a closed relation list is roughly kappa/alpha 0.66 to 0.87 (SciERC 0.68, KLUE-RE 0.70, Re-DocRED 0.66-0.73, Re-TACRED 0.77, TACRED Revisited 0.80-0.87). Untrained crowd work with weak definitions gave 0.54 (original TACRED). A kappa of 0.00-0.18 is far outside this range and points to a protocol problem, not to ordinary annotator noise.
- Every dataset above gave annotators a closed list of relations with definitions. None asked annotators to judge free-form relation claims with a one-page sheet. The team's missing relation list is the largest single difference from standard practice.
- CrossRE's UNCERTAINTY flag is direct precedent for separating "I am not sure" from the label itself. The team's annotator used "implied" to express doubt because the form had no other place to put doubt.
- The DocRED history shows that asking a human only to accept or reject model output gives good precision estimates and bad recall estimates. Two thirds of true triples were never shown to a human.
- The Re-TACRED WRONG_TYPES label is precedent for an explicit "an endpoint or type is wrong" option, so that annotators do not force a wrong-endpoint claim into right/wrong.

### Gaps
- No published kappa or F1 agreement figure for ACE 2005 was found. The catalogue page and the LREC 2006 paper give the process but no coefficient.
- KLUE-NER agreement is not reported in the paper. The KLUE datasheet was not opened.
- SciERC, FewRel and DocRED guideline lengths were not found. Re-TACRED and CrossRE publish their guidelines in appendices or repositories, which I did not page-count.
- Huang et al. 2022 (96 DocRED documents annotated from scratch) was not opened. Its numbers are not verified.

## 2. Which agreement statistics are appropriate when one label dominates, and what thresholds count as acceptable?

### Takeaway
Kappa collapses when almost every item gets the same label, so methodologists recommend reporting per-category (positive and negative) specific agreement, which equals F1 between annotators, next to any chance-corrected coefficient. Gwet's AC1 removes the paradox but can also hide a real disagreement on the rare category, so it is not a substitute for the per-category numbers.

### Cited Findings
- Artstein & Poesio describe the "prevalence problem" as "the exceeding difficulty in getting high agreement values when most of the items fall under one category", and the separate "bias problem" where pi and kappa diverge when the two annotators' label distributions differ. Read in full text. Source: [Artstein & Poesio 2008, Computational Linguistics](https://aclanthology.org/J08-4004.pdf)
- Worked example of the paradox from a three-rater study of 57 trials: observed agreement 0.842, kappa 0.042, Gwet's AC1 0.881, because one category held 51 to 57 of the 57 items for each rater. The authors conclude it "would always be appropriate to adopt the AC1 statistic". They cite sensitivity studies showing the paradox appears once one category exceeds about 60% prevalence. Source: [Zec et al. 2017, "High Agreement and High Prevalence: The Paradox of Cohen's Kappa"](https://pmc.ncbi.nlm.nih.gov/articles/PMC5712640)
- In a personality-disorder study, kappa ranged from 0 to 1.000 (mean 0.821) while AC1 ranged from 0.752 to 1.000 (mean 0.953). AC1 stayed close to percent agreement as prevalence changed. One co-author is Gwet, who invented AC1. Search snippet only. Source: [Wongpakaran et al. 2013, BMC Med Res Methodol](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC3643869/)
- The opposite view exists: Vach (2005) argues that kappa's dependence on prevalence is not a defect. Search snippet only. Source: [Xie 2013, FCSM paper](https://www.fcsm.gov/assets/files/docs/J4_Xie_2013FCSM.pdf)
- Positive specific agreement is 2a/(2a+b+c), where a is the count both raters marked positive and b, c are the counts only one did. It is identical to the F-measure between the two raters. Kappa cannot be computed when the number of negative cases is undefined (as in span marking), and kappa approaches positive specific agreement as the negative count grows. The authors recommend average pairwise F-measure as the reliability figure in that setting. Source: [Hripcsak & Rothschild 2005, JAMIA](https://pmc.ncbi.nlm.nih.gov/articles/PMC1090460)
- Thresholds. Krippendorff's convention: rely on alpha at or above 0.800, draw only tentative conclusions between 0.667 and 0.800, discard below 0.667. Search snippet only. Source: [Wikipedia, Krippendorff's alpha (citing Krippendorff 2004)](https://en.wikipedia.org/wiki/Krippendorff%27s_alpha)
- Thresholds. McHugh's stricter table for kappa: 0-0.20 none, 0.21-0.39 minimal, 0.40-0.59 weak, 0.60-0.79 moderate, 0.80-0.90 strong, above 0.90 almost perfect. She states "any kappa below 0.60 indicates inadequate agreement". Source: [McHugh 2012, Biochemia Medica](https://pmc.ncbi.nlm.nih.gov/articles/PMC3900052/)
- Klie et al. recommend: percent agreement "should rarely be used and never the only employed agreement measure". Use Cohen's kappa for two annotators, Fleiss' kappa for several randomly assigned annotators, Krippendorff's alpha otherwise. They found 52% of papers state an agreement value with no interpretation. Read in full text. Source: [Klie et al. 2024](https://aclanthology.org/2024.cl-3.1)
- Hada et al. chose to report percent agreement next to Fleiss' kappa for their multilingual LLM-evaluator study because their labels were skewed and "kappa values can be misleading" in that case. Read in full text. Source: [Hada et al. 2024, EACL Findings](https://arxiv.org/abs/2309.07462)
- Thakur et al. show the reverse danger for percent agreement: LLM judges with high percent agreement with humans can still assign scores 10-20 points away from the human scores, and Scott's pi separates judges that percent agreement cannot. Read in full text. Source: [Thakur et al. 2024, Judging the Judges](https://arxiv.org/abs/2406.12624)

### Inferences
- Calculation on the team's reported numbers (150 items, human marked 0 wrong, agent marked 17 wrong, so 133 agreements): percent agreement 88.7%, Cohen's kappa 0.00, Gwet's AC1 0.87, specific agreement on "right" 0.94, specific agreement on "wrong" 0.00. AC1 would have reported 0.87 for a study in which the two judges never once agreed that a claim was wrong. So AC1 alone would have hidden the failure. The number that exposes it is the specific agreement on the rare "wrong" label.
- Recommended reporting set for a skewed right/wrong judgment: the full 2x2 table, specific agreement for each label, kappa or alpha, and optionally AC1. If the rare label has fewer than about 20-30 items the coefficient is too unstable to interpret, so the pilot sample should be enriched with likely-wrong items (see section 8).
- For span tasks (entity mentions), where negatives are undefined, pairwise F1 between annotators is the standard and theoretically justified agreement figure (Hripcsak & Rothschild).
- A defensible target, taken from the dataset practice in section 1 plus the thresholds here: alpha or kappa at or above 0.67 to proceed with caution, at or above 0.80 to rely on the labels, and specific agreement on the rare label reported separately.

### Gaps
- Feinstein & Cicchetti (1990) and Gwet (2008) were not opened. They are cited through Zec et al. 2017.
- Krippendorff's own text for the 0.667/0.800 thresholds was not opened. The wording here comes from a secondary source.
- No source gives a minimum number of rare-label items needed for a stable kappa. The 20-30 figure above is my judgment, not a cited rule.

## 3. How to measure precision by sampling and recall without exhaustive gold, and what sample sizes are needed?

### Takeaway
Precision is estimated by having humans judge a random sample of the system's outputs. Recall needs a different denominator: either a small set of documents annotated exhaustively and independently of any system, or a pool of all systems' outputs (which gives relative recall and is biased against a new system). Around 200 judged items give a 95% interval of about plus or minus 5 points at precision 0.8-0.9.

### Cited Findings
- TAC KBP scored slot filling against a pool: recall = correct equivalence classes returned / known equivalence classes, where "known" means found by any system or by the human annotators. Source: [TAC 2010 overview slides, NIST](https://tac.nist.gov/publications/2010/presentations/TAC2010_Overview.pdf)
- Pooling is biased against systems that did not contribute to the pool: a correct relation that no earlier system predicted is scored wrong. On TAC KBP 2015 data this penalised new systems by 2% F1 on average, while typical research improvements are under 1% F1. The authors propose labelling a new system's unjudged predictions on demand and using importance weighting. Read in full text. Source: [Chaganty, Paranjape & Liang 2017, EMNLP](https://aclanthology.org/D17-1109.pdf)
- Human annotators are also an imperfect recall reference: in TAC 2010 the human slot-filling F1 was 61.06 on regular slots and 56.80 on surprise slots. Read in full text (slides). Source: [TAC 2010 overview slides](https://tac.nist.gov/publications/2010/presentations/TAC2010_Overview.pdf)
- DocRED shows what happens when recall is measured only against reviewed recommendations: about 64.6% of true triples were missing from the gold set. Read in full text. Source: [Tan et al. 2022, Re-DocRED](https://arxiv.org/abs/2205.12696)
- Exhaustive from-scratch annotation of a small document set is the alternative used for DocRED by Huang et al. (96 documents, two experts). Read in full text (as described in Re-DocRED). Source: [Tan et al. 2022](https://arxiv.org/abs/2205.12696)
- KGGen's MINE-1 is a fact-recovery form of recall: 100 articles, 15 facts per article that are manually verified to be in the article, and the score is the share of facts recoverable from the extracted graph. Read in full text. Source: [Mo et al. 2025, KGGen](https://arxiv.org/abs/2502.09956)
- Sample-size reference point from the annotation literature: with a true error rate of 5%, a sample of 456 gives a 95% interval with half-width about 0.02. Read in full text. Source: [Klie et al. 2024, footnote 12](https://aclanthology.org/2024.cl-3.1)
- NLP test sets are often too small to detect the differences papers claim. Card et al. give a simulation-based power analysis and report that a typical 2,000-sentence MT test set has about 75% power to detect a 1 BLEU difference. Search snippet only. Source: [Card et al. 2020, EMNLP](https://aclanthology.org/2020.emnlp-main.745)

### Inferences
- Calculation: 95% Wilson score intervals for an observed precision, by number of judged items.

| Items judged | Observed 0.80 | Observed 0.85 | Observed 0.90 |
| --- | --- | --- | --- |
| 50 | 0.670-0.888 | 0.715-0.917 | 0.786-0.957 |
| 100 | 0.711-0.867 | 0.767-0.907 | 0.826-0.945 |
| 150 | 0.729-0.856 | 0.788-0.901 | 0.842-0.938 |
| 200 | 0.739-0.850 | 0.794-0.893 | 0.851-0.934 |
| 300 | 0.751-0.841 | 0.805-0.886 | 0.861-0.929 |
| 400 | 0.758-0.836 | 0.812-0.882 | 0.867-0.926 |
| 600 | 0.766-0.830 | 0.819-0.876 | 0.873-0.922 |
| 1000 | 0.774-0.824 | 0.827-0.871 | 0.880-0.917 |

- Reading the table: 150 items cannot separate precision 0.80 from 0.85. To separate two systems that differ by 5 points using independent samples needs roughly 600-1000 items each. Judging the same source passages for both systems and using a paired test needs far fewer (see section 8).
- These intervals assume independent items. Claims from the same document are correlated, so the sample should be drawn across many documents, and the interval should be computed with a document-level bootstrap. This is standard statistical practice, not from a cited source.
- Clopper-Pearson intervals are slightly wider than Wilson at these sizes. I did not compute them.
- For recall with no gold data, the option with the least bias is exhaustive, system-independent annotation of a small document set by two people, followed by adjudication. Pooled recall across the team's own systems is cheap but is only relative recall, and Chaganty et al. show it penalises whichever system finds things the others miss.
- A two-annotator exhaustive pass also allows a capture-recapture estimate of how many true items both annotators missed (Lincoln-Petersen: total is about n1 x n2 / overlap). This is my suggestion. I found no information-extraction paper that validates it.

### Gaps
- I found no reliable source applying capture-recapture to entity/relation annotation. One search returned nothing on point.
- TAC KBP assessor agreement figures were not found. The 2010 overview gives human slot-filling F1 only.
- No source gives a rule for how many exhaustively annotated documents are enough for a recall estimate. The count needed depends on triples per document.

## 4. Which decompositions of the judgment raise human agreement?

### Takeaway
Projects that split "is this extraction right" into separate questions (endpoint exactness, relation existence, relation type, direction, support in the text, factuality) report agreement per question, and the simple questions reach high agreement. The evidence is mostly per-project agreement figures, not controlled comparisons of decomposed versus undivided judging.

### Cited Findings
- CrossRE split relation extraction into relation identification and relation classification specifically to see whether disagreement came from unclear label definitions or from unclear relation existence. Agreement: identification 94.16 F1 with direction (96.44 without), classification 86.65 macro-F1 with direction (86.39 without), entity spans 94.43 F1. Read in full text. Source: [Bassignana & Plank 2022](https://arxiv.org/abs/2210.09345)
- TAC KBP assessment separates the filler judgment from the justification judgment. Fillers are Correct, Wrong or Inexact. Justification strings are Correct, Wrong, Inexact-Short or Inexact-Long. Correct fillers are then grouped into equivalence classes as a separate step. The rule for Correct is that the filler "is supported by the document from which it was extracted" and meets the slot description. The 2014 assessment guideline is 17 pages and refers to a separate slot-description document. Read in full text. Source: [TAC KBP 2014 Assessment Guidelines V1.0](https://tac.nist.gov/2014/KBP/ColdStart/guidelines/TAC_KBP_2014_Assessment_Guidelines_V1.0.pdf)
- TAC KBP scoring also has a Redundant category for fillers that duplicate the reference knowledge base or another filler. Search snippet only. Source: [TAC KBP 2013 slot filling scorer notes](https://surdeanu.cs.arizona.edu/kbp2013/software.php)
- LDC's ACE adjudication tool presents one decision type at a time (for example all entity-type decisions) and this raised adjudication speed over 2004 despite a harder task. Read in full text. Source: [Medero et al., LREC 2006](https://www.ldc.upenn.edu/sites/default/files/lrec2006-efficient-approach-decision-points.pdf)
- Re-TACRED limited each question to at most 9 candidate relations and added a separate WRONG_TYPES answer. Kappa rose from 0.54 (TACRED) to 0.77. The paper changed several things at once, so the gain cannot be assigned to one change. Read in full text. Source: [Stoica et al. 2021](https://arxiv.org/abs/2104.08398)
- FactBank annotated event factuality (certain / probable / possible, positive / negative, plus underspecified) as its own layer and reports kappa 0.81. Search snippet only. Source: [FactBank 1.0 documentation, LDC2009T23](https://catalog.ldc.upenn.edu/docs/LDC2009T23/readme.pdf)
- Universal Decompositional Semantics asks crowd workers simple questions such as "did this event happen". Reported raw agreement 0.82 (UDS-IH1) and 0.84 with Cohen's kappa 0.66 (UDS-IH2, two annotators per predicate, 20,580 predicates). The dataset paper states that the decomposed questions are "easy for naive native speakers to answer", which lets annotation be crowd-sourced with high agreement. Search snippet only. Sources: [Rudinger et al. 2018, Neural models of factuality](https://arxiv.org/abs/1804.02472), [White et al. 2019, UDS dataset](https://ar5iv.labs.arxiv.org/html/1909.13851)
- BioRED measured agreement separately for entities (97.01%), relations (77.91%) and the novel-versus-background judgment (85.01%). Read in full text. Source: [Luo et al. 2022](https://arxiv.org/abs/2204.04263)
- OpenIE evaluation. BenchIE argues that token-overlap scoring against gold is "overly lenient" and replaces it with "fact synsets" that list every acceptable surface form of one fact, so a system extraction is matched as a whole fact. Read in full text. Source: [Gashteovski et al. 2022, BenchIE](https://arxiv.org/abs/2109.06850)
- OpenIE evaluation. CaRB found the earlier OIE2016 gold data "rather noisy", rebuilt it with trained and qualified crowd workers, and validated both datasets against 50 sentences annotated by two experts. Read in full text. Source: [Bhardwaj et al. 2019, CaRB](https://aclanthology.org/D19-1651.pdf)
- OpenIE evaluation. WiRe57 has 57 sentences and 343 tuples by two expert annotators with a written guideline. Agreement was measured on only three extra sentences (85.2%). Search snippet only. Source: [Lechelle et al. 2019, WiRe57](https://arxiv.org/abs/1809.08962)
- For generative relation extraction, exact-match scoring against references is "inaccurate (and pessimistic)" because models express the same content in different forms. The authors used human judges to decide whether output conveys the same information as the reference. Search snippet only. Source: [Wadhwa, Amir & Wallace 2023, ACL](https://aclanthology.org/2023.acl-long.868)

### Inferences
- A judgment form consistent with these precedents has separate fields: (1) subject endpoint exact / inexact / wrong, (2) object endpoint exact / inexact / wrong, (3) does the passage state any relation between them, yes or no, (4) is the relation label right, chosen from a closed list, (5) is the direction right, (6) status: asserted fact / negated / conditional or hypothetical / plan or future, (7) annotator confidence, kept apart from every label above. Each field gets its own agreement figure.
- "Explicit versus implied" should be its own field with a written test (for example: "would a reader who knows nothing else accept this from this passage alone"), copied from the KLUE-RE and FewRel instruction to judge only from the given text. The team's annotator merged "implied" with "doubtful" because the form had one field for both.
- TAC KBP's Inexact category is the precedent for partial span matches. Report strict (exact only) and lenient (exact plus inexact) precision.
- The evidence that decomposition raises agreement is indirect. CrossRE, Re-TACRED and ACE changed several things at once. No source here ran a controlled test of decomposed versus single-question judging on the same items.

### Gaps
- No controlled experiment comparing decomposed and undivided relation judgments was found.
- FactBank and UDS figures are snippet-only. The FactBank paper could not be fetched (certificate error on the author's site).
- AMR agreement (Smatch between annotators) was not researched.
- No published decomposition scheme for Korean relation judgments was found beyond KLUE-RE's instructions.

## 5. How reliable are LLM judges for extraction and fact verification, especially in Korean, and what validation is recommended first?

### Takeaway
The best LLM judges reach roughly human-level agreement on English preference tasks, but they are lenient, order-sensitive, favour their own outputs, and vary strongly by task. For non-English text, measured consistency and accuracy drop, and the one Korean benchmark finds that judges fail to penalise factual errors. The literature's condition for using a judge is validation against a human-labelled subset for the specific task, with a formal test.

### Cited Findings

General reliability and biases
- GPT-4 as judge matched human preferences at over 80% agreement, "the same level of agreement between humans", on MT-bench and Chatbot Arena. The same paper documents position bias (Claude-v1 gave consistent verdicts after swapping answer order in only 23.8% of cases and favoured the first answer in 75.0%. Only GPT-4 was consistent in more than 60% of cases), verbosity bias and self-enhancement bias. Read in full text. Source: [Zheng et al. 2023](https://arxiv.org/abs/2306.05685)
- Across 13 judge models, only the best and largest aligned reasonably with humans, and even those differed by up to 5 points from human-assigned scores. Judges show "a bias toward leniency" and sensitivity to prompt complexity. Human-human alignment in that setup was 96%. Read in full text. Source: [Thakur et al. 2024](https://arxiv.org/abs/2406.12624)
- JUDGE-BENCH: 20 datasets with human annotations, 11 LLMs. Results show "substantial variance across models and datasets", depending on the property judged, the expertise of the human judges, and whether the text is human- or model-written. Conclusion: "LLMs should be carefully validated against human judgments before being used as evaluators." Read in full text. Source: [Bavaresco et al. 2024/2025](https://arxiv.org/abs/2406.18403)
- LLM evaluators score their own outputs higher than humans do, and the strength of this self-preference correlates linearly with the model's ability to recognise its own text. Read in full text. Source: [Panickssery et al. 2024](https://arxiv.org/abs/2404.13076)
- In GraphRAG evaluation with an LLM judge, comparing a method against itself with the two answers swapped changed win rates by over 30%. The authors also report length bias and trial-to-trial inconsistency. Read in full text. Source: [Zeng et al. 2025](https://arxiv.org/abs/2506.06331)

Non-English and Korean
- GPT-4 evaluators calibrated against 20K human judgments in eight languages (no Korean) showed "a bias towards higher scores", especially for low-resource and non-Latin-script languages. The evaluator gave the top score in most cases even where human annotators disagreed or scored lower. Read in full text. Source: [Hada et al. 2024](https://arxiv.org/abs/2309.07462)
- Five judge models, five tasks, 25 languages including Korean: judgments on parallel data were inconsistent across languages, with average Fleiss' kappa about 0.3. Consistency was worst for low-resource languages. Neither multilingual training nor larger scale directly improved it. GPT-4o was the most consistent. The authors propose an ensemble of judges. Read in full text. Source: [Fu & Liu 2025, How Reliable is Multilingual LLM-as-a-Judge?](https://arxiv.org/abs/2505.12201)
- MM-Eval: 12 evaluator models on 18 languages reached an overall average accuracy of 68.9% where random guessing gives 50%. For low-resource languages evaluators gave lower scores to good responses and higher scores to bad ones. Read in full text. Source: [Son et al. 2024, MM-Eval](https://arxiv.org/abs/2410.17578)
- KUDGE (Korean): human scores came from 15 annotators with rubrics and reference answers. Two annotators were identical or within 1 point in 83.85% of cases. The pointwise set has 2,506 instances and the pairwise set 818. GPT-4o as judge: pointwise accuracy 61.26 (random 30.86), Pearson 0.62, pairwise accuracy 87.76. Claude-3.5-Sonnet: 56.46, 0.59, 89.11. Pearson correlation stayed below 0.6 for most models. Read in full text. Source: [Son et al. 2024, KUDGE](https://arxiv.org/abs/2409.11239)
- KUDGE also found that Korean judging ability is predicted better by English judging ability (RewardBench) than by Korean benchmark scores, and that proprietary and fine-tuned judges "fail to detect and penalize instances containing false information or cultural misrepresentations", so "they may not serve effectively as factual verifiers in unfamiliar languages or cultural contexts". Read in full text. Source: [Son et al. 2024, KUDGE](https://arxiv.org/abs/2409.11239)
- Korean rubrics: six low-cost models from three providers judged Korean support dialogues with rubrics written in Korean and in English. Cross-provider Cohen's kappa was 0.687 with Korean rubrics and 0.745 with English rubrics (difference -0.058, 95% CI -0.072 to -0.045). Disagreement concentrated on negated, conditional and exception clauses (odds ratio 5.6 versus affirmative). One model changed its verdict between two same-meaning items in 11-15% of cases. The study has no human labels and all materials were LLM-drafted. Abstract read. Source: [Han & Kim 2026, Same Rule, Different Verdicts](https://arxiv.org/abs/2611.04091)
- Two Korean papers reportedly give judge-versus-human agreement: a Korean neologism benchmark (81.3% agreement, kappa 0.72 over three levels, lower for usage-conditioned definitions at 72%, kappa 0.57) and a Korean statute QA benchmark (88.30% agreement with humans, human-human kappa 0.88, judge false-negative rate 10.80%). Search snippet only. These numbers are not in the abstracts I opened, so they are not verified. Sources: [KoAGE, arXiv 2610.19399](https://arxiv.org/abs/2610.19399), [Beyond Case Law, arXiv 2604.06173](https://arxiv.org/abs/2604.06173)

Validation protocols
- The Alternative Annotator Test: have at least three human annotators label a subset of 50 to 100 items, then test for each human whether the LLM agrees with the remaining humans at least as well as that human does, within a cost margin epsilon (0.1 to 0.2 in the paper's experiments), with a false-discovery-rate correction. The LLM may replace humans if its "winning rate" is at least 0.5. Closed models such as GPT-4o passed on some of ten datasets and open models passed less often. Read in full text. Source: [Calderon, Reichart & Dror 2025](https://arxiv.org/abs/2501.10970)
- Statistical reporting: recent work pairs a large judge-labelled set with a small human-labelled calibration set, corrects the judge's bias, and builds confidence intervals that include uncertainty from both sets (prediction-powered inference style). One reported case used 100 human labels with 8,400 judge labels. Search snippet only. Sources: [How to Correctly Report LLM-as-a-Judge Evaluations, arXiv 2511.21140](https://arxiv.org/abs/2511.21140), [Efficient Inference for Noisy LLM-as-a-Judge Evaluation, arXiv 2601.05420](https://arxiv.org/abs/2601.05420)
- KGGen validated its LLM judge on 60 randomly selected fact-graph pairs scored by hand: 90.2% agreement, correlation 0.80. Read in full text. Source: [Mo et al. 2025](https://arxiv.org/abs/2502.09956)

### Inferences
- No study I found measures LLM-judge agreement with humans on Korean entity/relation extraction claims. The closest evidence (KUDGE) says Korean factual errors are the specific thing judges miss. This supports the team's decision not to rely on a large LLM judge until the design is validated.
- The Korean-rubric study suggests that negation, condition and exception are where judges disagree most. Those are exactly the factuality cases (negated, conditional, planned) in the team's task. Judge validation items should over-sample them.
- A defensible gate before trusting a judge on this task: (1) a human-adjudicated calibration set of 100-200 claims with at least 30 known-wrong claims, (2) judge-versus-human specific agreement on "wrong" reported next to kappa, (3) the alt-test with three human annotators on 50-100 items, (4) the judge model comes from a different family than the extractor (self-preference), (5) item order and candidate order randomised (position bias), (6) a standing human audit of a random share of judge verdicts, with the judge's measured error rates used to correct the reported precision.
- Leniency bias means an unvalidated judge will overstate precision. The team's agent marked 17 of 150 wrong while the human marked 0, so in the team's run the human was the lenient party. That is a guideline problem on the human side and should be fixed before any judge is compared to the human.
- Using two or three judges from different model families and treating disagreement as "send to human" is supported by Fu & Liu's ensemble result and by the cross-provider kappa of 0.69-0.75, but no source shows that judge ensembles remove shared leniency.

### Gaps
- No Korean human-versus-LLM agreement study for information extraction or triple verification was found.
- KoAGE and the Korean legal QA agreement figures are not verified in full text.
- The prediction-powered-inference papers were not opened. No verified recommendation for calibration-set size was found beyond the alt-test's 50-100 items with three annotators.
- No source quantifies a recommended ongoing human audit rate.

## 6. Which non-LLM or small-model automatic checks can serve as independent evidence?

### Takeaway
Small entailment-based checkers reach GPT-4-level accuracy on English grounding benchmarks, but I found no measured Korean accuracy for MiniCheck, AlignScore, SummaC or FactCC. Korean NLI models exist and score 86-89% on KLUE-NLI after fine-tuning. They are usable as a second signal only after the team measures them on its own adjudicated set.

### Cited Findings
- LLM-AggreFact (English, human-annotated grounding benchmark), balanced accuracy averaged over 10 datasets: GPT-4 75.3, MiniCheck-FT5 (770M parameters) 74.7, MiniCheck-RoBERTa 72.7, AlignScore 70.4, SummaC-ZS 67.9, SummaC-CV 62.1. MiniCheck is described as about 400 times cheaper than GPT-4. Read in full text. Source: [Tang, Laban & Durrett 2024, MiniCheck](https://arxiv.org/abs/2404.10774)
- AlignScore is a fine-tuned RoBERTa model (125M and 355M parameters) trained on a unified alignment function over several English tasks. Read in full text. Source: [Zha et al. 2023, AlignScore](https://arxiv.org/abs/2305.16739)
- Even the best checkers, LLM or small model, are at about 75% balanced accuracy on this benchmark. Read in full text. Source: [Tang et al. 2024](https://arxiv.org/abs/2404.10774)
- Korean NLI. KLUE-NLI was written by humans in Korean. In a check with four annotators on 100 pairs, 91.00% of individual annotations matched the KLUE-NLI gold label, versus 64.50% for KorNLI, whose test set is translated from XNLI. Read in full text. Source: [Park et al. 2021, KLUE](https://arxiv.org/abs/2105.09680)
- Fine-tuned accuracy on KLUE-NLI from the KLUE baseline table: mBERT-base 73.20, XLM-R-base 77.33, XLM-R-large 85.93, KLUE-RoBERTa-large 89.17. On KLUE-RE the same table gives micro-F1 71.13 for KLUE-RoBERTa-large and 58.39 for XLM-R-large. Read in full text. Source: [Park et al. 2021, KLUE](https://arxiv.org/abs/2105.09680)
- Korean is not one of the 15 XNLI languages, so XNLI results say nothing about Korean. Search snippet only. Source: [Conneau et al. 2018, XNLI](https://arxiv.org/abs/1809.05053)
- A multilingual factual-consistency model (mFACE) was evaluated on XNLI and on the English TRUE benchmark. Fine-tuning on non-English data slightly lowered its English score. No Korean result was reported in what I saw. Search snippet only. Source: [Aharoni et al. 2022, mFACE](https://arxiv.org/abs/2212.10622)
- Korean hallucination benchmarks exist (K-HALU, ICLR 2025, faithfulness of statements against Korean documents in seven domains) but they evaluate LLMs, not NLI-style checkers. Search snippet only. Source: [Seo et al. 2025, K-HALU](https://proceedings.iclr.cc/paper_files/paper/2025/hash/cfcadfe84ee49908cde1fc2992c38d20-Abstract-Conference.html)
- String grounding as a check is built into TAC KBP: a filler must be supported by the document it was extracted from, and justification strings are assessed for exactness. Read in full text. Source: [TAC KBP 2014 Assessment Guidelines](https://tac.nist.gov/2014/KBP/ColdStart/guidelines/TAC_KBP_2014_Assessment_Guidelines_V1.0.pdf)
- Cross-system agreement as a signal for label errors: TACRED Revisited selected examples for re-annotation by disagreement among 49 models, and half of those turned out mislabelled, versus about 8-9% in the control group. Read in full text. Source: [Alt et al. 2020](https://arxiv.org/abs/2004.14855)

### Inferences
- Checks that need no model and are safe to use now: (a) does each endpoint string occur in the cited passage, after Unicode normalisation and allowing Korean particles attached to the entity, (b) does the cited evidence span exist in the source, (c) is the relation label in the closed list and are the endpoint types allowed for that relation. These catch invented endpoints and schema violations. They say nothing about whether the relation holds.
- An NLI check ("passage entails a sentence rendered from the triple") is plausible for Korean with a KLUE-NLI-trained model, but the 86-89% figure is in-domain accuracy on KLUE's own sources. Mixed Korean-English technical text is out of domain, and the triple-to-sentence template adds its own errors. The team must measure the checker on its adjudicated set before using its output as evidence.
- MiniCheck and AlignScore are trained on English. Without a measured Korean result they should be treated as untested for Korean, not as weak or strong.
- Cross-system disagreement (small local model versus large API model on the same passage) is a good way to choose which items a human should look at, as in TACRED Revisited. It is not a correctness measure, because both systems can share the same error.

### Gaps
- No Korean accuracy figure was found for MiniCheck, AlignScore, SummaC or FactCC. One search found none.
- No Korean or Korean-English result for multilingual NLI models such as mDeBERTa-XNLI or for a multilingual MiniCheck variant was found. Model cards were not opened.
- FactCC and SummaC original papers were not opened. Their numbers here come from the MiniCheck comparison table.

## 7. How do LLM-based knowledge-graph-construction papers evaluate without gold data, and what criticisms exist?

### Takeaway
Published systems fall back on one of four designs: score against an existing English benchmark with lenient matching, have an LLM judge count wrong and missing triples, measure whether pre-verified facts can be recovered from the graph, or measure downstream question answering. Human validation, where it exists, is small (60 items in KGGen), and independent work shows the LLM-judged downstream comparisons are sensitive to answer order and length.

### Cited Findings
- EDC evaluates on WebNLG, REBEL and Wiki-NRE, which have reference triples, using the WebNLG script with Exact, Partial and Strict matching, and reports Partial F1 in its main figure. When its output uses relations outside the reference schema, token matching "becomes unsuitable" and the authors switch to manual evaluation of precision plus schema conciseness and redundancy scores. Read in full text. Source: [Zhang & Soh 2024, EDC](https://arxiv.org/abs/2404.03868)
- KGGen's MINE-1: 100 LLM-generated articles (mean 592 words), 15 facts per article extracted by an LLM and manually verified to be in the article. A fact counts as captured if an LLM, given the top-k most similar graph nodes plus nodes within two hops, says the fact can be inferred. Judge validation: 60 random fact-graph pairs scored by hand, 90.2% agreement, correlation 0.80. The paper acknowledges that "LLM-based evaluation introduces potential biases". Read in full text. Source: [Mo et al. 2025, KGGen](https://arxiv.org/abs/2502.09956)
- AutoSchemaKG measures triple precision and recall by giving DeepSeek-V3 the source text and the triples extracted by Llama-3-8B-Instruct, and asking it to list incorrect triples and facts missing from the triples. Reported entity-entity triples on the Wikipedia corpus: precision 99.13, recall 90.10, F1 94.09. The authors describe this as a "rigorous counting-based evaluation method". The passage describes no human check of the judge. Read in full text (that section). Source: [Bai et al. 2025, AutoSchemaKG](https://arxiv.org/abs/2505.23628)
- Text2KGBench provides two datasets with ontologies (Wikidata-TekGen: 10 ontologies, 13,474 sentences. DBpedia-WebNLG: 19 ontologies, 4,860 sentences) and seven metrics covering fact extraction accuracy, ontology conformance and hallucination. The sentence-triple alignments are reused from the TekGen and WebNLG corpora. Read in full text. Source: [Mihindukulasooriya et al. 2023, Text2KGBench](https://arxiv.org/abs/2308.02357)
- GraphRAG-style systems are usually compared by an LLM judge on generated questions. An independent study names two flaws: the questions are generated from vague summaries and are often unrelated to the corpus details, and the judging has position bias (win rates differ by over 30% when a method is compared with itself in swapped order), length bias and trial bias. With an evaluation that removes these, the gains of three GraphRAG methods are "much more moderate than reported previously". Read in full text. Source: [Zeng et al. 2025](https://arxiv.org/abs/2506.06331)
- A biomedical KG paper (MEDAKA) had humans label sampled triples and then ran an LLM judge on all triples, reporting close totals (96.9% versus 96.6% correct). Another (LKD-KGC) used an LLM judge for precision and stated it could not compute recall without ground truth. A financial KG benchmark (FinReflectKG-EvalBench) scores triples on faithfulness, precision and relevance with an LLM judge and checks agreement between judges. Search snippet only. Sources: [MEDAKA, arXiv 2509.26128](https://arxiv.org/abs/2509.26128), [LKD-KGC, arXiv 2505.24163](https://arxiv.org/abs/2505.24163), [FinReflectKG-EvalBench, arXiv 2510.05710](https://arxiv.org/abs/2510.05710)
- For generative relation extraction, exact-match scoring is pessimistic and human judgment of equivalence is needed. Search snippet only. Source: [Wadhwa et al. 2023](https://aclanthology.org/2023.acl-long.868)
- Token-level partial matching is "overly lenient and overestimates" extraction quality in OpenIE. Read in full text. Source: [Gashteovski et al. 2022, BenchIE](https://arxiv.org/abs/2109.06850)

### Inferences
- AutoSchemaKG's recall has the judge both define the denominator (facts it thinks are in the text) and score against it. A recall of 90% measured this way is the judge's opinion of coverage, not recall against an independent reference. With the leniency findings in section 5, the 99% precision figure should be read as an upper bound. This is my reading. I found no published critique naming this paper.
- KGGen's MINE-1 scores whether a fact can be inferred from a two-hop neighbourhood, so a graph can score well while containing many wrong triples. It measures information retention, not precision. Its articles and facts are LLM-generated English text, so it does not transfer to Korean technical documents.
- Close aggregate totals such as 96.9% versus 96.6% do not show item-level agreement. Two judges can have the same total and disagree on which items are wrong, which is exactly the team's 89%-agreement, kappa-0.00 situation. Papers that report only matching totals have not validated their judge.
- EDC's Partial F1 and BenchIE's criticism point in opposite directions. Lenient matching overstates quality and strict matching understates it for generative output. Reporting both, plus a human-judged sample, is the only design neither criticism applies to.
- None of the KG-construction papers above evaluates on Korean.

### Gaps
- I found no paper that directly criticises the evaluations of EDC, KGGen or AutoSchemaKG by name. The criticisms above for those three are my inferences from general findings.
- The original GraphRAG paper was not opened. Its evaluation is described through Zeng et al. 2025.
- 2026 successors were not systematically searched. Two 2026 workshop papers appeared in the session's downloads but were not read.
- MEDAKA, LKD-KGC and FinReflectKG details are snippet-only.

## 8. What does a small, defensible evaluation design look like for a small team?

### Takeaway
The literature supports a staged design: fix a closed relation list and a decomposed judgment form, run pilot rounds with discussion until agreement is acceptable, build one small adjudicated gold set that includes exhaustive annotation of a few documents for recall, and only then validate any automatic judge against it. Sizes in published work are small: 50-100 items with three annotators for judge validation, 72 sentences for CrossRE's final agreement check, 96 documents for from-scratch recall annotation.

### Cited Findings
- Guideline development by rounds: CrossRE needed two preliminary and five official rounds, each done individually and followed by a discussion that revised the guideline, before agreement was high enough for one annotator to continue alone. Read in full text. Source: [Bassignana & Plank 2022](https://arxiv.org/abs/2210.09345)
- Annotator qualification before real work: TACRED Revisited used a 500-sentence trial annotation. Re-TACRED required 100% on a qualification test and mixed hand-labelled control items into the work. KLUE-RE required 4 of 5 pilot questions correct. DocRED required passing test tasks. Read in full text. Sources: [Alt et al. 2020](https://arxiv.org/abs/2004.14855), [Stoica et al. 2021](https://arxiv.org/abs/2104.08398), [Park et al. 2021](https://arxiv.org/abs/2105.09680), [Yao et al. 2019](https://arxiv.org/abs/1906.06127)
- Number of annotators: two independent annotators plus a third to resolve disagreements is the most common design (TACRED Revisited, FewRel, Re-DocRED). KLUE-RE and BioRED used three per item. SciERC used one annotator for everything and double annotation on 12%. Read in full text. Sources as in section 1.
- Recommended annotation process: an iterative loop in which pilot studies refine the scheme and guideline. Only 22% of surveyed dataset papers mention a pilot. Agreement should be reported with an interpretation, percent agreement never alone, and the adjudication method stated. Read in full text. Source: [Klie et al. 2024](https://aclanthology.org/2024.cl-3.1)
- Judge validation size: at least three annotators on 50 to 100 items. Read in full text. Source: [Calderon et al. 2025](https://arxiv.org/abs/2501.10970)
- Limit the options per question and give an explicit escape label: Re-TACRED capped candidate relations at 9 and added WRONG_TYPES. Read in full text. Source: [Stoica et al. 2021](https://arxiv.org/abs/2104.08398)
- Separate fields for doubt and explanation: CrossRE's UNCERTAINTY flag and EXPLANATION text. Read in full text. Source: [Bassignana & Plank 2022](https://arxiv.org/abs/2210.09345)
- Recall needs system-independent annotation: DocRED's review-only design missed about 64.6% of triples. Read in full text. Source: [Tan et al. 2022](https://arxiv.org/abs/2205.12696)
- A gold set built from one system's outputs is biased against other systems by about 2% F1 on average in TAC KBP. Read in full text. Source: [Chaganty et al. 2017](https://aclanthology.org/D17-1109.pdf)
- Korean-specific design choices in KLUE: character-level entity spans and both entity-level and character-level F1, a Korean NER guideline (TTA) as the base, and human-written Korean data instead of translated data (KLUE-NLI 91.00% versus KorNLI 64.50% annotator match with gold). Read in full text. Source: [Park et al. 2021](https://arxiv.org/abs/2105.09680)
- LLM judges and rubric language: cross-model agreement was lower with Korean rubrics than with English rubrics (kappa 0.687 versus 0.745). Abstract read. Source: [Han & Kim 2026](https://arxiv.org/abs/2611.04091)
- Underpowered comparisons are common in NLP, and power depends on the test, effect size, variance and sample size. Search snippet only. Source: [Card et al. 2020](https://aclanthology.org/2020.emnlp-main.745)

### Inferences
The design below is my synthesis. Each step names the finding it rests on.

1. Fix the schema before any judging. Write a closed list of relation types (CrossRE used 17, KLUE-RE 30), each with a one-sentence definition, allowed endpoint types, one positive example and one near-miss negative example in Korean and in mixed Korean-English. Basis: every dataset in section 1 with kappa at or above 0.66 had this, and the team's failed run had none.
2. Use a decomposed form with the seven fields from section 4. Put "explicit or implied" and "confidence" in separate fields. Basis: CrossRE's split agreement figures, TAC KBP's separate filler and justification judgments, CrossRE's UNCERTAINTY flag.
3. Pilot in rounds. Two people (ideally three, to allow the alt-test later) judge 30-50 items independently, compare, discuss every disagreement, and revise the guideline. Repeat on fresh items until kappa or alpha is at or above 0.67 on each field and specific agreement on the rare label is no longer near zero. Expect three to five rounds (CrossRE needed five official rounds). Pilot items are discarded from the test set.
4. Enrich the pilot and calibration samples with likely-wrong items. Choose some items where the small model and the large model disagree, or where string grounding fails, so that the "wrong" label has at least about 30 cases. Record the sampling weights so that precision can still be estimated without bias. Basis: the kappa prevalence problem (section 2) and TACRED Revisited's disagreement-based selection.
5. Build two gold sets. (a) A precision set: a random sample of extracted claims drawn across many documents and stratified by system, double-judged and adjudicated. About 200 claims per system gives roughly plus or minus 5 points at precision 0.8-0.9 (Wilson table, section 3). (b) A recall set: a small number of documents or passages annotated exhaustively from scratch by two people who do not see system output, then adjudicated. Basis: Re-DocRED and Chaganty et al.
6. Keep the test set clean. Split by document before any prompt work. Never use test documents for prompt examples or guideline examples. Freeze the guideline version and record it with every label. Judge items blind to which system produced them and in random order. Basis: pooling-bias and position-bias findings. The blind and random-order steps are standard practice and my recommendation, not from a specific source.
7. Compare a small local model with a large API model on the same passages. Pool both systems' claims, remove duplicates, judge each distinct claim once, blind. Compute precision per system and recall against the exhaustive set, with a paired test or a paired document-level bootstrap. Give both systems the same schema and instructions, and report strict and lenient matching for both. Basis: Chaganty et al. on pool bias, BenchIE and Wadhwa et al. on matching leniency. The choice of paired test is standard statistics, not from a source I opened.
8. Only then consider an automatic judge. Run the alt-test on 50-100 adjudicated items with three human annotators. Report judge-versus-human specific agreement on "wrong". Use a judge from a different model family than either extractor. Keep a standing random human audit and correct reported precision with the judge's measured error rates. Basis: section 5.
9. Report honestly: the 2x2 or confusion tables, per-field agreement, the interval on every precision and recall figure, the guideline version, and the number of items carrying the rare label.

- Smallest version that is still defensible, in my judgment: 2 annotators, 3 pilot rounds of 30-50 items, a precision set of about 200 claims per system, a recall set of 10-20 exhaustively annotated passages, and all agreement figures reported per field. This is smaller than any dataset in section 1, so it supports comparing two systems and tracking regressions. It does not support publishing an absolute quality claim with tight intervals.
- Write the guideline and the examples in the language of the documents, and check whether an eventual LLM judge behaves differently with a Korean versus an English rubric, since the one study on this found a measurable gap.

### Gaps
- No source prescribes minimum document or item counts for a small extraction evaluation. The sizes above are derived from interval arithmetic and from the smallest published examples.
- Pustejovsky & Stubbs (the MATTER annotation cycle) was not opened. The iterative-loop recommendation is cited through Klie et al. 2024 and CrossRE.
- I found no published guidance specific to annotating mixed Korean-English technical text (code-switched entity names, English terms with Korean particles).
- Paired significance testing for extraction comparisons (McNemar, paired bootstrap) was not sourced. Card et al. 2020 was seen only as a search snippet.
