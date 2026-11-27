# ontology-extraction

PRD, 위키, 회의록처럼 텍스트로만 있는 도메인 지식을 로컬 `llama-server`로 읽어 온톨로지(JSON, Turtle)로 바꾼다.

## 용어

| 용어 | 코드 이름 | 뜻 |
| --- | --- | --- |
| 원문 문서 | `SourceDocument` | 입력 파일 하나. `doc_id`는 입력 루트 기준 상대 경로다. |
| 청크 | `Chunk` | 한 번에 추출하는 범위. `max_chars` 이하 문서는 통째로 한 청크다. 더 긴 문서는 마크다운 제목 단위로 자르고 `max_chars`를 넘지 않게 묶는다. |
| 단계 응답 | `EntityList`, `RelationshipList` | 추출 단계마다 모델이 돌려주는 JSON. 모델에 주는 JSON Schema도 이 클래스에서 만든다. |
| 청크 추출 결과 | `DomainOntology` | 청크 하나의 세 단계 결과를 합친 엔티티와 관계. 캐시에 저장하는 단위다. |
| 엔티티 | `Entity` | 도메인 개념(클래스 수준). 예: `Order`, `Customer`, `환불요청`. 개별 인스턴스(주문 #123)는 뽑지 않는다. `label`은 원문에 쓰인 표기이고 병합 뒤 `aliases`에 들어간다. |
| 속성 | `Property` | 엔티티의 속성 이름과 자료형(`string`, `integer`, `decimal`, `boolean`, `date`, `datetime`). |
| 관계 | `Relationship` | `source -predicate-> target` 한 줄. predicate는 동사구다(`hasRefund`, `issuedTo`). |
| 근거 | `Evidence` | 추출 항목이 나온 문서, 청크 번호, 원문 인용. `verified`는 공백, 문장 부호, 마크다운 기호를 빼고 비교해 인용이 청크 원문에 있는지 검사한 결과다. |
| 병합 | `merge()` | 청크별 결과를 이름 기준으로 합친다. 다른 표기는 `aliases`로 남긴다. 자기 자신을 가리키는 관계는 버리고, 인용에 양 끝 이름이 없는 관계는 경고한다(`--endpoint-check drop`이면 버린다). |
| 병합 온톨로지 | `MergedOntology` | 최종 산출물. `ontology.json`으로 저장한다. |
| 끊긴 관계 | dangling | 관계의 source나 target이 엔티티 목록에 없는 경우. `--dangling create`면 `inferred: true` 엔티티를 만들고 `drop`이면 버린다. |
| 캐시 | `ChunkCache` | 청크 원문, 함께 보낸 문서 전체, 모델 이름, 프롬프트 버전, 스키마, 누락 보완 횟수가 같으면 이전 결과를 다시 쓴다. 중단된 배치를 이어서 돌릴 수 있다. |

## 파이프라인

```text
파일 읽기 → 청크 분할(대부분 문서 통째) → 청크마다 세 단계 호출(JSON Schema 강제, 검증 실패 시 재시도)
→ 근거 인용 검사 → 병합 → ontology.json / ontology.ttl / report.json
```

청크마다 모델을 세 번 부른다. 세 요청은 시스템 프롬프트와 문서까지 앞부분이 같아서 llama-server가 앞부분 계산을 다시 하지 않는다(`cache_prompt`).

1. 엔티티: 인용, 이름, 원문 표기(`label`), 정의, 속성. 관계는 묻지 않는다.
2. 누락 보완: 1단계 목록을 보여 주고 빠진 엔티티만 받는다. `--glean N`번 반복하고, 새 엔티티가 없으면 멈춘다. `--glean 0`이면 건너뛴다.
3. 관계: `source`와 `target`을 1·2단계 이름의 `enum`으로 제한한 스키마로 받는다. 목록에 없는 이름은 문법상 나올 수 없다.

`max_chars`보다 긴 문서는 제목 단위로 나눈다. 문서가 `context_chars` 이하면 요청마다 문서 전체를 앞에 두고 그 절만 추출하라고 지시한다. 그보다 길면 절만 보낸다.

`llama-server`는 OpenAI 호환 `/v1/chat/completions`의 `response_format: {"type": "json_schema"}`를 받아 문법(GBNF)으로 바꾸고, 모델이 그 스키마 밖의 토큰을 내지 못하게 한다. 그래서 OpenAI SDK의 `beta.chat.completions.parse` 없이 표준 라이브러리 HTTP로 호출한다.

## CLI

```bash
# 서버 확인
ontology-extract health --base-url http://127.0.0.1:8080/v1

# 추출
ontology-extract extract docs/prd docs/meetings --glob "**/*.md" --out out/ --format json ttl

# 이미 만든 ontology.json을 Turtle로만 다시 내보내기
ontology-extract export out/ontology.json --out out/ontology.ttl --namespace https://example.org/onto#
```

`extract` 주요 옵션

| 옵션 | 기본값 | 설명 |
| --- | --- | --- |
| `--base-url` | `$LLAMA_BASE_URL` 또는 `http://127.0.0.1:8080/v1` | llama-server 주소 |
| `--model` | `local` | 요청에 넣는 모델 이름. llama-server는 모델 하나만 띄우면 이 값을 무시한다. |
| `--api-key-env` | `LLAMA_API_KEY` | `llama-server --api-key`를 쓸 때 키를 읽을 환경 변수 이름 |
| `--max-chars` | `30000` | 이 길이 이하 문서는 통째로 추출한다. 더 길면 청크 최대 글자 수다. |
| `--context-chars` | `80000` | 나눈 문서가 이 길이 이하면 요청마다 문서 전체를 함께 보낸다. |
| `--glean` | `1` | 누락 보완 단계 반복 횟수 |
| `--max-tokens` | `4096` | 요청 하나의 응답 토큰 상한. 넘으면 그 청크는 실패로 기록한다. |
| `--retries` | `2` | JSON 검증 실패 시 재시도 횟수 |
| `--concurrency` | `1` | 동시 요청 수. `llama-server --parallel N`과 맞춘다. |
| `--thinking` | 꺼짐 | Qwen3 계열 thinking 모드를 켠다. 끄면 `chat_template_kwargs.enable_thinking=false`를 보낸다. |
| `--dangling` | `create` | 끊긴 관계 처리 방식 |
| `--endpoint-check` | `warn` | 인용에 양 끝 엔티티 이름이 없는 관계를 경고만 할지(`warn`) 버릴지(`drop`) |
| `--namespace` | `https://example.org/onto#` | Turtle IRI 접두어 |
| `--no-cache` | 꺼짐 | 캐시를 쓰지 않는다. |

종료 코드: 모든 청크 성공 `0`, 일부 청크 실패 `1`(결과 파일은 저장), 서버 연결 실패나 입력 없음 `2`.

## 출력

- `out/ontology.json`: `MergedOntology` (엔티티, 관계, 근거, 경고)
- `out/ontology.ttl`: 엔티티는 `owl:Class`, 속성은 `owl:DatatypeProperty`(`rdfs:domain`은 해당 클래스), 관계 predicate는 `owl:ObjectProperty`와 `schema:domainIncludes`/`schema:rangeIncludes`
- `out/report.json`: 청크 수, 실패 목록, 캐시 적중 수, 모델, 프롬프트 버전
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

`-c`는 `--parallel` 슬롯끼리 나눠 쓴다. 한국어는 토큰 하나가 약 2자라서 `--context-chars 80000`이면 문서만 약 40k 토큰이다. 프롬프트와 응답 4096 토큰을 더하면 슬롯 하나에 약 48k 토큰이 필요하다. 9B(`Qwen3.5-9B-Q4_K_M.gguf`)는 약 3배 빠르지만 평가 세트에서 정밀도와 재현율이 낮다.

## 평가

```bash
ontology-extract eval eval/gold --label 이름 --out 결과.json
```

`eval/gold/*.json`은 문서 하나(`document`)나 함께 추출할 문서 묶음(`documents`)의 정답이다. 엔티티는 별칭과 필수 여부를, 관계는 양 끝, 방향, 근거 문장을 적는다. 작성 절차와 판단 기준은 `eval/GUIDELINES.md`에 있다. 채점 규칙은 `evaluation.py` 첫머리에 있다. temperature 0이면 실행마다 결과가 같으므로 `--runs` 기본값은 1이다. `--out` 파일에는 점수와 함께 추출한 온톨로지도 들어간다.
