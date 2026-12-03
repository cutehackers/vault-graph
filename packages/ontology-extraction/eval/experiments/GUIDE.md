# 모델별 shadow 측정과 파이프라인 튜닝 가이드

typed 파이프라인(`src/ontology_extraction/typed.py`)의 기본값을 바꾸기 전에 거치는 절차다. 기본값은 그대로 두고, 후보를 옆에서 돌려 기록을 쌓은 다음, 기록을 보고 바꿀지 정한다.

스크립트 사용법과 지표의 뜻은 `README.md`에 있다. 이 문서는 무엇을 언제 돌리고 결과를 어떻게 읽는지만 다룬다.

## 1. 지금 확정된 파이프라인

| 단계 | 기본값 | 바꿀 수 있는 값 | 기본값으로 정한 근거 (3회 구간 12개, F1) |
| --- | --- | --- | --- |
| 1. 엔티티 찾기 | LLM (`entity_finder="llm"`) | `gliner` | LLM 0.84~0.85, GLiNER 최고 0.54 |
| 2. 경계 다듬기 | 없음 (`trim="none"`) | `kiwi` | LLM 결과에는 변화 없음. GLiNER 결과에는 한국어 0.17 → 0.32 |
| 3. 관계 쌍 찾기 | 쌍만 먼저 묻기 (`relation_passes=2`) | `1` | 직접 찾은 엔티티 조건에서 Gemma 4 0.24 → 0.29, Qwen3.5-27B 0.24 → 0.30. 응답이 끊기는 구간이 없어짐 |
| 4. 관계 이름 고르기 | 쌍마다 따로 묻기. 엔티티 종류로 후보를 좁힘 | 3단계와 함께 바뀜 | 후보는 36개에서 평균 29개로 줄어든다. 좁히는 효과는 작다 |

모든 단계 뒤에 코드로 하는 확인이 붙는다. 구간에 없는 표기는 버린다. 관계는 인용한 문장이 양 끝 표기를 모두 담고, 종류가 관계의 제한에 맞고, 목록에 있는 이름이고, 단정일 때만 `accepted`다.

`accepted` 관계가 실제로 얼마나 맞는지는 재지 않았다. 이 판정은 "코드 확인을 통과했다"는 뜻이다.

## 2. 재는 방법 두 가지

| 방법 | 필요한 것 | 알 수 있는 것 | 기록 파일 |
| --- | --- | --- | --- |
| 정답 표 측정 | 정답 표가 있는 구간 (`eval/gold/pilotN`) | 정답 표와 겹치는 비율 | `eval/results/history.jsonl` |
| shadow 측정 | 아무 문서나 | 기준 추출기와 후보가 서로 얼마나 같은 것을 내는지 | 출력 폴더의 `history.jsonl` |
| 보정 기록 | 사람이 뷰어에서 고친 것 | 사람이 판정한 엔티티와 관계 안에서 각 모델이 맞은 수, 틀린 수, 놓친 수 | 출력 폴더의 `history.jsonl` |

정답 표 측정은 점수가 나오지만 구간이 적다. shadow 측정은 옳고 그름을 말해 주지 않지만 문서를 얼마든지 늘릴 수 있다. 후보를 고를 때는 정답 표 측정으로 거르고, shadow 측정으로 실제 문서에서 달라지는 양을 본다.

두 방법 모두 연습용 문서(`split: tune`)에만 쓴다. 최종 시험용 문서(`split: sealed`)는 규칙과 모델을 확정하기 전에는 읽지도 돌리지도 않는다.

## 3. 새 모델을 shadow로 재기

새 모델 파일을 받았을 때의 순서다. 기준 모델은 지금 쓰는 모델이다.

1. 정답 표 측정을 돌린다. 서버를 띄우고, 엔티티, 관계(정답 엔티티), 관계(직접 찾은 엔티티)를 재고, 서버를 내린다.

   ```bash
   uv run python eval/experiments/measure.py --model-file ~/llm/models/새모델.gguf --label 새모델 --round 3 --note "처음 측정"
   ```

2. 기록을 표로 보고 기준 모델과 같은 `지시문`, 같은 `정답` 값인 줄끼리 비교한다. 값이 다른 줄끼리는 비교하지 않는다.

   ```bash
   uv run python eval/experiments/history.py
   ```

3. 4절의 기준으로 후보가 떨어지지 않으면 shadow 측정으로 넘어간다. 서버를 모델을 바꿔 올리는 방식으로 띄우고(패키지 `README.md`의 "llama-server 실행 예"), 같은 문서 묶음을 기준 모델과 후보로 한 번에 추출한다. 기준 모델을 다 돌린 뒤 후보를 돌린다.

   ```bash
   uv run ontology-extract extract 문서폴더 --pipeline typed --out out/ --model 기준모델 --shadow-model 새모델
   ```

