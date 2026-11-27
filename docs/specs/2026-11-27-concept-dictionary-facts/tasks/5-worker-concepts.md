# 5. 작업기가 후보로 추출하고 `/2` 입력에 개념을 담는다

## id
5

## title
작업기가 후보로 추출하고 `/2` 입력에 개념을 담는다

## goal
사실 작업기가 후보를 골라 추출하고 모델의 말을 `/2`의 `concepts`로 보낸다. 사전이나 모델 문제로는 job이 실패하지 않고, 캐시는 후보 목록이 같을 때만 다시 쓴다. spec §2 Intent 전체의 중심이다.

## units
D3, D7, D8, D14, I1, I5, I6, F1, F2, F6, F7, F8, A3, A4, A7, A8

## files
- src/vault_graph/interface/composition/adapters/fact_worker.py
- src/vault_graph/interface/composition/adapters/fact_cache.py
- tests/test_fact_worker.py

## blockers
1, 2, 3, 4

## checks
- tests/test_fact_worker.py (A3의 job 쪽, A4, A7, A8)

## done-when
- [ ] `FACT_SCHEMA_VERSION = 3`이고 `CachedFact.concepts`, `get`과 `put`의 `candidates_hash`가 있다. 후보를 순서대로 `\n`으로 이은 sha256이고 후보가 없으면 빈 문자열의 해시다. 판 2 캐시는 빗나간다.
- [ ] `_Extraction`이 Vault root마다 사전과 `ConceptCandidates`를 한 실행에 한 번 만든다. 캐시에 없는 교환이 있고 사전이 비지 않았을 때만 모델을 올린다. job 둘에 backend는 한 번 만들어진다.
- [ ] 사전이 비었거나 읽기, 적재, 임베딩이 실패하면 로그 한 줄을 남기고 후보 없이 추출한다. job은 `written`으로 끝나고 실패 기록이나 다시 시도가 없다.
- [ ] `_input_v2`가 후보 이름은 그대로, `new:` 말은 접두어를 떼서 `kind` 다음에 값이 있을 때만 `concepts`로 보낸다. 사전 이름과 대소문자만 다른 `new:` 말은 그대로 보내고 새 말 목록에는 세지 않는다.
- [ ] 새 말은 `concept_phrases.record`로 센다. 캐시에서 꺼낸 답도 센다. 목록 쓰기 실패가 job을 막지 않는다.
- [ ] Vault가 `bad_concept`로 거부하면 같은 사실이 `concepts` 없는 `/1`로 한 번 다시 나간다.
- [ ] 같은 교환을 두 번 돌리면 두 번째는 추출기를 부르지 않고 같은 `concepts`를 보낸다. 후보가 바뀌면 다시 부른다.
- [ ] `tests/test_fact_worker.py`가 A3의 job 쪽과 A4, A7, A8을 담고 통과한다.
