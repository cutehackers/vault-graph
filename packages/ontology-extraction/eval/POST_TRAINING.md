# 관계 검증 모델 post-training 가이드

관계가 원문에 비춰 맞는지 가리는 작은 분류 모델을 판정 데이터로 추가 학습하는 절차다. 대상 모델은 Laya(`2nugu/laya-ko`)다. 2026-11-28에 이 절차로 한 번 학습했고, 그 결과는 쓸 수 없는 수준이었다(4절). 이 문서는 같은 실험을 데이터가 더 모였을 때 다시 돌릴 수 있게 적은 것이다.

추출기 코드는 이 모델을 쓰지 않는다. 학습한 모델이 6절의 기준을 넘으면 그때 판정 단계에 넣는다.

## 1. 언제 다시 하는가

지금 데이터로 다시 돌려도 결과는 같다. 아래 조건이 맞을 때 다시 한다.

- 조건1: 검토자가 틀렸다고 판정한 관계가 수백 개 모였다. 2026-11-28 실험 때는 8개 문서에서 43개였고, 지금 `eval/facts`에는 16개 문서에 87개가 있다. "수백 개"는 측정한 값이 아니라 추정이다. 학습 곡선(5절)으로 확인한다.
- 조건2: 판정 문서가 한 프로젝트의 spec 밖으로 넓어졌다. 지금 16개는 모두 같은 프로젝트의 한국어 spec이다.
- 조건3: 4절의 "학습 가능성 확인"에서 실제 오류를 가려내는 신호가 보인다.

판정 데이터는 `ontology-extract extract`로 추출한 결과를 `eval/GUIDELINES.md`의 "사실성 판정" 절차로 검토해서 `eval/facts/<문서>.json`에 쌓는다.

## 2. 준비

Laya는 패키지와 별도의 가상환경에 설치한다. 이 패키지의 의존성에 넣지 않는다.

```bash
uv venv --python 3.12 laya-venv
```

```bash
uv pip install --python laya-venv/bin/python laya==0.5.6 scikit-learn
```

- 패키지: PyPI `laya` 0.5.6(Convai Innovations, Apache-2.0). `vegaml` 0.20.1을 함께 설치한다.
- 라이선스 주의: 패키지 안의 연속 학습 기능(`learn`)은 PolyForm Noncommercial이다. 이 가이드는 그 기능을 쓰지 않고 `laya.train`만 쓴다.
- 체크포인트: `2nugu/laya-ko`(mmBERT-base, 파라미터 3억 2천만, 644MB). 처음 불러올 때 Hugging Face에서 내려받는다.
- 장비: Apple M5 Max 36GB에서 확인했다. 학습할 때 llama-server를 내려야 한다. 27B 모델이 떠 있으면 `micro_batch=2`로도 MPS 메모리가 모자란다.

## 3. 학습 데이터 만들기

Laya의 학습 파일은 한 줄에 판단 하나를 담은 JSONL이다.

```json
{"state": "<관계의 인용이 있는 문단과 앞뒤 한 문단>",
 "questions": {"claim": {"type": "choice",
   "instructions": "문단이 다음 관계를 이 방향으로 말하는가? 주어: 판단 기록 (JudgmentRecord) / 관계: records / 대상: 후보 (Candidate)",
   "criteria": {"supported": "문단이 바로 이 주어와 이 대상 사이의 이 관계를 말한다",
                "not_supported": "문단이 말하지 않거나, 비슷한 다른 개념 이야기이거나, 방향이 반대다"}}},
 "expected": {"claim": "supported"}}
```

- `state`: 모델이 읽는 글이다. 문서 전체가 아니라 문단 세 개만 준다. 체크포인트의 입력 한도가 512토큰이기 때문이다.
- `questions`: 질문 하나(`claim`)를 `choice` 유형으로 묻는다. 엔티티는 "원문 표기 (이름)" 형태로 적는다.
- `expected`: 판정이 `true_stated`나 `true_implied`면 `supported`, 나머지는 `not_supported`다.

아래 스크립트가 추출 결과와 판정 파일에서 이 줄들을 만든다. 추출 결과는 문서마다 `<출력 폴더>/<문서 이름>/ontology.json`에 있어야 한다. 판정이 없는 관계와 인용을 원문에서 찾지 못한 관계는 뺀다.

