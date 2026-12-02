# Korean-capable models for reading, extracting and judging Korean and Korean-English text (as of 2026-12-02)

**Verdict on the claim "general frontier models such as Claude and ChatGPT are weak at Korean, so Korean-specialised models should be preferred for Korean extraction and for judging Korean extraction output": NOT SUPPORTED as stated. One narrow part is supported.**

- Not supported for frontier API models. On every head-to-head I could open that includes both groups, the frontier API models are at or above the Korean-specialised open models: KMMLU-Redux/Pro (o1 79.55 avg, Claude 3.7 Sonnet with thinking 78.49, GPT-4.1 74.36 versus EXAONE 4.0 32B 62.30, or 70.08 with thinking), KoBALT Korean linguistics (Claude 3.7 Sonnet 0.61, GPT-4o 0.44, best open model below 0.48), KUDGE Korean judging (GPT-4o 74.51 and Claude 3.5 Sonnet 72.79 versus HyperCLOVA X 68.47 and EXAONE-3-7.8B 58.22), and FinNewsBench Korean structured extraction (GPT-5.2 0.904 versus HyperCLOVA X SEED Think 32B 0.797).
- Not supported for judging. KUDGE's regression finds that Korean ability is not a significant predictor of Korean judging accuracy, while English judging ability (RewardBench) is.
- Supported only in this narrow form: among small open-weights models of the same size (2B to 15B), Korean-specialised models score higher than general multilingual ones on Korean culture and Korea-specific knowledge sets (HAE-RAE, K-Refer, CLIcK). Almost all of that evidence is vendor self-reported. On general Korean knowledge (KMMLU) the Qwen3 models of the same size are equal or better.
- The one counter-example at large scale is vendor self-reported: SKT says A.X 4.0 (72B) beats GPT-4o on KMMLU, CLIcK and KoBALT. No independent source confirmed it, and GPT-4o is no longer a frontier model.
- Caveat on age: the independent tables use 2024 to mid-2025 frontier versions (GPT-4o, GPT-4.1, o1, o3, Claude 3.5/3.7 Sonnet). I found no independent Korean benchmark numbers for the late-2026 frontier models or for Gemma 4, Qwen3.5 or Qwen3.6.

Conventions used below: "self-reported" means the number comes from the vendor of one of the compared models. "not verified" means I could not open a primary source in this run. All access dates are 2026-12-02.

## Key question 1: Korean-specialised or Korean-strengthened open-weights LLMs (sizes, licence, date, context, GGUF/MLX, tool calling)

### Takeaway
Licence is the first filter and it removes the best-known family: EXAONE 3.5 and 4.0 are research-and-education only, with commercial use of the model and of its output expressly prohibited. The permissively licensed Korean models that fit a Mac already running a 27B Q4 model are KT Mi:dm 2.0 Base (11.5B, MIT) and Kakao Kanana 1.5 8B (Apache-2.0). HyperCLOVA X SEED Think 14B is usable under a custom NAVER licence.

### Cited Findings

| Model (exact version) | Params | Licence | Release | Context | Quantized builds | Tool calling |
|---|---|---|---|---|---|---|
| LG EXAONE 4.0 32B (also 1.2B) | 32.0B | EXAONE AI Model License 1.2 - NC. Research and education only | paper 2025-07-15 | 131,072 | card links 20 quantized repos for llama.cpp/Ollama/LM Studio. MLX 4-bit exists from mlx-community (4.0.1) and lmstudio-community | yes, vLLM `hermes` parser |
| LG EXAONE 3.5 (2.4B / 7.8B / 32B) | 2.4B-32B | EXAONE AI Model License 1.1 - NC | paper 2024-12-06 | 32,768 | official GGUF and AWQ stated on card | not stated on card |
| LG K-EXAONE | 236B MoE, about 23B active | custom. Commercial redistribution needs a separate agreement | report 2026-01-05 | 256K | not checked | not checked |
| LG EXAONE 4.5 33B (vision-language, built on 4.0 32B) | 33B | not verified | report arXiv 2604.08644 (2026-04) | not verified | not verified | not verified |
| NAVER HyperCLOVA X SEED Think 14B | 14.74B | HyperCLOVA X SEED Model License Agreement (custom) | report 2025-06-27 | 32K | card links 3 quantized repos | yes, own format. vLLM needs the hcx-vllm-plugin |
| NAVER HyperCLOVA X SEED Think 32B | 32B | not verified | report arXiv 2601.03286 (2026-01) | not verified | not verified | not verified |
| Kakao Kanana 1.5 8B instruct (2505) | 8B | Apache-2.0 | 2025-05-23 | 32K native, 128K with YaRN enabled by hand | card links 22 quantized repos | function calling improved, FunctionChatBench 58.00. No template documented on card |
| Kakao Kanana-2 30B-A3B (instruct / thinking) | 30B MoE, 3B active | Kanana License (custom, terms not verified) | announced 2025-12-19, updated 2026-01-20 | 32,768 native, 128K with YaRN | card lists 1 quantized repo | yes, vLLM `hermes`, SGLang `qwen` |
| SKT A.X 4.0 | 72B (Qwen2.5 base) | tagged "qwen" on the card, terms not stated | 2025-07-03 | 131,072 | card links 6 quantized repos | yes, vLLM `hermes` |
| SKT A.X 4.0 Light | 7B | not verified | 2025-07 | 16,384 | not verified | not verified |
| KT Mi:dm 2.0 Base instruct | 11.5B | MIT | 2025-07-04 | not stated on card | card links 12 quantized repos. MLX Q8 community upload exists | yes, vLLM Mi:dm parser added 2025-10-29 |
| KT Mi:dm 2.0 Mini instruct | 2.3B | MIT | 2025-07-04 | not stated | not checked | same family |
| Upstage Solar Open 100B | 102.6B MoE, 12B active | Upstage Solar License for weights (terms not verified), Apache-2.0 for code | report 2026-01 | 128K | 14 quantized repos, official INT4 by Nota AI | yes, vLLM `solar_open` parser |
| Trillion Labs Tri-21B | 21B | Trillion Labs AI Model License Agreement (commercial terms not verified) | 2025 | not verified | not verified | not verified |
| Motif Technologies Motif-2-12.7B | 12.7B | not verified | 2025-11-05 | not verified | not verified | not verified |

