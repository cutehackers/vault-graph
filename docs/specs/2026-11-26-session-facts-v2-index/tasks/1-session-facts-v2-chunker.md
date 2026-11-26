# 1. 조각기가 v2 첨부를 읽고 조각기 판을 `session-facts-v2`로 올린다

## id
1

## title
조각기가 v2 첨부를 읽고 조각기 판을 `session-facts-v2`로 올린다

## goal
vault-builder가 v2 첨부를 쓰기 시작해도 그 사실이 v1과 똑같이 검색에서 원래 교환으로 이어지고, 태그, 경로, 저장소 id, commit으로 키워드 검색에서도 닿는다. 뒤의 작업(개념 사전 4c, 코드 앵커)이 다시 쓸 해석 함수도 이때 생긴다. spec §2 Intent(첨부 쓰기 작업이 들어가도 사실이 검색에서 빠지지 않게 한다)를 이룬다.

## units
D1, D2, D3, D4, D5, D6, D7, I1, I2, I3, F1, F2, F3, F4, F5, F6, F7, A1, A2, A3, A4, A5, A6, A7, A8, A9

## files
- src/vault_graph/indexing/ingestion/session_facts_chunker.py
- tests/test_session_facts_index.py
- docs/ARCHITECTURE.md

## blockers
없음

## checks
- tests/test_session_facts_index.py
- 수동: 저장소의 전체 검증(lint, type check, 전체 테스트)을 실행한다 (A8)
- 수동: 작업이 끝난 뒤 새 버전 태그와 이 branch의 PR이 없는지 본다 (A9)

## done-when
- [ ] `SESSION_FACTS_SCHEMA_V2` 상수가 있고 `SESSION_FACTS_VERSION`이 `session-facts-v2`다. `CHUNKER_VERSIONS`에 `session-facts-v1`이 없다. 저장과 순위 코드는 고치지 않았다.
- [ ] `SessionFact`와 `parse_session_facts(document) -> ParsedSessionFacts`가 있다. 판을 모르면 `None`을 돌려주고 v1은 하위 줄을 보지 않는다.
- [ ] `plan()`이 이 함수로 조각을 만든다. v2 사실 조각은 `keyword_metadata`(`kind:`, `concepts:`, `files:`, `commits:` 순서, 있는 값만, 없으면 `None`) 말고는 v1과 같고, `source_locators`는 사실 줄 하나다.
- [ ] 잘못된 하위 줄과 떨어진 하위 줄은 그 줄만 건너뛰고 `session_facts_subline_invalid` 경고 하나에 줄 번호를 모은다. 모르는 판(`v3`)은 `unknown_session_facts_schema` 경고 하나를 낸다.
- [ ] `tests/test_session_facts_index.py`가 A1~A7을 담고 통과한다. 모르는 판 예는 `v3`로 옮겼고 그 밖의 기존 v1 테스트는 고치지 않았다.
- [ ] `docs/ARCHITECTURE.md` M02 줄이 v1과 v2 첨부와 판 문자열 `session-facts-v2`에 맞는다.
- [ ] 저장소 전체 검증(lint, type check, 전체 테스트)이 통과한다 (A8).
- [ ] 현재 branch `feat/jh/memory-followups`에 commit만 했고 버전 태그와 PR이 없다 (A9, D7).