```python
"""python rows.py <추출 출력 폴더> eval/facts rows.jsonl"""
import json
import sys
from pathlib import Path

from ontology_extraction.recheck import passage_window

OK = {"true_stated", "true_implied"}
QUESTION = "문단이 다음 관계를 이 방향으로 말하는가? 주어: {s} / 관계: {p} / 대상: {o}"
CRITERIA = {
    "supported": "문단이 바로 이 주어와 이 대상 사이의 이 관계를 말한다",
    "not_supported": "문단이 말하지 않거나, 비슷한 다른 개념 이야기이거나, 방향이 반대다",
}

out_root, facts_dir, target = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
rows = []
for facts_path in sorted(facts_dir.glob("*.json")):
    facts = json.loads(facts_path.read_text())
    text = (facts_path.parent / facts["document"]).read_text()
    onto = json.loads((out_root / facts_path.stem / "ontology.json").read_text())
    verdicts = {(r["source"], r["predicate"], r["target"]): r["verdict"] for r in facts["relationships"]}
    labels = {e["name"]: (f"{e['aliases'][0]} ({e['name']})" if e["aliases"] else e["name"]) for e in onto["entities"]}
    for rel in onto["relationships"]:
        verdict = verdicts.get((rel["source"], rel["predicate"], rel["target"]))
        quote = next((ev["quote"] for ev in rel["evidence"] if ev["verified"]), None)
        if verdict is None or quote is None:
            continue
        question = QUESTION.format(
            s=labels.get(rel["source"], rel["source"]), p=rel["predicate"], o=labels.get(rel["target"], rel["target"])
        )
        rows.append({
            "doc": facts_path.stem,
            "verdict": verdict,
            "state": passage_window(text, quote, 1),
            "questions": {"claim": {"type": "choice", "instructions": question, "criteria": CRITERIA}},
            "expected": {"claim": "supported" if verdict in OK else "not_supported"},
        })
target.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in rows))
wrong = sum(r["expected"]["claim"] == "not_supported" for r in rows)
print(f"{len(rows)} rows, {wrong} not_supported, {len({r['doc'] for r in rows})} documents")
```

패키지 폴더에서 `uv run python rows.py <출력 폴더> eval/facts rows.jsonl`로 돌린다. 2026-11-28 추출 결과로는 8개 문서에서 290줄이 나오고 그중 37줄이 `not_supported`다. `doc`과 `verdict`는 평가할 때 쓰는 칸이다. 학습 파일에는 `state`, `questions`, `expected`만 남긴다.

틀린 예를 인공으로 만들지 않는다. 맞는 관계의 방향을 뒤집거나 한쪽 끝을 다른 엔티티로 바꾼 예 905개를 더해 학습해 봤지만 실제 오류를 가려내는 데 도움이 되지 않았다(4절).

## 4. 2026-11-28 결과

판정된 관계 348개(맞음 305, 틀림 43)로 쟀다. 평가는 문서 하나를 빼고 나머지 7개로 학습한 뒤 뺀 문서를 채점하는 방식이다(문서 8개, 8번 반복). AUROC 0.5는 동전 던지기와 같다는 뜻이다.

| 방법 | 학습 데이터 | AUROC | 비고 |
| --- | --- | --- | --- |
| `2nugu/laya-ko` 학습 없이 | 없음 | 0.535 | 확률 0.5 기준 정확도 0.457 |
| `convaiinnovations/laya` multilingual 학습 없이 | 없음 | 0.481 | 확률 0.5 기준 정확도 0.503 |
| `2nugu/laya-ko` 추가 학습 | 실제 판정만 | 0.518 | 거의 모든 관계를 `supported`로 답함 |
| `2nugu/laya-ko` 추가 학습 | 실제 판정 + 인공 오류 3배 | 측정 중단 | 모든 관계를 `not_supported`로 답함 |
| `2nugu/laya-ko` 추가 학습, 8 epoch | 실제 판정 + 인공 오류로 1:1 | 0.499 | 아래 참고 |

1:1로 맞춘 모델을 뺀 문서에서 본 결과다.

- 다른 문단을 붙인 인공 오류는 295개 중 278개를 걸렀다.
- 방향을 뒤집은 인공 오류는 305개 중 135개, 엔티티를 바꾼 인공 오류는 305개 중 130개만 걸렀다. 절반에 못 미친다.
- 실제 오류 43개는 가려내지 못했다. 확률이 높은 순으로 위 20%(69개)를 골라도 6개(8.7%)가 틀렸다. 전체 오류율은 12.4%다.

해석.

- 모델은 "문단이 이 이야기를 하는가"는 배웠다. "문단이 이 두 엔티티를 이 방향으로 잇는가"는 배우지 못했다. 실제 오류는 거의 다 뒤쪽이다(43개 중 `wrong_entity` 23개, `false` 16개, `wrong_direction` 4개).
- 실제 오류 43개는 문서 8개에 나뉘어 있어서 한 번 학습할 때 36~40개만 쓰인다. 이 수로는 학습 여부를 판단할 수 없다. Laya가 이 일을 못 한다는 결론도 아니다.
- 인공 오류는 실제 오류와 다르다. 실제 오류는 문단에 함께 나오는 비슷한 엔티티(`스케줄`, `시각 실행`, `정기 실행`) 사이에서 생긴다.