- EXAONE 4.0 32B: licence name, 32.0B parameters, 131,072-token context, tool-use example with `--tool-call-parser hermes`, link to 20 quantized models ([EXAONE-4.0-32B model card](https://huggingface.co/LGAI-EXAONE/EXAONE-4.0-32B)).
- EXAONE licence 1.2 - NC, Section 2.1(a) allows use "solely for research and educational purposes". Section 3.1 says the licensee "is expressly prohibited from using the Model, Derivatives, or Output for any commercial purposes" ([EXAONE 4.0 LICENSE file](https://huggingface.co/LGAI-EXAONE/EXAONE-4.0-32B/blob/main/LICENSE)).
- EXAONE 3.5: licence 1.1 - NC, sizes 2.4B/7.8B/32B, 32K context, official AWQ and GGUF builds ([EXAONE-3.5-7.8B-Instruct model card](https://huggingface.co/LGAI-EXAONE/EXAONE-3.5-7.8B-Instruct)).
- K-EXAONE: 236B MoE, about 23B active, 256K context, licence requires a separate agreement for commercial distribution ([K-EXAONE technical report, arXiv 2601.01739](https://arxiv.org/html/2601.01739v1)).
- EXAONE 4.5 is described as LG's first open-weight vision-language model, built on EXAONE 4.0 32B ([EXAONE 4.5 report, arXiv 2604.08644](https://arxiv.org/html/2604.08644v1)). Search snippet only, page not opened.
- HyperCLOVA X SEED Think 14B: 14.74B parameters, 32K context, custom licence, tool calling through `tool_list` ([HyperCLOVAX-SEED-Think-14B model card](https://huggingface.co/naver-hyperclovax/HyperCLOVAX-SEED-Think-14B)).
- NAVER states the SEED models can be used commercially at no cost, under its own licence agreement ([NAVER CLOVA blog, 2025-04-23](https://clova.ai/en/tech-blog/sowing-the-seeds-in-the-ai-ecosystem-introducing-hyperclova-x-seed-a-commercial-open-source-ai)). Search snippet only. Read the licence text before relying on this.
- Kanana 1.5 8B: Apache-2.0, 32K native context, 22 quantized variants, released 2025-05-23 ([kanana-1.5-8b-instruct-2505 model card](https://huggingface.co/kakaocorp/kanana-1.5-8b-instruct-2505)).
- Kanana-2 30B-A3B: Kanana License, 30B total and 3B active, 32,768 context, tool-calling parsers ([kanana-2-30b-a3b-instruct model card](https://huggingface.co/kakaocorp/kanana-2-30b-a3b-instruct)). Announcement dates from [Korea Times 2025-12-19](https://www.koreatimes.co.kr/amp/business/tech-science/20251219/kakao-open-sources-kanana-2-model-optimized-for-agentic-ai) and [Korea Times 2026-01-20](https://www.koreatimes.co.kr/amp/business/tech-science/20260120/kakao-updates-kanana-2-releases-4-open-source-models).
- A secondary commentary describes the Kanana licence as open weights with a field-of-use restriction ([braindetox.kr](https://braindetox.kr/en/posts/kakao_kanana2_open_models_2026.html)). Secondary source, not checked against the licence text.
- A.X 4.0: 72B, built on Qwen2.5, 131,072 context (Light: 7B, 16,384), released 2025-07-03, licence tag "qwen", about 33% fewer tokens than GPT-4o for the same Korean input (self-reported) ([skt/A.X-4.0 model card](https://huggingface.co/skt/A.X-4.0)).
- Mi:dm 2.0: Base 11.5B and Mini 2.3B, MIT, released 2025-07-04, 12 quantized versions, vLLM tool parser ([Midm-2.0-Base-Instruct model card](https://huggingface.co/K-intelligence/Midm-2.0-Base-Instruct)).
- Solar Open 100B: 102.6B total, 12B active, 128K context, minimum hardware 4x NVIDIA A100 80GB ([Solar-Open-100B model card](https://huggingface.co/upstage/Solar-Open-100B)).
- Tri-21B is published under the Trillion Labs AI Model License Agreement ([Tri-21B model card](https://huggingface.co/trillionlabs/Tri-21B)). Search snippet only.
- Motif 12.7B was released on Hugging Face on 2025-11-05 ([Asia Economy](https://www.asiae.co.kr/en/article/2025110517042820433)). Search snippet only.

### Inferences
- For a product or any commercial pipeline, EXAONE 3.5/4.0 are excluded by licence even though they are the strongest Korean-specialised models at 32B.
- The cards say "quantized models for llama.cpp" without naming the publisher. Community GGUF builds can carry a wrong or missing chat template, so each one needs a short tool-call and JSON test under `llama-server --jinja` before use.
- Tool calling is documented on the cards only for vLLM parsers. Behaviour under llama.cpp's template-based tool calling is undocumented for Mi:dm 2.0, HyperCLOVA X SEED and Solar Open, which use their own formats.

### Gaps
- Not researched in this run, so no data: Bllossom, KULLM3, 42dot LLM, EEVE-Korean, SKT A.X 3.1, A.X K1, Upstage smaller open Solar releases. All except A.X are 2023-2024 fine-tunes of older base models. I found no 2025-2026 benchmark that includes them.
- Licence texts not opened: HyperCLOVA X SEED, Kanana License, Upstage Solar License, Trillion Labs licence, A.X "qwen" tag, Motif.
- I could not confirm which GGUF repos are vendor-official, apart from EXAONE 3.5.

## Key question 2: General multilingual open-weights models at 4B-32B versus Korean-specialised models of similar size

### Takeaway
On Korean knowledge tests the best general models (Qwen3 14B/32B) match Korean-specialised models of the same size. Korean-specialised models lead clearly only on Korean culture and Korea-specific sets, and on Korean chat-quality scores. Gemma 3 27B is noticeably weaker than Qwen3-32B and EXAONE 4.0 32B on Korean knowledge.

### Cited Findings
KMMLU-Redux and KMMLU-Pro, same harness for all models. The paper is authored by LG AI Research, the EXAONE vendor, so EXAONE rows are self-reported ([From KMMLU-Redux to KMMLU-Pro, arXiv 2507.08924](https://arxiv.org/html/2507.08924v2)):

| Model | KMMLU-Redux | KMMLU-Pro |
|---|---|---|
| Aya Expanse 32B | 33.05 | 31.26 |
| Gemma 3 12B IT | 46.70 | 45.82 |
| Phi-4 (14B) | 49.75 | 45.32 |
| Mistral Small 3.1 (24B) | 52.92 | 49.49 |
| Gemma 3 27B IT | 54.04 | 51.03 |
| Qwen3-14B | 57.25 | 53.02 |
| Qwen3-30B-A3B | 58.41 | 52.33 |
| Qwen3-32B | 64.98 | 58.86 |
| EXAONE 4.0 32B | 64.79 | 60.01 |
| Qwen3-14B (thinking) | 65.71 | 60.18 |
| Qwen3-32B (thinking) | 68.77 | 61.14 |
| EXAONE 4.0 32B (thinking) | 72.71 | 67.67 |

- KMMLU-Redux is 2,587 questions from Korean National Technical Qualification exams. KMMLU-Pro is 2,822 questions from 14 professional licensure exams ([arXiv 2507.08924](https://arxiv.org/html/2507.08924v2)).
- KoBALT (700 linguist-written questions on Korean syntax, semantics, pragmatics, morphology, phonology; independent, Seoul National University): Gemma-3-27b 0.35, Mistral-Small-24B 0.32, Qwen2.5-32B 0.30, Aya-expanse-32b 0.25, Gemma-2-9b 0.21, Qwen2.5-7B 0.19, Llama-3.1-8B 0.17 ([KoBALT, arXiv 2505.16125](https://arxiv.org/html/2505.16125v1)). No Korean-specialised model is in this table.
- EXAONE 4.0 32B scores 25.4 (reasoning) and 28.1 (non-reasoning) on KoBALT in LG's own K-EXAONE report ([arXiv 2601.01739](https://arxiv.org/html/2601.01739v1)). Self-reported, different harness from the KoBALT paper.
- A.X 4.0 Light (7B) versus peers, self-reported by SKT: KMMLU 64.15 versus Qwen3-8B 63.53, EXAONE-3.5-7.8B 53.76, Kanana-1.5-8B 48.28. CLIcK 68.05 versus 62.71, 64.30, 61.30. KoBALT 30.29 versus 26.57, 21.71, 23.14. Ko-IFEval 72.99 versus 73.39, 65.01, 69.96 ([skt/A.X-4.0 model card](https://huggingface.co/skt/A.X-4.0)).
- Mi:dm 2.0 Base (11.5B) versus peers, self-reported by KT: KMMLU 57.3 versus Qwen3-14B 55.4 and EXAONE-3.5-7.8B 52.6. HAERAE 81.5 versus 68.4 and 72.9. K-Refer 89.6 versus 72.4 and 71.6. Ko-IFEval 82 versus 83.6 and 69.1. Comprehension average 76.1 versus Qwen3-14B 76.8 ([Midm-2.0-Base-Instruct model card](https://huggingface.co/K-intelligence/Midm-2.0-Base-Instruct)).
- HyperCLOVA X SEED Think 14B versus Qwen3-14B, self-reported by NAVER, non-thinking: CLIcK 0.7208 versus 0.6707, HAERAE 0.8506 versus 0.6975, KoBEST 0.8570 versus 0.8174, KMMLU 0.5428 versus 0.5864, KorMedMCQA 0.6411 versus 0.6979. Thinking mode: KoBALT 0.4500 versus 0.3840, CSAT-ko-2025 0.7516 versus 0.7710 ([HyperCLOVAX-SEED-Think-14B model card](https://huggingface.co/naver-hyperclovax/HyperCLOVAX-SEED-Think-14B)).
- Kanana-2 30B-A3B instruct versus Qwen3-30B-A3B-Instruct-2507, self-reported by Kakao: KMMLU 67.32 versus 67.56, HAERAE-Bench v1.0 75.57 versus 53.41, KoMT-Bench 8.24 versus 8.49 ([kanana-2-30b-a3b-instruct model card](https://huggingface.co/kakaocorp/kanana-2-30b-a3b-instruct)).
- EXAONE 3.5 7.8B versus general 7-9B models, self-reported by LG: KoMT-Bench 7.96 versus Gemma 2 9B 7.10, Qwen 2.5 7B 5.19, Llama 3.1 8B 4.85. LogicKor 9.08 versus 8.05, 6.38, 5.99 ([EXAONE-3.5-7.8B-Instruct model card](https://huggingface.co/LGAI-EXAONE/EXAONE-3.5-7.8B-Instruct)). These two are generation-quality scores given by a judge model.
- Vendor numbers for the same baseline disagree: Qwen3-8B KMMLU is 63.53 on the SKT card and 0.5543 on the NAVER card. Qwen3-14B KMMLU is 55.4 on the KT card, 0.5864 on the NAVER non-thinking table and 0.4930 on the NAVER reasoning table ([SKT card](https://huggingface.co/skt/A.X-4.0), [NAVER card](https://huggingface.co/naver-hyperclovax/HyperCLOVAX-SEED-Think-14B), [KT card](https://huggingface.co/K-intelligence/Midm-2.0-Base-Instruct)).

### Inferences
- The 8-point spread in the Qwen3-8B KMMLU baseline across vendor cards is larger than most of the gaps the vendors claim. Cross-card comparisons are not reliable. Only same-table comparisons are.
- The consistent pattern across four vendors is: Korean culture sets (HAE-RAE, K-Refer, CLIcK) favour the Korean model by 5 to 20 points, general knowledge (KMMLU) is a tie with Qwen3, and maths and English favour Qwen3.
- Information extraction from a given document depends on reading and instruction following, not on Korean cultural recall. The benchmarks where Korean models lead are the ones least related to extraction.

### Gaps
- No Korean benchmark numbers found for Gemma 4, Qwen3.5 or Qwen3.6. Search returned only English and general-index comparisons ([Artificial Analysis comparison page](https://artificialanalysis.ai/ko/models/comparisons/gemma-4-31b-vs-qwen3-5-27b)).
- No Korean numbers found for Llama 4 at local sizes, DeepSeek distilled models, or Phi-4 beyond the KMMLU row above.
- No independent benchmark puts Mi:dm 2.0, Kanana 1.5/2, A.X 4.0 Light and HyperCLOVA X SEED in one table with Qwen3 and Gemma 3.

## Key question 3: Korean benchmarks, what they measure, and head-to-head tables with frontier API models and Korean models

### Takeaway
Independent Korean benchmarks that include both groups put frontier API models on top. Korean-specialised models rank above general open models of the same size but below the frontier API tier.

### Cited Findings
What each benchmark measures:
- KMMLU: Korean multiple-choice knowledge across 45 professional categories, written in Korean rather than translated. HAE-RAE Bench and CLIcK: Korean cultural knowledge. KoBEST: five reasoning tasks (BoolQ, COPA, WiC, HellaSwag, SentiNeg) built with Korean linguists. KLUE: described as no longer commonly used for LLM research. KorNAT: alignment with Korean social values from a survey of 6,174 Koreans. LogicKor: Korean MT-Bench-style generation benchmark with a grammar category, described as saturated ([Navigating Korean LLM Research #2, Guijin Son, 2024-10-23](https://huggingface.co/blog/amphora/navigating-ko-llm-research-2)).
- Open Ko-LLM Leaderboard: version 1 (Ko-H5) used translated ARC, HellaSwag, MMLU, TruthfulQA plus Ko-CommonGen v2, with private test sets. Known problems: developers overfit to it despite the private sets, and the queue was backlogged with 874 pending evaluations ([same post](https://huggingface.co/blog/amphora/navigating-ko-llm-research-2)). The leaderboard's own successor paper says score gains stopped reflecting real-world gains and that only one of the five tasks was built for Korean ([Open Ko-LLM Leaderboard2, arXiv 2410.12445](https://arxiv.org/pdf/2410.12445)).
- KoBALT: 700 expert-written ten-choice questions over 24 Korean linguistic phenomena, built to have low overlap with common corpora ([arXiv 2505.16125](https://arxiv.org/html/2505.16125v1)).
- Horangi (W&B) Leaderboard 4 measures language understanding, applied reasoning and alignment, with a separate board for models under 30B ([W&B report](https://wandb.ai/justintenuto/kn-jp-translations/reports/Horangi-W-B-Korean-LLM-Leaderboard-4--VmlldzoxNTIzNDgxOQ)). Search snippet only. Scores could not be opened.
- KoNET uses Korean GED exams and the 2024 CSAT (수능) as images. GPT-4o and Claude 3.5 Sonnet average above 80% and are the strongest. Korean-focused models such as EXAONE-3.0-7.8B beat global models of similar size but stay behind the commercial API models ([NAVER CLOVA blog on KoNET, 2025-09-26](https://clova.ai/en/tech-blog/konet-ai-takes-on-the-challenge-of-college-entrance-exams)).

Head-to-head 1, KMMLU-Redux / KMMLU-Pro (LG AI Research harness, 2025) ([arXiv 2507.08924](https://arxiv.org/html/2507.08924v2)):

| Model | Redux | Pro | Licences passed (of 14) |
|---|---|---|---|
| o1 | 81.14 | 78.09 | 10 |
| Claude 3.7 Sonnet (thinking) | 79.36 | 77.70 | 12 |
| o3 | 79.92 | 73.60 | 9 |
| Claude 3.7 Sonnet | 76.88 | 74.52 | 10 |
| GPT-4.1 (2025-04-14) | 75.86 | 72.99 | 10 |
| DeepSeek R1 (671B) | 78.51 | 71.33 | 7 |
| EXAONE 4.0 32B (thinking) | 72.71 | 67.67 | 6 |
| GPT-4.1 mini | 67.03 | 62.18 | 4 |
| EXAONE 4.0 32B | 64.79 | 60.01 | 3 |
| Qwen3-32B | 64.98 | 58.86 | 3 |
| Gemma 3 27B IT | 54.04 | 51.03 | 2 |

Head-to-head 2, KoBALT (independent, SNU, 2025) ([arXiv 2505.16125](https://arxiv.org/html/2505.16125v1)):

| Model | Overall | Syntax | Semantics | Pragmatics | Morphology | Phonology |
|---|---|---|---|---|---|---|
| Claude 3.7 Sonnet | 0.61 | 0.66 | 0.66 | 0.64 | 0.36 | 0.31 |
| Claude 3.5 Sonnet | 0.52 | 0.52 | 0.65 | 0.51 | 0.36 | 0.24 |
| DeepSeek-V3 | 0.43-0.47 | 0.41-0.49 | 0.56-0.57 | 0.42 | 0.24-0.26 | 0.23-0.29 |
| GPT-4o | 0.44 | 0.45 | 0.55 | 0.40 | 0.17 | 0.26 |
| Qwen2.5-72B | 0.37 | 0.33 | 0.51 | 0.37 | 0.24 | 0.18 |
| Gemma-3-27b | 0.35 | 0.30 | 0.53 | 0.27 | 0.24 | 0.11 |

Head-to-head 3, A.X 4.0 72B (self-reported by SKT, 2025) ([skt/A.X-4.0 model card](https://huggingface.co/skt/A.X-4.0)):

| Benchmark | A.X 4.0 | GPT-4o | Qwen3-235B (no reasoning) | Qwen2.5-72B |
|---|---|---|---|---|
| KMMLU | 78.32 | 72.51 | 73.64 | 66.44 |
| KMMLU-Pro | 72.43 | 66.97 | 64.4 | 56.27 |
| KMMLU-Redux | 74.18 | 69.08 | 71.17 | 58.76 |
| CLIcK | 83.51 | 80.22 | 74.55 | 72.59 |
| KoBALT | 47.30 | 44.00 | 41.57 | 37.00 |
| Ko-MT-Bench | 86.69 | 88.44 | 88.00 | 82.69 |
| Ko-IFEval | 77.96 | 75.38 | 77.53 | 77.07 |
| FunctionChatBench | 85.96 | 95.70 | 82.43 | 88.30 |

- SKT's GPT-4o KoBALT figure (44.00) matches the independent KoBALT paper (0.44), and its Qwen2.5-72B figure (37.00) matches too (0.37). This is a partial independent check of the baseline columns, not of the A.X column ([SKT card](https://huggingface.co/skt/A.X-4.0), [KoBALT paper](https://arxiv.org/html/2505.16125v1)).
- The original KMMLU paper (2024) had GPT-4 at 59.95 and HyperCLOVA X at 53.40 ([KMMLU, arXiv 2402.11548](https://arxiv.org/html/2402.11548v2)). Search snippet only.
- Large open models versus Korean ones, self-reported by LG, reasoning mode: KMMLU-Pro K-EXAONE 67.3, EXAONE 4.0 67.7, gpt-oss-120b 62.4, Qwen3-235B-Thinking-2507 71.6, DeepSeek-V3.2 72.1. KoBALT 61.8, 25.4, 54.3, 56.1, 62.7. CLIcK 83.9, 78.8, 74.6, 81.3, 86.3 ([arXiv 2601.01739](https://arxiv.org/html/2601.01739v1)).
- Solar Open 102B versus gpt-oss-120b (high), self-reported by Upstage: KMMLU 73.0 versus 72.7, KMMLU-Pro 64.0 versus 62.6, CLIcK 78.9 versus 77.2, HAE-RAE v1.1 73.3 versus 70.8, KoBALT 44.3 versus 52.6, Ko-IFEval 87.5 versus 93.2 ([Solar-Open-100B model card](https://huggingface.co/upstage/Solar-Open-100B)).

### Inferences
- On the only fully independent linguistic-competence test (KoBALT), the two best models are Claude versions. This contradicts "frontier models are weak at Korean" directly, for reading and linguistic analysis.
- All frontier models are still weak on Korean morphology and phonology (0.17-0.36). Those skills matter for grammar teaching, not for extracting entities and relations from documents.
- Even the vendors' own tables show a 236B Korean flagship (K-EXAONE) and a 102B Korean flagship (Solar Open) only level with, or behind, general open models such as DeepSeek-V3.2 and gpt-oss-120b on several Korean sets.

### Gaps
- Horangi Leaderboard 4 scores: horangi.ai did not resolve and the W&B report is rendered client-side. Not verified.
- The third-party aggregator BenchLM lists A.X, Solar and K-EXAONE scores without methodology or sources, and its averages do not match its own columns. I did not use it ([BenchLM Korean leaderboard](https://benchlm.ai/leaderboards/korean-benchmarks)).
- No Gemini rows were found in any opened Korean table. No CLIcK, HAE-RAE, KorNAT or K-MMBench primary tables were opened. Ko-H5 and KoMT-Bench details beyond the above were not opened.
- No independent 2026 table with GPT-5-class or Claude 4-class models on KMMLU, CLIcK or KoBALT was found.

## Key question 4: Korean understanding versus Korean generation quality, and translationese

### Takeaway
I found no study showing that awkward Korean writing by a model implies worse Korean reading or judging. The available evidence points the other way: models with the strongest English judging ability judge Korean best, regardless of Korean-specific ability.

### Cited Findings
- KUDGE regression, controlling for model size: Korean capability coefficient 0.05 (not significant) for pointwise and 0.02 (not significant) for pairwise judging. RewardBench (English judging) coefficient 1.01 and 0.26, both p<0.05 ([KUDGE, arXiv 2409.11239](https://arxiv.org/html/2409.11239v2)).
- The KUDGE abstract states that English evaluation capabilities significantly influence language-specific evaluation capabilities, often more than proficiency in the language itself ([arXiv 2409.11239](https://arxiv.org/abs/2409.11239v2)).
- Generation-side benchmarks are a separate family: KoMT-Bench and LogicKor score written answers with a judge model, and Korean-specialised models lead there at small sizes (EXAONE 3.5 7.8B KoMT-Bench 7.96 versus Qwen 2.5 7B 5.19) ([EXAONE-3.5 model card](https://huggingface.co/LGAI-EXAONE/EXAONE-3.5-7.8B-Instruct)). Self-reported.
- Multilingual LLM output shows English-influenced vocabulary and grammar. Measured for French and Chinese only. A targeted alignment method improved naturalness without lowering general benchmark scores ([Do LLMs Have an English Accent?, ACL 2025, arXiv 2410.15956](https://arxiv.org/abs/2410.15956)).
- A 2026 study examines translationese in multilingual LLM generations in five languages, with human annotation for German and Spanish. The abstract does not name Korean ([arXiv 2608.17399, COLM 2026](https://arxiv.org/abs/2608.17399)). Abstract only.
- KoBALT accuracy correlates with human preference judgments from 95 annotators, Pearson r up to 0.638 ([KoBALT, arXiv 2505.16125](https://arxiv.org/html/2505.16125v1)). Search snippet for the r value.

### Inferences
- The "English accent" paper changed naturalness without changing benchmark performance. That suggests writing naturalness and task competence can vary independently, at least for French and Chinese. Whether this holds for Korean is untested.
- The gap between Korean models and general models is largest on judge-scored writing benchmarks and smallest on reading and knowledge tests. A team that sees a general model write stiff Korean is observing the generation axis, which is not the axis extraction depends on.
- The KoBALT correlation with human preference says linguistic competence and perceived quality are related across models (r about 0.64), so the two axes are not fully independent either.

### Gaps
- No Korean-specific translationese (번역투) study of LLM output was found. No study measuring honorific-register errors against comprehension scores was found.
- No paper directly tests "poor Korean generation implies poor Korean reading or judging".

## Key question 5: Korean information extraction and Korean LLM-as-judge reliability

### Takeaway
Evidence is thin. The one Korean structured-extraction benchmark found (FinNewsBench) ranks a frontier API model first, general open models next, and the Korean-specialised model sixth of eight. For judging, KUDGE shows that no model, frontier or Korean, reliably catches small factual corruptions in Korean answers.

### Cited Findings
FinNewsBench: 310 Korean financial news articles, five extraction aspects (companies, people, themes, keywords, sentiment of the central company), scored 0-1 by GPT-5-mini as judge ([FinNewsBench, 12Digit AI Research](https://davidkim205.github.io/finnewsbench.html)):

| Model | Overall | Company | People | Theme | Keyword | Sentiment |
|---|---|---|---|---|---|---|
| GPT-5.2 | 0.904 | 0.975 | 0.965 | 0.855 | 0.874 | 0.850 |
| gpt-oss-20b | 0.836 | 0.961 | 0.930 | 0.700 | 0.794 | 0.794 |
| GPT-5-mini | 0.826 | 0.968 | 0.925 | 0.773 | 0.788 | 0.677 |
| Qwen3-14B | 0.825 | 0.893 | 0.953 | 0.696 | 0.745 | 0.839 |
| Aya Expanse 32B | 0.817 | 0.924 | 0.902 | 0.728 | 0.730 | 0.801 |
| HyperCLOVA X SEED Think 32B | 0.797 | 0.950 | 0.910 | 0.681 | 0.638 | 0.808 |
| Qwen3-8B | 0.784 | 0.888 | 0.817 | 0.728 | 0.726 | 0.764 |
| Gemma 3 27B IT | 0.781 | 0.981 | 0.907 | 0.545 | 0.672 | 0.802 |

- FinNewsBench weaknesses stated on its page: the articles are AI-generated, gold labels were proposed by LLMs and reweighted by GPT-5.2 before expert checking, the judge is from the same model family as the top scorer, and no judge-to-human agreement was measured ([FinNewsBench](https://davidkim205.github.io/finnewsbench.html)).
- Gemma 3 27B had the best company-entity score (0.981) but left out the theme field in 67 of 310 articles (22%) ([FinNewsBench](https://davidkim205.github.io/finnewsbench.html)).
- KUDGE judge accuracy against Korean human annotators (pointwise accuracy / Pearson / pairwise accuracy): GPT-4o 61.26 / 0.62 / 87.76. Claude 3.5 Sonnet 56.46 / 0.59 / 89.11. Llama-3.1-405B 58.88 / 0.57 / 87.42. Mistral-Large 58.44 / 0.60 / 87.93. HyperCLOVA X 51.84 / 0.55 / 85.10. Qwen2-72B 50.58 / 0.62 / 86.06. EXAONE-3-7.8B 34.58 / 0.39 / 81.86. Llama-3.1-8B 29.96 / 0.24 / 82.05. Qwen2-7B 24.03 / 0.20 / 73.05. Random baselines 30.86 and 50 ([KUDGE, arXiv 2409.11239](https://arxiv.org/html/2409.11239v2)).
- Human annotators on KUDGE agreed exactly 52.2% of the time and within one point 83.85% of the time (the paper gives two slightly inconsistent sets of figures) ([arXiv 2409.11239](https://arxiv.org/html/2409.11239v2)).
- Factual corruption test, 54 Korean responses with injected errors: GPT-4o and Claude 3.5 Sonnet each flagged 9 of 54 (16.7%) in pointwise feedback. Word-level corruptions: 1 of 34 and 0 of 34. Paragraph-level: 4 of 7 and 6 of 7. In pairwise form (corrupted versus original) accuracy was 66.67% and 68.52%, and the judges gave fabricated reasons in 13 and 16 cases ([arXiv 2409.11239](https://arxiv.org/html/2409.11239v2)).
- Majority voting over several judges above 70B improved only marginally and stayed below GPT-4o alone ([arXiv 2409.11239](https://arxiv.org/html/2409.11239v2)).
- Small 8B reward models reached 88-90% pairwise accuracy on KUDGE, above the best LLM judge, but fell below random (9.6-26.8%) on the hard challenge subset ([arXiv 2409.11239](https://arxiv.org/html/2409.11239v2)).
- Supervised baselines for Korean extraction: KLUE-RoBERTa-large gets entity F1 85.00 on KLUE-NER and micro F1 71.13 on KLUE-RE (30 relation classes) ([KLUE benchmark repository](https://github.com/KLUE-benchmark/KLUE)).
- A 2023 Korean study built NER, relation and event extraction data with a generative LLM in zero-shot mode and reported relation extraction 25.47% above KLUE-RoBERTa-large on its own comparison ([KoreaScience JAKO202334555965636](https://koreascience.kr/article/JAKO202334555965636.view)). Search snippet only, setup not verified.

### Inferences
- Named-entity extraction from Korean text is close to saturated for every model tested above 8B (0.89-0.98 on companies and people). The models separate on open-ended fields and on leaving fields out, so schema compliance and omission rate matter more than "Korean ability" when choosing an extractor.
- For judging extraction output, the KUDGE result that matters most is the word-level miss rate: a swapped entity or number inside otherwise fluent Korean was missed about 97-100% of the time in holistic scoring. Asking a judge "is this extraction good?" will not catch wrong entities. Checking each extracted item against its source sentence is a different, narrower task that KUDGE did not test.
- Pairwise comparison (85-89% for strong judges) is much more reliable than absolute scoring (51-61%). Model size matters more than Korean specialisation: 7-8B judges are near random on pointwise scoring.
- KUDGE used 2024 models. Current frontier and current 27-32B open models may do better, but no newer Korean meta-evaluation was found to show it.

### Gaps
- No benchmark of Korean NER or relation extraction with current LLMs (zero-shot or few-shot) against KLUE-NER/KLUE-RE was found. No Korean evaluation of JSON-schema-constrained output or key-value extraction was found.
- No Korean meta-evaluation of LLM judges on extraction output specifically (triple or entity correctness) was found.
- No evidence was found on mixed Korean-English (code-switched) documents for either extraction or judging.

## Key question 6: Smaller Korean-trained encoders and embedding models usable as verifiers or components

### Takeaway
Fine-tuned Korean encoders remain strong and cheap for fixed-label tasks (KLUE-RoBERTa-large: NLI 89.17, STS Pearson 93.35). For retrieval, Korean fine-tunes of BGE-M3 and Arctic beat their multilingual bases by about 0.5 to 1.6 NDCG@10 points, a small gain.

### Cited Findings
KLUE baselines ([KLUE benchmark repository](https://github.com/KLUE-benchmark/KLUE)):

| Model | NLI acc | STS Pearson | NER entity F1 | RE micro F1 | MRC EM |
|---|---|---|---|---|---|
| mBERT-base | 73.20 | 84.66 | 76.50 | 57.88 | 44.66 |
| XLM-R-large | 85.93 | 92.97 | 82.27 | 58.39 | 35.99 |
| KoELECTRA-base | 85.63 | 92.46 | 86.11 | 62.85 | 59.82 |
| KLUE-BERT-base | 81.63 | 90.85 | 83.97 | 66.44 | 62.32 |
| KLUE-RoBERTa-base | 84.83 | 92.50 | 84.60 | 67.65 | 68.67 |
| KLUE-RoBERTa-large | 89.17 | 93.35 | 85.00 | 71.13 | 75.58 |

- The KLUE repository content is licensed CC BY-SA 4.0 ([KLUE repository](https://github.com/KLUE-benchmark/KLUE)).
- KoELECTRA-Base-v3: KorNLI accuracy 82.24, KorSTS Spearman 85.53, Naver NER F1 88.11, KorQuAD dev 84.83 EM / 93.45 F1. Small-v3: KorNLI 78.60, KorSTS 80.79. Repository licence Apache-2.0 ([KoELECTRA repository](https://github.com/monologg/KoELECTRA)).
- mDeBERTa-v3-base-xnli-multilingual-nli-2mil7: MIT, 0.3B parameters, fine-tuned on 27 languages including Korean through machine-translated NLI data. The card reports no Korean test accuracy (XNLI has no Korean split). English 0.871, Chinese 0.803 ([model card](https://huggingface.co/MoritzLaurer/mDeBERTa-v3-base-xnli-multilingual-nli-2mil7)).
- KURE-v1: MIT, 0.6B, 8192 max tokens, 1024 dimensions, fine-tuned from BAAI/bge-m3. Self-reported average over 8 Korean retrieval sets, Recall@1: KURE-v1 0.5264, dragonkue/BGE-m3-ko 0.5236, BAAI/bge-m3 0.5178, Snowflake arctic-embed-l-v2.0 0.5125, KoE5 0.5016, multilingual-e5-large 0.5005, OpenAI text-embedding-3-large 0.4488, ko-sroberta-multitask 0.3379 ([KURE-v1 model card](https://huggingface.co/nlpai-lab/KURE-v1)).
- dragonkue/snowflake-arctic-embed-l-v2.0-ko: Apache-2.0, 0.6B, 1024 dimensions, 8192 configured but trained with at most 1300 tokens. Self-reported average NDCG@10 over 7 Korean sets: 0.7404, versus BGE-m3-ko 0.7300, KURE-v1 0.7277, BAAI/bge-m3 0.7242, Snowflake arctic-embed-l-v2.0 0.7241, KoE5 0.7114, Qwen3-Embedding-0.6B 0.6762, text-embedding-3-large 0.6622. On long documents (MLDR) it scores 0.4459 and ranks below several models ([model card](https://huggingface.co/dragonkue/snowflake-arctic-embed-l-v2.0-ko)).

### Inferences
- KURE's card and the Arctic-ko card each rank their own model first with different metrics and dataset subsets. The safe reading is that BGE-M3, its Korean fine-tunes and Arctic v2.0 are within about 1.5 points of each other on Korean retrieval.
- A fine-tuned KLUE-RoBERTa-large NLI model (89.17 on KLUE-NLI) is a candidate verifier for "does the source sentence support this extracted claim", but KLUE-NLI is single-sentence Korean. Its behaviour on long passages and on mixed Korean-English text is untested here.
- mDeBERTa-xnli covers both Korean and English in one model, which suits mixed text, but its Korean training data is machine-translated and it has no published Korean score.

### Gaps
- Not researched: KcELECTRA, KoBigBird, KR-ELECTRA, parameter counts and licences of the KLUE-RoBERTa checkpoints, any published KLUE-NLI or KorNLI fine-tuned checkpoint with a model card score, Korean cross-encoder rerankers.
- BGE-M3 and KoE5 licences and specs were not opened directly.
- No evaluation of any NLI model as a verifier of LLM extraction output in Korean was found.

## Key question 7: Practical use on an Apple Silicon Mac that already runs a 27B model at Q4 through llama.cpp

### Takeaway
No measured speed numbers for these models on Apple Silicon were found, and no study of quantization loss on Korean specifically. Sizing below is inference from parameter counts.

### Cited Findings
- MLX 4-bit builds exist for EXAONE 4.0.1 32B (mlx-community) and EXAONE 4.0 32B (lmstudio-community), a 4-bit MLX build exists for Kanana-2 3B, and a Q8 MLX build for Mi:dm 2.0 Base. None of the cards surfaced in search gave throughput numbers ([mlx-community/EXAONE-4.0.1-32B-MLX-Q4](https://huggingface.co/mlx-community/EXAONE-4.0.1-32B-MLX-Q4), [mlx-community/kanana-2-3b-instruct-4bit](https://huggingface.co/mlx-community/kanana-2-3b-instruct-4bit)). Search snippets only.
- Solar Open 100B lists a minimum of 4x NVIDIA A100 80GB ([Solar-Open-100B model card](https://huggingface.co/upstage/Solar-Open-100B)).
- A 2026 paper evaluates 13 llama.cpp quantization settings on Llama-3.1-8B-Instruct against FP16 and says existing guidance is mostly anecdote and perplexity ([arXiv 2601.14277](https://arxiv.org/html/2601.14277v1)). Search snippet only. No Korean tasks confirmed.
- One model card reports Korean Wikipedia perplexity 5.79 at Q4_K_M, 6.49 at Q2_K and 9.69 at IQ1_M for a 35B MoE model ([FINAL-Bench/POCKET-KR-GGUF](https://huggingface.co/FINAL-Bench/POCKET-KR-GGUF)). Self-reported, perplexity only, search snippet only.
- KUDGE ran Llama-3.1-405B at FP8 and it still scored second among judges (73.15 average) ([arXiv 2409.11239](https://arxiv.org/html/2409.11239v2)).

### Inferences
- A machine that runs a dense 27B model at Q4 should run these at similar or better speed: Mi:dm 2.0 Base (11.5B), HyperCLOVA X SEED Think 14B, Qwen3-14B, Kanana 1.5 8B, A.X 4.0 Light (7B). Dense 32B models (EXAONE 4.0 32B, Qwen3-32B) need roughly 20% more memory and time per token than 27B. Kanana-2 30B-A3B and Qwen3-30B-A3B need memory like a 30B model but compute per token like a 3B model, so they should be the fastest of the large options. A.X 4.0 72B, Solar Open 102B and K-EXAONE 236B are out of range.
- Thinking modes raise Korean scores considerably (EXAONE 4.0 32B KMMLU-Redux 64.79 to 72.71) but multiply output tokens, which matters for batch extraction speed.
- llama.cpp can constrain output to a JSON schema by grammar independently of the model's own tool-call format. This was not verified against documentation in this run.

### Gaps
- No tokens-per-second measurements for any candidate on Apple Silicon.
- No measured Korean accuracy difference between Q4 and Q8 or FP16 for any candidate. A local test on the team's own Korean evaluation set is the only way to know.
- Chat-template correctness of community GGUF builds under `llama-server --jinja` was not checked for any Korean model.
