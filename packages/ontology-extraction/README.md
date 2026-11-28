# ontology-extraction

PRD, 위키, 회의록처럼 텍스트로만 있는 도메인 지식을 로컬 `llama-server`로 읽어 온톨로지(JSON, Turtle)로 바꾼다.

## 용어

| 용어 | 코드 이름 | 뜻 |
| --- | --- | --- |
| 원문 문서 | `SourceDocument` | 입력 파일 하나. `doc_id`는 입력 루트 기준 상대 경로다. |
| 청크 | `Chunk` | 한 번에 추출하는 범위. `max_chars` 이하 문서는 통째로 한 청크다. 더 긴 문서는 마크다운 제목 단위로 자르고 `max_chars`를 넘지 않게 묶는다. |
| 단계 응답 | `EntityList`, `EntityReviewList`, `RelationshipList`, `VerdictList` | 추출 단계마다 모델이 돌려주는 JSON. 모델에 주는 JSON Schema도 이 클래스에서 만든다. |
| 청크 추출 결과 | `DomainOntology` | 청크 하나의 단계 결과를 합친 엔티티, 관계, 경고. 캐시에 저장하는 단위다. |
| 엔티티 | `Entity` | 도메인 개념(클래스 수준). 예: `Order`, `Customer`, `환불요청`. 개별 인스턴스(주문 #123)는 뽑지 않는다. `label`은 원문에 쓰인 표기이고 병합 뒤 `aliases`에 들어간다. |
| 속성 | `Property` | 엔티티의 속성 이름과 자료형(`string`, `integer`, `decimal`, `boolean`, `date`, `datetime`). |
| 관계 | `Relationship` | `source -predicate-> target` 한 줄. predicate는 동사구다(`hasRefund`, `issuedTo`). |
| 엔티티 분류 | `EntityKind` | 엔티티 검토 단계의 판정. `concept`만 남기고 `instance`, `artifact`, `attribute`, `meta`는 버린다. |
| 관계 판정 | `support` | 관계 확인 단계의 판정. `stated`는 원문 문장이 직접 말한 관계, `implied`는 원문에서 따라 나오는 관계, `unchecked`는 판정을 받지 못한 관계다. `unsupported` 판정을 받은 관계는 버린다. |
| 검증 | `checks` | 엔티티와 관계마다 코드로 돌린 검증의 이름과 결과. |
| 판정 | `decision` | `accepted`는 모든 검증을 통과한 항목이고 `review`는 남겨 두었지만 검증 하나 이상이 실패한 항목이다. |
| 근거 | `Evidence` | 추출 항목이 나온 문서, 청크 번호, 원문 인용. `verified`가 참이면 `quote`는 원문에 있는 구절 그대로다. |
| 병합 | `merge()` | 청크별 결과를 이름 기준으로 합친다. 다른 표기는 `aliases`로 남긴다. 자기 자신을 가리키는 관계는 버린다. |
| 이름 통합 | `merge_same_concepts()` | 병합 뒤에 이름이 다른 같은 개념을 찾아 하나로 합친다(`Proposal`과 `MemoryProposal`). |
| 병합 온톨로지 | `MergedOntology` | 최종 산출물. `ontology.json`으로 저장한다. |
| 끊긴 관계 | dangling | 관계의 source나 target이 엔티티 목록에 없는 경우. `--dangling create`면 `inferred: true` 엔티티를 만들고 `drop`이면 버린다. |
| 캐시 | `ChunkCache` | 청크 원문, 함께 보낸 문서 전체, 모델 이름, 프롬프트 버전, 스키마, 단계 설정이 같으면 이전 결과를 다시 쓴다. 중단된 배치를 이어서 돌릴 수 있다. 일부 단계가 실패한 청크는 저장하지 않는다. |

## 파이프라인

```text
파일 읽기 → 청크 분할(대부분 문서 통째) → 청크마다 다섯 단계 호출(JSON Schema 강제, 검증 실패 시 재시도)
→ 인용을 원문에서 찾기 → 병합 → 이름 통합 → ontology.json / ontology.ttl / report.json
```

청크마다 모델을 여러 번 부른다. 모든 요청은 시스템 프롬프트와 문서까지 앞부분이 같아서 llama-server가 앞부분 계산을 다시 하지 않는다(`cache_prompt`). 시간은 거의 다 응답 토큰을 만드는 데 든다.

1. 엔티티: 인용, 이름, 원문 표기(`label`), 정의, 속성. 관계는 묻지 않는다.
2. 누락 보완: 1단계 목록을 보여 주고 빠진 엔티티만 받는다. `--glean N`번까지 반복하고, 새 엔티티가 없으면 멈춘다. 한 번에 최대 10개만 받는다.
   - 이어서 모델 호출 없이 언급 횟수를 센다. 엔티티의 이름이나 원문 표기가 문서에 `--min-mentions`번(기본 3번) 미만으로 나오면 버린다. 표기가 문서에 한 번도 없으면 모델이 지어낸 표기다. 여러 단어 표기는 문서에 한 번이라도 나오면 마지막 단어의 횟수도 센다(`기억 페이지`를 한 번 쓰고 그 뒤로 `페이지`라고 쓰는 경우). 짧은 문서는 기준을 낮춘다(4000자 미만 1번, 8000자 미만 2번). 앞 문서에서 이미 뽑은 엔티티는 한 번만 나와도 남긴다.
3. 엔티티 검토: 엔티티마다 도메인에서 하는 역할을 한 줄로 쓰게 한 뒤 분류를 받아 도메인 개념(`concept`)만 남긴다. 파일 경로, 속성 값, 문서 작성에 관한 것(논의 참여자, 결정 번호)을 여기서 버린다. 버린 엔티티는 `warnings`에 분류와 함께 남는다.
4. 관계: source 엔티티를 `--relation-batch`개씩 나눠 묻는다. `source`와 `target`은 엔티티 이름의 `enum`이라서 목록에 없는 이름은 문법상 나올 수 없다. 요청마다 `maxItems` 상한이 있어서 엔티티 하나가 응답을 다 채우지 못한다.
   - `--relations sentence`는 다른 방식이다. 두 엔티티가 한 문장(또는 표의 한 줄)에 함께 나오는 쌍만 코드로 찾고, 그 문장들을 보여 주며 관계를 묻는다. 고른 문장이 그대로 인용이 된다. 평가 세트에서 방향을 뒤집는 오류는 없어졌지만 정밀도는 오르지 않았고 찾는 관계는 줄어서 기본으로 두지 않았다.
5. 관계 확인: 엔티티 정의와 함께 관계와 인용을 번호로 보여 주고 `stated`, `implied`, `unsupported` 중 하나를 받는다. `unsupported`는 버리고 나머지는 판정을 `support`에 저장한다. `--strict`면 `implied`도 버린다.

6. 근거 재확인: 인용이 관계 양 끝의 표기를 모두 담지 못한 관계마다, 두 표기를 모두 담은 문장을 코드로 찾는다. 모델에게는 문서 없이 그 문장들만 보여 주고 이 관계를 말하는 문장을 고르게 한다. 고르면 그 문장이 새 인용이 된다.

마지막으로 모든 항목에 검증 결과(`checks`)와 판정(`decision`)을 붙인다. 아래 "판정" 절에 기준이 있다.

같은 개념이 문서마다 다른 이름으로 나오지 않게 두 가지를 한다.

- 추출할 때: 앞 청크와 앞 문서에서 뽑은 엔티티의 이름, 원문 표기, 정의를 1단계 요청에 함께 준다. 모델은 같은 개념이면 그 이름을 다시 쓴다.
- 병합한 뒤(이름 통합): 표기가 같은 쌍과, 한쪽 표기가 다른 쪽 표기로 시작하거나 끝나는 쌍(`제안`과 `추론 제안`)을 후보로 삼는다. 후보마다 두 엔티티의 정의와 인용을 보여 주고 `same`, `broader`, `narrower`, `different` 중 하나를 받아 `same`만 합친다. 근거가 더 많은 쪽 이름을 남기고 다른 이름은 `aliases`로 옮긴다. 잘못 합치면 개념 하나를 잃기 때문에 판정을 엄격하게 둔다. 표기가 전혀 겹치지 않는 중복은 남는다.

`max_chars`보다 긴 문서는 제목 단위로 나눈다. 문서가 `context_chars` 이하면 요청마다 문서 전체를 앞에 두고 그 절만 추출하라고 지시한다. 그보다 길면 절만 보낸다. 시작할 때 llama-server의 컨텍스트 크기(`/props`의 `n_ctx`)를 읽어서, 요청이 그 안에 들어가도록 두 값을 낮춘다.

`llama-server`는 OpenAI 호환 `/v1/chat/completions`의 `response_format: {"type": "json_schema"}`를 받아 문법(GBNF)으로 바꾸고, 모델이 그 스키마 밖의 토큰을 내지 못하게 한다. 그래서 OpenAI SDK의 `beta.chat.completions.parse` 없이 표준 라이브러리 HTTP로 호출한다.

## 판정

추출한 모델이 자기 결과를 다시 읽어도 틀린 것을 잘 가려내지 못한다(평가 세트에서 같은 모델, 다른 계열 모델, 세 모델 다수결 모두 통과시킨 관계의 정확도가 거르기 전과 같았다). 그래서 승인 여부는 모델 점수가 아니라 코드로 돌리는 검증으로 정한다. 검증을 모두 통과한 항목만 `accepted`이고 나머지는 `review`다.

| 대상 | 검증 | 통과 조건 |
| --- | --- | --- |
| 엔티티 | `quote_found` | 인용을 원문에서 찾았다. |
| 엔티티 | `quote_names_entity` | 찾은 인용이 엔티티의 이름이나 표기를 담고 있다. |
| 엔티티 | `mentioned_enough` | 문서가 이름이나 표기를 `--min-mentions`번 이상 쓴다(짧은 문서는 기준이 낮다). |
| 관계 | `quote_found` | 인용을 원문에서 찾았다. |
| 관계 | `names_both_ends` | 찾은 인용 하나가 양 끝의 이름이나 표기를 모두, 줄이지 않은 형태로 담고 있다. |
| 관계 | `stated` | 관계 확인 단계가 `stated`로 판정했다. |

`accepted`만 쓰려면 `ontology-extract export out/ontology.json --accepted-only`를 쓴다. 승인된 관계와, 승인된 엔티티 또는 그 관계의 양 끝인 엔티티만 남는다. 이 출력에서는 모델이 쓴 `description`을 뺀다. 검증되지 않은 글이기 때문이다. 엔티티의 원문 인용은 남는다. `--keep-descriptions`를 주면 그대로 둔다. `review` 항목은 인용과 함께 `ontology.json`에 그대로 있으므로 사람이 원문과 대조해 확정할 수 있다.

엔티티의 `accepted`는 "문서에 이 개념이 이 표기로 있다"는 뜻이다. `description`은 모델이 쓴 문장이고 어떤 검증도 받지 않는다.

이 기준은 평가 세트에서 정답 파일을 보지 않은 검토자가 "원문에 비춰 사실인가"를 판정한 결과로 골랐고, 기준을 고를 때 쓰지 않은 문서 둘로 다시 확인했다. 수치는 "측정 결과"에 있다.

그 밖의 장치.

- 인용: 모델이 낸 인용을 청크 원문에서 찾는다. 공백, 문장 부호, 마크다운 기호는 무시한다. 찾으면 원문 구절 그대로 `quote`에 저장하고 `verified: true`로 표시한다. 모델이 인용의 앞이나 뒤를 바꿔 쓴 경우에는, 인용의 60% 이상이 원문에 끊김 없이 있을 때 그 구절만 저장한다. 못 찾으면 `verified: false`다. `--unverified drop`이면 그런 항목을 버린다.
- 버린 항목: 언급 횟수나 검토로 버린 엔티티, 확인에서 버린 관계, 합친 이름은 모두 `ontology.json`의 `warnings`에 이유와 함께 남는다.
- 잘린 응답: 응답이 `--max-tokens`에서 잘리면 완성된 항목까지만 쓰고 경고를 남긴다. 완성된 항목이 하나도 없을 때만 실패로 기록한다.
- 일부 실패: 엔티티 단계가 실패하면 그 청크는 실패다. 그 뒤 단계가 실패하면 앞 단계 결과는 남기고 `report.json`의 `failures`에 실패한 단계와 `partial: true`를 적는다.
- 서버 오류: 연결 오류와 HTTP 5xx는 두 번 더 시도한다.

## CLI

```bash
# 서버 확인
ontology-extract health --base-url http://127.0.0.1:8080/v1

# 추출
ontology-extract extract docs/prd docs/meetings --glob "**/*.md" --out out/ --format json ttl

# 이미 만든 ontology.json을 Turtle로만 다시 내보내기
ontology-extract export out/ontology.json --out out/ontology.ttl --namespace https://example.org/onto#

# 승인된 항목만 JSON으로 내보내기
ontology-extract export out/ontology.json --accepted-only --format json --out out/accepted.json
```

`extract` 주요 옵션

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--base-url` | `$LLAMA_BASE_URL` 또는 `http://127.0.0.1:8080/v1` | llama-server 주소 |
| `--model` | `local` | 요청에 넣는 모델 이름. llama-server는 모델 하나만 띄우면 이 값을 무시한다. |
| `--api-key-env` | `LLAMA_API_KEY` | `llama-server --api-key`를 쓸 때 키를 읽을 환경 변수 이름 |
| `--max-chars` | `30000` | 이 길이 이하 문서는 통째로 추출한다. 더 길면 청크 최대 글자 수다. |
| `--context-chars` | `80000` | 나눈 문서가 이 길이 이하면 요청마다 문서 전체를 함께 보낸다. |
| `--glean` | `2` | 누락 보완 단계 최대 반복 횟수. `0`이면 건너뛴다. |
| `--min-mentions` | `3` | 문서에 이보다 적게 나오는 엔티티를 버린다. `0`이면 모두 남긴다. |
| `--no-review` | 꺼짐 | 엔티티 검토 단계를 건너뛰고 뽑은 엔티티를 모두 남긴다. |
| `--relations` | `document` | 관계를 문서 전체에서 뽑을지(`document`), 한 문장에 함께 나오는 엔티티 쌍마다 물을지(`sentence`) |
| `--relation-batch` | `8` | 관계 요청 하나에서 묻는 source 엔티티 수 |
| `--relation-glean` | `0` | 놓친 관계를 한 번 더 묻는 횟수. 재현율이 조금 오르고 정밀도가 더 많이 내린다. |
| `--no-verify` | 꺼짐 | 관계 확인 단계를 건너뛴다. 관계의 `support`는 모두 `unchecked`가 된다. |
| `--no-evidence-search` | 꺼짐 | 근거 재확인 단계를 건너뛴다. |
| `--strict` | 꺼짐 | 관계 확인에서 `implied` 판정을 받은 관계도 버린다. |
| `--no-name-merge` | 꺼짐 | 이름 통합을 건너뛴다. |
| `--unverified` | `keep` | 인용을 원문에서 찾지 못한 항목을 남길지(`keep`) 버릴지(`drop`) |
| `--max-tokens` | `4096` | 요청 하나의 응답 토큰 상한. 넘으면 완성된 항목까지만 쓴다. |
| `--retries` | `2` | JSON 검증 실패 시 재시도 횟수 |
| `--concurrency` | `1` | 동시 요청 수. `llama-server --parallel N`과 맞춘다. |
| `--thinking` | 꺼짐 | Qwen3 계열 thinking 모드를 켠다. 끄면 `chat_template_kwargs.enable_thinking=false`를 보낸다. |
| `--dangling` | `create` | 끊긴 관계 처리 방식 |
| `--endpoint-check` | `off` | 인용에 양 끝 엔티티 표기가 없는 관계를 경고하거나(`warn`) 버린다(`drop`). 관계 확인 단계가 같은 일을 더 정확히 해서 기본은 꺼 둔다. |
| `--namespace` | `https://example.org/onto#` | Turtle IRI 접두어 |
| `--no-cache` | 꺼짐 | 캐시를 쓰지 않는다. |
| `--verbose` | 꺼짐 | 청크의 단계가 끝날 때마다 진행 상황을 출력한다. |

종료 코드: 모든 단계 성공 `0`, 일부 청크나 단계 실패 `1`(결과 파일은 저장), 서버 연결 실패, 입력 없음, 컨텍스트 크기 부족 `2`.

## 출력

- `out/ontology.json`: `MergedOntology` (엔티티, 관계와 `support`, 항목별 `checks`와 `decision`, 근거, 경고)
- `out/ontology.ttl`: 엔티티는 `owl:Class`, 속성은 `owl:DatatypeProperty`(`rdfs:domain`은 해당 클래스), 관계 predicate는 `owl:ObjectProperty`와 `schema:domainIncludes`/`schema:rangeIncludes`
- `out/report.json`: 승인된 엔티티와 관계 수, 청크 수, 실패 목록(단계 포함), 캐시 적중 수, 모델, 프롬프트 버전, 걸린 시간, 모델 호출 수, 토큰 수
- `out/cache/`: 청크별 원본 응답

## Python API

```python
from ontology_extraction import LlamaServerClient, ExtractionConfig, load_documents, run_pipeline, to_turtle

client = LlamaServerClient(base_url="http://127.0.0.1:8080/v1")
docs = load_documents(["docs/prd"], pattern="**/*.md")
report = run_pipeline(docs, client, ExtractionConfig())
print(report.ontology.model_dump_json(indent=2))
print(to_turtle(report.ontology, "https://example.org/onto#"))
```

## llama-server 실행 예

```bash
llama-server -m $HOME/llm/models/Qwen3.5-27B-Q4_K_M.gguf -c 65536 -fa on --parallel 1 --port 8080 --jinja
```

`-c`는 `--parallel` 슬롯끼리 나눠 쓴다. 추출기는 시작할 때 슬롯 하나의 컨텍스트 크기를 읽고, 응답 토큰과 프롬프트 몫 4000 토큰을 뺀 나머지에 문서가 들어가게 청크 크기를 낮춘다(토큰 하나를 1.5자로 잡는다. 한국어 실측은 약 2.2자다). `-c 65536`이면 문서 약 86,000자까지 한 요청에 들어간다. 9B(`Qwen3.5-9B-Q4_K_M.gguf`)는 약 3배 빠르지만 긴 문서에서 관계를 거의 찾지 못해 권하지 않는다.

## 평가

```bash
ontology-extract eval eval/gold --label 이름 --out 결과.json
```

```bash
# 사실성 판정이 있는 문서를 다시 추출해 "승인된 것 중 틀린 것"을 센다
ontology-extract audit eval/facts
```

`eval/gold/*.json`은 문서 하나(`document`)나 함께 추출할 문서 묶음(`documents`)의 정답이다. 엔티티는 별칭과 필수 여부를, 관계는 양 끝, 방향, 근거 문장을 적는다. 작성 절차와 판단 기준은 `eval/GUIDELINES.md`에 있다. 채점 규칙은 `evaluation.py` 첫머리에 있다. temperature 0이면 실행마다 결과가 같으므로 `--runs` 기본값은 1이다. `--out` 파일에는 점수와 함께 추출한 온톨로지도 들어간다.

`eval/facts/*.json`은 종류가 다른 자료다. 무엇을 찾아야 하는지가 아니라, 한 번 추출된 모든 엔티티와 관계가 원문에 비춰 사실인지를 검토자가 적은 판정이다. `audit`은 문서를 다시 추출해서 `accepted` 항목과 `review` 항목 각각의 오류 수를 출력한다. 추출 결과가 달라져 판정이 없는 항목은 `unjudged`로 따로 센다. 추출기를 고친 뒤 `unjudged`가 많으면 판정을 다시 받아야 한다.

### 측정 결과

Qwen3.5-27B Q4_K_M, 기본 옵션, 2026-11-28 측정. 실행은 문서마다 한 번이다.

| 정답 파일 | 글자 수 | 엔티티 P / R | 관계 P / R | 인용 일치 | 시간 |
| --- | --- | --- | --- | --- | --- |
| coupon-meeting (합성) | 1.0k | 1.00 / 1.00 | 0.92 / 1.00 | 1.00 | 176초 |
| refund-prd (합성) | 0.4k | 1.00 / 0.86 | 1.00 / 0.83 | 1.00 | 74초 |
| memory-dreaming-spec | 9.8k | 0.76 / 0.91 | 0.56 / 0.62 | 1.00 | 557초 |
| dream-schedule-time | 25.9k | 0.93 / 0.92 | 0.78 / 0.73 | 1.00 | 450초 |
| vg-review-accept | 28.8k | 0.92 / 0.83 | 0.71 / 0.53 | 1.00 | 490초 |
| dreaming-corpus (위 세 문서를 함께) | 64.5k | 0.74 / 0.84 | 0.66 / 0.56 | 1.00 | 1618초 |

자동 승인된 항목의 오류율. 정답 파일을 보지 않은 검토자가 추출된 모든 엔티티와 관계를 원문과 대조해 판정했다. 관계는 원문이 그 방향으로 말하거나 문맥상 분명하면 맞음, 다른 엔티티 이야기거나 방향이 반대거나 근거가 없으면 틀림이다.

| 문서 | 항목 | 전체 중 틀림 | 자동 승인 | 승인 중 틀림 | 검토 대기 중 틀림 |
| --- | --- | --- | --- | --- | --- |
| 기준을 고른 문서 3개 | 관계 127개 | 15.0% | 34개 (27%) | 1개 (2.9%) | 19.4% |
| 기준을 고른 문서 3개 | 엔티티 64개 | 14.1% | 33개 (52%) | 1개 (3.0%) | 25.8% |
| 처음 보는 문서 5개 | 관계 221개 | 10.9% | 63개 (29%) | 4개 (6.3%) | 12.7% |
| 처음 보는 문서 5개 | 엔티티 148개 | 8.8% | 96개 (65%) | 8개 (8.3%) | 9.6% |

- 관계: 처음 보는 문서에서 승인분의 오류율은 검토 대기분의 절반쯤이다. 기준을 고른 문서에서 본 2.9%는 처음 보는 문서에서 재현되지 않았다. 먼저 본 2개에서는 22개 중 0개였고 나중에 본 3개에서는 41개 중 4개였다. 승인된 관계도 16개에 하나꼴로 틀린다고 보고 써야 한다.
- 엔티티: 승인된 엔티티 129개(여덟 문서) 가운데 개념 자체가 없거나 중복인 것은 0개다. 틀린 9개는 모두 "개념은 있지만 `description`이 원문과 다르다"였다. `accepted`는 개념이 문서에 있다는 것까지만 말해 주고, `description`은 검증되지 않은 글이다.
- 승인 범위는 관계의 27~29%다. 나머지는 버리지 않고 인용과 함께 검토 대기로 남는다.
- 처음 보는 문서는 `docs/specs`의 git-tag-release, cross-encoder-rerank, install-without-index, facts-extractor-auto, v1-session-recapture다. 모두 한 프로젝트의 한국어 spec이다. 검토자는 사람이 아니라 에이전트다.

읽을 때 알아 둘 점.

- 재현율은 모델 출력을 보기 전에 정한 필수 항목만 센다. 정밀도는 독립 검토자가 "모델 출력 검토 후 추가"한 선택 항목까지 정답으로 센다(`eval/GUIDELINES.md` 순서 3). 검토자의 기준은 "원문 문장 하나가 그 방향으로 말한다"이고, 네 차례에 걸쳐 정답에 없던 관계 307개 중 35개를 받아들였다.
- 검토자가 관계를 기각한 사유는 "문장이 말하지 않는다"와 "문장이 비슷한 다른 엔티티 이야기를 한다"가 가장 많다(마지막 판정에서 48건 중 18건, 15건). 방향이 뒤집힌 경우는 드물다. 비슷한 개념이 여럿일 때(`스케줄`, `시각 실행`, `정기 실행`) 모델이 문장을 엉뚱한 쪽에 붙인다.
- 한 번 실행한 값이다. temperature 0이라 같은 프롬프트와 같은 문서는 같은 결과를 낸다. 하지만 프롬프트를 한 줄만 바꿔도 문서 하나의 엔티티 재현율이 0.1~0.2씩 움직였다. 표의 차이 0.1은 의미 있는 차이로 보지 않는다.
- 묶음의 엔티티 정밀도가 낮은 것은 중복 때문이다. 표기가 겹치지 않는 중복(`ChildSession`과 `JudgmentCommand`)은 이름 통합이 합치지 못한다.
- 정답 세트는 에이전트가 썼고 사람이 검토하지 않았다. 실제 문서 셋은 모두 한 프로젝트의 spec이다.

시도했지만 기본값에 넣지 않은 것.

| 시도 | 결과 |
| --- | --- |
| 절 단위로 나눠 추출 (`--max-chars 8000`) | 엔티티 정밀도 0.72 → 0.32, 시간 5배 |
| 놓친 관계를 한 번 더 묻기 (`--relation-glean 1`) | 관계 재현율 +0.05, 정밀도 -0.14 |
| 한 문장에 함께 나오는 쌍마다 묻기 (`--relations sentence`) | 관계 0.74 / 0.62. 문서 전체 방식은 같은 정답에서 0.81 / 0.66 |
| `implied` 관계 버리기 (`--strict`) | 정밀도 +0.05, 재현율 -0.15 |
| 추출한 모델에게 인용 문장만 주고 다시 확인시키기 | 통과분의 정확도 0.79, 거르기 전 0.76. 맞는 관계의 69%를 떨어뜨림 |
| 다른 계열 모델(14B)이나 더 작은 모델(8B)로 확인, 세 모델 다수결 | 통과분의 정확도 0.73~0.77, 거르기 전 0.76 |
| 모델에게 엔티티 정의를 문서와 대조시키기 | 틀린 정의 10개 중 2개를 잡고 맞는 정의 10개를 틀렸다고 함 |
| 승인 조건 완화 (`stated`만, 또는 양 끝 엔티티가 승인된 관계 포함) | 승인 범위 42~72%, 승인 중 틀림 4.4~10.9% |
| 엔티티마다 표기를 담은 원문 문장 중 "정의"를 모델이 고르게 하기 | 고른 67개 중 실제로 정의인 것은 10개, 54개는 언급일 뿐 |
| 모델에게 전체 목록에서 중복 엔티티를 고르게 하기 | 141초를 쓰고 하나도 못 찾음 |
| 판단 단계에 thinking 모드 켜기 | 한 묶음에 268초, 6000 토큰을 쓰고 답을 못 끝냄 |
| 원문 표기를 "가장 자주 쓰는 형태"로 받기 | 한 문서는 오르고 두 문서는 내림 |
