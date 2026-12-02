# 추출기 측정

모델이나 추출 방법을 바꿀 때마다 같은 구간으로 같은 항목을 재고, 결과를 한 파일에 쌓는다.

## 한 번에 재기

로컬 모델 하나를 재는 명령이다. `llama-server`를 띄우고, 세 단계를 재고, 서버를 내린다.

```bash
uv run python eval/experiments/measure.py --model-file ~/llm/models/Qwen3.5-27B-Q4_K_M.gguf --label qwen3.5-27b --round 3 --note "바꾼 점 한 줄"
```

쌓인 기록을 표로 본다. 같은 조건의 예전 기록까지 보려면 `--all`을 붙인다.

```bash
uv run python eval/experiments/history.py
```

## 재는 항목

| 단계 | 스크립트 | 모델에 주는 것 | 재는 것 |
| --- | --- | --- | --- |
| 엔티티 | `entity_step.py` | 구간 본문 | 엔티티 표기와 종류 |
| 관계(정답 엔티티) | `relation_step.py --entities gold` | 구간 본문과 정답 표의 엔티티 목록 | 관계 단계만의 성능 |
| 관계(직접 찾은 엔티티) | `relation_step.py --entities own` | 구간 본문과 그 모델이 엔티티 단계에서 낸 목록 | 두 단계를 이은 성능 |

단계마다 전체, 한국어 구간, 영어 구간으로 나눠 정밀도(P), 재현율(R), F1을 낸다. 한 회차 구간의 앞 절반이 한국어, 뒤 절반이 영어다.

| 지표 | 맞았다고 세는 조건 |
| --- | --- |
| 엔티티 `main` | 표기가 정답과 같다. 대소문자, 띄어쓰기 수, 백틱은 무시한다. |
| 엔티티 `loose` | 한쪽 표기가 다른 쪽을 포함해도 인정한다. 경계만 틀린 경우를 가른다. |
| 엔티티 종류 일치 | 표기가 맞은 엔티티 중 종류까지 맞은 수 |
| 관계 `pair` | 양 끝 엔티티가 같다. 이름과 방향은 보지 않는다. |
| 관계 `name` | 양 끝과 관계 이름이 같다. |
| 관계 `main` | 양 끝, 이름, 방향이 모두 같다. |
| 관계 사실성 일치 | `main`으로 맞은 줄 중 단정/부정/조건/계획/전언까지 맞은 수 |
| 관계 `confused` | 양 끝은 같은데 이름이 다른 줄. `정답 이름 > 모델 이름`별로 센다. 목록에서 합칠 짝을 찾는 데 쓴다. |
| `truncated` | 같은 관계를 되풀이하다 응답 한도에 걸린 구간. 끊기기 전에 끝난 줄만 채점한다. |

## 기록 파일

`eval/results/history.jsonl`에 채점할 때마다 한 줄이 붙는다. 지우거나 고치지 않는다.

| 칸 | 뜻 |
| --- | --- |
| `time`, `commit` | 잰 시각과 그때의 commit. 끝의 `+`는 commit하지 않은 변경이 있었다는 뜻이다. |
| `step`, `label`, `round` | 단계, 모델 이름, 시험 판정 회차 |
| `prompt` | 지시문의 해시. 지시문이나 관계 목록을 바꾸면 값이 바뀐다. `38개`는 관계 38개 지시문으로 뽑은 예전 결과다. |
| `reference` | 정답 표와 합친 관계 규칙의 해시. 값이 다른 줄끼리는 점수를 비교하지 않는다. |
| `seconds`, `truncated`, `note` | 걸린 시간, 응답이 끊긴 구간, 바꾼 점 한 줄 |
| `scores` | 구간 묶음별 개수와 P, R, F1 |

모델이 낸 원본은 `entity_step/`과 `relation_step/`에 모델별 JSON으로 남는다. 채택하지 않은 방법(관계 38개 지시문, gliner-relex, LLM과 GLiNER 결과 합치기)의 원본은 지웠고 점수만 기록 파일에 남아 있다. `--score-only`를 붙이면 모델을 다시 부르지 않고 저장된 원본을 다시 채점한다. 채점 규칙이나 정답 표를 바꿨을 때 쓴다.

## 정답 표

정답은 `eval/gold/pilotN/`의 `entities_first.csv`와 `relations_first.csv`다. 3회 표는 Gemini가 초안을 쓰고 사람이 훑어본 것으로, 줄 단위로 검증하지 않았다. 그래서 점수는 "정답과 맞는 비율"이 아니라 "이 표와 겹치는 비율"이다. 같은 `reference` 값 안에서 모델이나 방법 사이의 차이를 보는 데 쓴다.

관계 이름을 합치면 `relation_step.py`의 `MERGED`에 적는다. 예전 정답 표와 예전 출력에 남은 옛 이름은 채점할 때 새 이름으로 바꿔 읽는다.

## 대형 모델

Claude 같은 원격 모델은 `llama-server`로 부를 수 없다. `export_inputs.py`가 로컬 모델이 받는 것과 같은 지시문과 구간을 파일 하나로 내보낸다.

```bash
uv run python eval/experiments/export_inputs.py --round 3 --step relations-gold --out /tmp/inputs
```

그 파일을 모델에 주고 받은 답을 `entity_step/pilotN-이름.json`, `relation_step/pilotN-이름-gold.json`과 같은 모양으로 저장한 뒤 `--score-only`로 채점한다. 구간 본문이 밖으로 나가므로 공개 문서로 만든 구간에만 쓴다.

## 측정 대상

`entity_step.py`와 `relation_step.py`는 패키지의 typed 파이프라인(`src/ontology_extraction/typed.py`)이 쓰는 지시문과 함수를 그대로 부른다. 그래서 여기서 잰 값이 `ontology-extract extract --pipeline typed`의 단계별 성능이다. 기록의 `prompt` 값은 `TypedConfig.fingerprint()`다.

`relation_step.py`와 `measure.py`의 `--passes`는 관계를 고르는 횟수다. 기본값 2는 관계가 있는 엔티티 쌍만 먼저 고르고 쌍마다 이름을 따로 고른다. 결과 파일과 기록의 이름에 `-2pass`가 붙는다. 1은 한 번에 고른다.

모델을 옆에서 돌려 비교하는 절차와 기본값을 바꾸는 기준은 `GUIDE.md`에 있다.

## 그 밖의 스크립트

| 스크립트 | 하는 일 | 기록에 남는 이름 |
| --- | --- | --- |
| `entity_step.py --score-only --trim` | 저장된 엔티티 표기 끝의 조사와 어미를 Kiwi로 떼고 다시 채점한다. | `이름+kiwi` |
| `gliner_entities.py` | GLiNER(`urchade/gliner_multi-v2.1`)로 엔티티를 찾고 Kiwi로 다듬는다. 임계값을 여러 개 줄 수 있다. | `gliner-multi-t임계값`, `gliner-multi-t임계값+kiwi` |
| `shadow.py` | 같은 문서를 추출한 두 결과를 정답 표 없이 비교하고 `eval/results/shadow.jsonl`에 남긴다. | |

Kiwi와 GLiNER는 선택 의존성이다. 실행할 때 붙인다. 모델은 처음 실행할 때 내려받는다.

```bash
uv run --extra kiwi --extra gliner python eval/experiments/gliner_entities.py --round 3
uv run --extra kiwi python eval/experiments/entity_step.py --round 3 --label gemma-4-31b --score-only --trim
```


`gliner_entities.py`는 원본만 저장한다. 채점과 기록은 `entity_step.py`에 `--score-only`를 붙여서 한다.