4. 비교는 추출이 끝날 때 `out/history.jsonl`에 붙는다. 표로 본다.

   ```bash
   uv run ontology-extract history out/
   ```

   따로 추출해 둔 두 `ontology.json`을 비교할 때는 `eval/experiments/shadow.py`를 쓴다. 이 스크립트는 `eval/results/shadow.jsonl`에 적는다.

5. 출력에서 볼 것.
   - 엔티티: `둘 다 찾음`이 양쪽 개수에 비해 얼마나 되는가. 한쪽만 많이 찾으면 그쪽 `ontology.json`에서 한쪽만 찾은 엔티티를 스무 개쯤 읽어 본다.
   - 관계: `양 끝이 같음`과 `이름과 방향까지 같음`의 차이가 이름을 다르게 고른 줄 수다. `이름이 갈림` 목록이 어떤 이름 짝에서 갈리는지 보여 준다.
   - `report.json`의 `seconds`, `llm_calls`, `failures`: 시간과 실패 구간.
   - `ontology.json`의 `warnings`: 응답이 끊긴 구간.

Gemma 4를 `llama-server`로 직접 띄울 때는 `--jinja`를 붙인다. `measure.py`는 항상 붙인다.

원격 모델은 `export_inputs.py`로 같은 지시문과 구간을 내보내 재고(`README.md`의 "대형 모델"), 구간 본문이 밖으로 나가므로 공개 문서에만 쓴다. 정답 표를 쓴 모델(3회는 Gemini)은 비교 대상에 넣지 않는다.

## 4. 결과를 읽는 기준

3회 정답 표는 엔티티 129개, 관계 93줄이다. 이 크기에서는 지시문 한 줄이나 관계 이름 두 개만 바꿔도 관계 F1이 0.06~0.13 움직였다(36개 지시문으로 바꿨을 때 Gemma 4 0.49 → 0.41, Claude 0.57 → 0.44). 로컬 모델은 temperature 0이라 같은 조건을 다시 돌리면 같은 값이 나온다. 그래서 반복 실행으로는 이 흔들림이 보이지 않는다.

| 본 것 | 판단 |
| --- | --- |
| 관계 F1 차이가 0.10 미만 | 차이 없음으로 본다 |
| 엔티티 F1 차이가 0.05 미만 | 차이 없음으로 본다 |
| 한 모델, 한 조건에서만 오름 | 채택하지 않는다 |
| 모델 둘 이상에서, 정답 엔티티 조건과 직접 찾은 엔티티 조건 모두 같은 방향 | 채택 후보다. shadow 측정으로 넘긴다 |
| `truncated`가 생김 | 점수와 상관없이 원인을 먼저 본다. 같은 관계를 되풀이하는 모델이다 |
| 한국어 구간과 영어 구간의 방향이 반대 | 전체 점수로 판단하지 않고 구간별로 적는다 |

점수는 "Gemini가 쓴 표와 겹치는 비율"이다. 모델이 표와 다르게 냈다고 틀린 것은 아니다. `confused`(양 끝은 같고 이름이 다른 줄)는 표가 틀렸을 수도 있는 자리다.

흔들림을 줄이려면 구간을 늘린다. `eval/gold/make_pilot.py --round 4 --per-stratum N`으로 구간을 뽑고 정답 표를 채우면 회차가 하나 는다. 회차가 다른 줄은 기록에서 따로 본다.

## 5. 파이프라인을 튜닝하기

한 번에 하나만 바꾼다. 바꾼 점은 `--note`에 한 줄로 적는다.

| 바꾸는 것 | 바꾸는 곳 | 재는 명령 | 지금까지 본 것 |
| --- | --- | --- | --- |
| 관계를 고르는 횟수 | `--passes 1` 또는 `2` | `measure.py --passes 1` | 2가 직접 찾은 엔티티 조건에서 0.05~0.06 높다. 시간은 1.3~1.6배다 |
| 엔티티를 찾는 것 | `entity_step.py --finder gliner`, 임계값은 `gliner_entities.py --threshold` | `gliner_entities.py` 뒤에 `entity_step.py --score-only` | 임계값을 올릴수록 내려간다. 0.1이 가장 높다 |
| Kiwi 다듬기 | `entity_step.py --score-only --trim` | 같은 명령 | LLM 결과에는 효과가 없다 |
| 엔티티 지시문 | `typed.py`의 `ENTITY_SYSTEM` | `measure.py` | |
| 관계 지시문 | `typed.py`의 `PAIRS_SYSTEM`, `NAME_SYSTEM`, `RELATION_SYSTEM` | `measure.py` | |
| 관계 목록 | `typed.py`의 `RELATIONS`와 `eval/gold/guideline.md` 3절 | `measure.py` | `contains`와 `supports`를 합쳤을 때 차이가 흔들림 안이었다 |
| 종류 제한 | `typed.py`의 `KIND_LIMITS` | `measure.py` | 정답 표의 `occursIn` 7줄이 "A는 활동" 제한에 걸려서 그 제한은 뺐다 |
| 엔티티와 관계를 한 번에 찾는 모델 | 파이프라인에 없다 | | gliner-relex는 엔티티 0.63, 관계 0.05~0.08이었다. 스크립트와 모델은 지웠다 |
| 구간 길이 | `--passage-chars` | shadow 측정 | 재지 않았다. 정답 표 구간은 문장 3~5개다 |

