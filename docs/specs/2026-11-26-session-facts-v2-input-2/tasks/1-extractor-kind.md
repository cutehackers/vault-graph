# 1. 추출기가 종류를 받고 캐시 판을 2로 올린다

## id
1

## title
추출기가 종류를 받고 캐시 판을 2로 올린다

## goal
추출기가 사실마다 여섯 값 중 하나의 `kind`를 답하고, 그 값이 캐시에 남는다. 작업기가 `/2` 입력에 종류를 실을 재료가 생긴다. spec §2 Intent(사실에 종류를 붙인다)를 이룬다.

## units
D8, F12, A8

## files
- src/vault_graph/interface/composition/adapters/fact_extractor.py
- src/vault_graph/interface/composition/adapters/claude_fact_extractor.py
- src/vault_graph/interface/composition/adapters/fact_cache.py
- tests/test_fact_extractors.py

## blockers
없음

## checks
- tests/test_fact_extractors.py (A8)

## done-when
- [ ] `ExtractedFact.kind`가 `str | None = None`이다.
- [ ] `FACTS_SCHEMA`의 사실 항목에 필수 `kind`(여섯 값 enum)가 있고 `_PROMPT_HEAD`에 다섯 종류와 `other`가 적혀 있다. llama-server 요청 본문에도 같은 schema가 들어간다.
- [ ] `parse_facts_answer`가 네 키를 정확히 요구한다. `other`는 `None`으로 돌려주고, 여섯 값 밖이거나 빠진 `kind`는 `FactOutputInvalid`다.
- [ ] `FACT_SCHEMA_VERSION`이 2이고 `CachedFact`와 캐시 항목 `{"text","date","kind"}`가 종류를 담는다.
- [ ] `tests/test_fact_extractors.py`가 A8을 담고 통과한다.