## 5. 학습과 평가

학습은 Python에서 한 번 부르면 된다. 학습, 확률 보정, 저장까지 한다.

```python
from laya.train import TrainConfig, finetune, resolve_checkpoint_dir

finetune(
    "train.jsonl",
    resolve_checkpoint_dir("2nugu/laya-ko"),
    "ckpt",
    TrainConfig(epochs=8, micro_batch=2, grad_accum=8, loss="soft-ce", shuffle_options=("choice",)),
    device="mps",
)
```

같은 일을 명령으로 하면 다음과 같다.

```bash
laya-venv/bin/python -m laya.train_cli --data train.jsonl --out ckpt --base 2nugu/laya-ko --epochs 8 --micro-batch 2 --grad-accum 8 --loss soft-ce --shuffle-options --device mps
```

- `micro_batch=2, grad_accum=8`: 한 번에 2개씩 계산하고 16개마다 갱신한다. 36GB 장비에서 메모리 안에 들어가는 값이다.
- `loss="soft-ce"`: 기본값 `rlcd`는 보상 항이 붙은 목적 함수다. 패키지 문서가 두 값의 성능 차이가 없다고 적고 있어 단순한 쪽을 썼다.
- `shuffle_options`: 선택지 순서를 매 epoch 섞는다. 모델이 "첫 번째 선택지"를 외우지 못하게 한다.
- 걸린 시간: 학습 줄 510~560개, 8 epoch에 MPS에서 약 190초다.

학습한 모델로 판단하기.

```python
import laya

agent = laya.load("ckpt", device="mps")
answer = agent.predict(row["state"], row["questions"])["answers"]["claim"]
answer["probabilities"]["supported"]  # 0~1
```

평가는 반드시 문서 단위로 나눈다. 같은 문서의 관계를 학습과 평가에 섞으면 같은 문단이 양쪽에 들어가 점수가 부풀려진다.

1. 문서 하나를 뺀 나머지로 학습한다.
2. 뺀 문서의 줄마다 `supported` 확률을 구한다.
3. 모든 문서에 대해 반복한 뒤 한꺼번에 AUROC와 "확률 상위 N%의 오류율"을 본다.

학습 가능성 확인. 전체 평가 전에 다음을 먼저 본다.

- `finetune`이 "collapsed to the class prior" 경고를 내면 모델이 모든 줄에 같은 답을 내고 있다. 데이터가 한쪽으로 쏠렸거나 갱신 횟수가 모자란 경우다.
- 학습 줄 수를 25%, 50%, 100%로 바꿔 AUROC를 잰다. 줄을 늘려도 0.5 근처면 데이터를 더 모아도 소용없을 가능성이 높으니 질문 형식이나 `state` 구성을 바꾼다.

## 6. 추출기에 넣는 기준

지금 판정 단계의 비교 대상은 "양 끝 다시 고르기"다(`eval/REPORT.md` 9절). 학습한 모델은 다음을 모두 만족할 때만 넣는다.

- 기준1: 학습과 기준 선택에 쓰지 않은 문서에서 잰다.
- 기준2: 자동 승인 범위가 지금과 같거나 넓을 때, 승인된 관계의 오류율이 지금보다 높지 않다.
- 기준3: 승인된 관계 수가 통계로 의미 있을 만큼 된다. 틀린 것이 0개여도 승인이 40개면 실제 오류율은 7%까지 될 수 있다. 본 문서에서 나온 0개가 새 문서에서 12.5%가 된 적이 있다(`eval/REPORT.md` 9.5절).

넣는 자리는 `reliability.py`의 `check_relationship`이다. `rederived`처럼 검증 하나를 더하고, 확률이 기준을 넘을 때만 통과시킨다. Laya를 선택 의존성으로 두고, 설치되어 있지 않으면 이 검증을 건너뛰게 한다.

## 7. 문제와 해결

| 증상 | 원인 | 해결 |
| --- | --- | --- |
| `MPS backend out of memory` | llama-server가 GPU 메모리를 쓰고 있다 | llama-server를 내리고 학습한다. 학습과 추출을 동시에 돌리지 않는다. |
| 모든 줄의 확률이 같다 | 한쪽 답이 대부분이라 모델이 그 답만 낸다 | 틀린 예를 더 모은다. 인공 오류로 채우는 것은 효과가 없었다. |
| 인공 오류는 100% 거르는데 실제 오류는 못 거른다 | 모든 줄에 `not_supported`를 내고 있다 | 맞는 관계도 함께 채점해 확인한다. |
| `pip`가 없다는 오류 | `uv venv`로 만든 환경에는 `pip`가 없다 | `uv pip install --python <환경의 python>`을 쓴다. |