지시문, 목록, 제한, 설정을 바꾸면 `TypedConfig.fingerprint()` 값이 바뀐다. 이 값이 기록의 `지시문` 칸이다. 캐시도 이 값으로 갈리므로 예전 결과가 섞이지 않는다.

관계 이름을 합치거나 없앨 때는 세 곳을 함께 고친다.

1. `eval/gold/guideline.md`의 관계 표
2. `typed.py`의 `RELATIONS`
3. `relation_step.py`의 `MERGED`. 예전 정답 표와 예전 출력에 남은 옛 이름을 채점할 때 새 이름으로 읽게 한다. `MERGED`가 바뀌면 기록의 `정답` 값도 바뀐다. 저장된 출력을 `--score-only`로 다시 채점해서 같은 `정답` 값의 줄을 만든 뒤 비교한다.

## 6. 쓰면서 쌓는 기록으로 고치기

평소에 쓰는 흐름이 곧 측정이다. 패키지 `README.md`의 "쓰면서 고치는 사이클"대로 두 모델로 추출하고, `review`에서 고치고, `history`를 본다.

| 기록에서 보이는 것 | 할 일 |
| --- | --- |
| 한 모델의 `judged.relations`에서 `wrong`이 `right`보다 많다 | `corrections.jsonl`에서 `reject_relation`과 `change_relation` 줄을 읽고 어떤 관계 이름에서 틀리는지 센다. 한 이름에 몰려 있으면 `typed.py`의 그 이름 정의나 `KIND_LIMITS`를 고친다 |
| `change_relation`이 같은 이름 짝(예: `uses` → `creates`)에서 되풀이된다 | 두 이름의 정의가 겹친다. `RELATION_SYSTEM`과 `NAME_SYSTEM`의 정의를 고친다 |
| `add_relation`이 많다(`missed`가 크다) | 쌍을 찾는 단계가 놓친다. `PAIRS_SYSTEM`을 고치거나 `--passage-chars`를 줄여 본다 |
| `set_kind`가 같은 종류 짝에서 되풀이된다 | `ENTITY_SYSTEM`의 종류 설명을 고친다 |
| `merge`가 많다 | 같은 것을 다른 이름으로 뽑는다. 문서 사이에서 이름을 잇는 단계가 없어서 생긴다. 지금은 보정으로만 잡는다 |
| 두 번째 모델의 `right` 비율이 주 모델보다 높은 줄이 여러 번 이어진다 | 주 모델을 바꿔서 같은 문서를 보정해 본다. 사람은 주 모델의 결과만 판정하므로 두 번째 모델만 낸 관계는 판정되지 않는다 |

지시문을 고친 뒤에는 5절처럼 `measure.py`로 정답 표 측정을 다시 하고, 같은 문서를 다시 추출해 `history`의 새 줄을 앞 줄과 비교한다. 보정은 다시 적용되므로 `judged` 값이 바로 새 지시문의 성적이다. 판정한 수가 수십 건이 되기 전에는 비율을 믿지 않는다.

## 7. 기본값을 바꿀 때

4절의 기준을 넘고 shadow 측정에서 실패 구간과 시간이 받아들일 만하면 기본값을 바꾼다.

1. `TypedConfig`의 기본값이나 `typed.py`의 지시문을 고친다.
2. `tests/test_typed.py`를 고치고 `uv run pytest`, `uv run mypy src`, `uv run ruff check`를 통과시킨다.
3. 기준 모델로 `measure.py`를 다시 돌려 새 `지시문` 값의 기준 줄을 남긴다. `--note`에 무엇을 바꿨는지 적는다.
4. 이 문서 1절의 표와 패키지 `README.md`의 typed 파이프라인 절을 고친다.

기록 파일은 지우거나 고치지 않는다. 잘못 잰 줄이 있으면 `--note`에 사유를 적어 다시 잰다.
