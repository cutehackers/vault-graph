# 지금 사실 색인이 동작하는 방식

2026-11-26에 base f5619f7 코드를 읽어 확인했다.

### X1. 사실 조각기는 v1만 색인하고 다른 판은 경고 하나로 건너뛴다
- source: src/vault_graph/indexing/ingestion/session_facts_chunker.py:53-103

`plan()`은 `schema`가 `vault-session-facts/v1`이 아니면 조각 없이 `unknown_session_facts_schema` 경고 하나를 낸다. v1이면 본문 줄마다 `- <YYYY-MM-DD> <fact> (exchange <id>)`를 맞춰 본다. 맞는 줄 하나가 조각 하나다. `parent_key`는 `<session_id>:<exchange_id>`, 시각은 그 날짜 UTC 하루 전체, `boundary_key`는 `fact:<줄 번호>`, `source_locators`는 그 줄 하나다. 맞지 않는 줄은 건너뛰고 파일마다 `session_facts_line_invalid` 경고 하나에 줄 번호를 모아 적는다. 빈 줄은 그냥 넘어간다.

### X2. 사실 조각 id는 경로와 boundary_key로만 정해진다
- source: src/vault_graph/indexing/ingestion/document_normalizer.py:100-104

조각기가 `id_key`를 주지 않으면 id는 `chunker_version`, vault id, 경로, `boundary_key`의 해시다. 사실 조각기는 `id_key`를 주지 않는다. 그래서 `source_locators`나 `keyword_metadata`를 바꿔도 조각 id는 그대로다.

### X3. 저장과 순위 계산이 `SESSION_FACTS_VERSION`으로 사실 조각을 알아본다
- source: src/vault_graph/storage/local/sqlite_metadata_store.py:15,504,554, src/vault_graph/retrieval/search/candidate_ranking.py:10,27-31,214

저장소는 이 판의 조각만 시각을 사건 날짜로 다루고, 순위 계산은 이 판의 조각을 사실 키(가중치 1.0)로 본다. 값은 `session-facts-v1`이다.

### X4. `keyword_metadata`는 키워드 행에만 들어가고 임베딩 입력에는 들어가지 않는다
- source: src/vault_graph/storage/local/sqlite_keyword_index.py:301-305, src/vault_graph/indexing/ingestion/session_exchange_v2_chunker.py:374-390, src/vault_graph/indexing/ingestion/session_facts_chunker.py:48-51

키워드 색인은 이 값을 frontmatter 열 끝에 붙인다. v2 교환 조각기는 `files: ... commands: ...` 꼴로 채운다. 사실 조각기의 임베딩 입력은 `Session: <date>`와 사실 문장뿐이다.

### X5. 검색 결과는 사실 조각을 보이지 않고 원래 교환 창으로 바꿔 보인다
- source: src/vault_graph/retrieval/search/evidence_result_assembly.py:140-145,187-218,258-261

사실 조각이 걸리면 결과 조립은 같은 `parent_key`를 가진 part 파일의 첫 창을 찾아 그 창으로 바꾼다. 결과의 위치는 교환 전체(`parent_locators`)다. 사실 조각의 `source_locators`는 결과에 나오지 않는다.

### X6. 조각기 판 문자열이 그대로면 이미 색인한 파일을 다시 읽지 않는다
- source: src/vault_graph/indexing/metadata_indexer.py:33-55

파일을 다시 읽을지 정하는 키는 `INDEX_CODE_PARTS`(파서 판, 모든 조각기 판 등)의 해시다. `session-facts-v1`이 바뀌지 않으면 키도 그대로다.

### X7. 조각기 선택은 `vault-session-facts/`로 시작하는 모든 schema를 사실 조각기에 넘긴다
- source: src/vault_graph/indexing/ingestion/chunker_selection.py:59-63

### X8. 테스트가 v2를 모르는 판의 예로 쓴다
- source: tests/test_session_facts_index.py:140-144

### X9. v2 첨부의 하위 줄 형식
- source: docs/contracts/vault-session-facts-v2.md §2, §3, §5 (vault-builder main 73ed3a7에서 복사)

사실 줄은 v1과 같다. 그 바로 아래 두 칸 들여쓴 `  - <키>: <값>` 줄이 `kind`, `concepts`, `files`, `commits` 순서로 값이 있는 것만 온다. 목록 값은 `, `로 잇고 앵커 항목은 `<repo>:<path>` 또는 `<repo>:<commit>`이다. 저장소 식별자에는 `:`가 없어서 첫 `:`로 나눈다. `kind`는 다섯 값 중 하나, commit은 소문자 hex 40자나 64자다. 사실 문장에는 `splitlines()`가 나누는 문자가 없다. 읽는 쪽은 모르는 키의 하위 줄을 건너뛰고 경고 하나를 남기며, v1 사실은 종류, 개념, 앵커가 없는 사실로 읽는다.
