# 세션 사실 첨부 v2 색인

<!-- bake: index -->
| ID | title | status | relations | covered by | area | hash | tasks |
|---|---|---|---|---|---|---|---|
| I1 | v1 첨부를 색인한 결과는 조각기 판과 조각 id 말고는 바뀌지 않는다 |  | basis X1, X3, X6, D1 | A3 | 사실 색인 | f5367049 | 1-session-facts-v2-chunker.md |
| I2 | v2 사실 줄 조각은 같은 줄을 v1 파일에 넣었을 때와 같다 |  | basis X2, X3, D1, D3 | A1 | 사실 색인 | f4e55e53 | 1-session-facts-v2-chunker.md |
| I3 | 하위 줄 값은 조각 문장과 임베딩 입력에 들어가지 않는다 |  | basis X4, D2 | A2 | 사실 색인 | 75352f45 | 1-session-facts-v2-chunker.md |
| D1 | v2 첨부를 같은 조각기로 색인하고 조각기 판을 `session-facts-v2`로 올린다 | decided | basis X1, X3, X6, X7, X9 | A1, A7, A8 | 사실 색인 | 1134351b | 1-session-facts-v2-chunker.md |
| D2 | 종류, 개념 태그, 앵커는 `keyword_metadata`에만 넣는다 | decided | basis X4, X9; depends D1 | A2, A8 | 사실 색인 | 5501a1f3 | 1-session-facts-v2-chunker.md |
| D3 | 사실 조각의 `source_locators`는 사실 줄 하나만 가리킨다 | decided | basis X2, X5; depends D4, I2 | A1 | 사실 색인 | 3612ebb8 | 1-session-facts-v2-chunker.md |
| D4 | 사실 해석을 순수 함수 하나로 내놓는다 | decided | basis X9 | A4, A8 | 사실 색인 | 87e6c42a | 1-session-facts-v2-chunker.md |
| D5 | 잘못된 하위 줄은 그 줄만 건너뛰고 파일마다 경고 하나를 남긴다 | decided | basis X1, X9; depends D4 | A5, A8 | 사실 색인 | 5c586ae1 | 1-session-facts-v2-chunker.md |
| D6 | v1, v2가 아닌 판은 지금처럼 경고 하나로 건너뛴다 | decided | basis X1, X8, X9 | A6 | 사실 색인 | daa7a83d | 1-session-facts-v2-chunker.md |
| D7 | 릴리즈와 PR 없이 현재 branch에 commit만 한다 | decided |  | A9 | global | cab157d2 | 1-session-facts-v2-chunker.md |
| F1 | 하위 줄의 키를 모르거나 값이 계약 형식에 맞지 않는다 |  | basis D5, X9 | A5 |  | 2516e528 | 1-session-facts-v2-chunker.md |
| F2 | 바로 위에 사실 줄이 없는 하위 줄 |  | basis D5 | A5 |  | 84528219 | 1-session-facts-v2-chunker.md |
| F3 | v1 첨부에 하위 줄처럼 생긴 줄이 있다 |  | basis D1, I1 | A3 |  | e73ca07e | 1-session-facts-v2-chunker.md |
| F4 | 하위 줄이 하나도 없는 v2 사실 |  | basis D2, X9 | A1 |  | f18cfbbe | 1-session-facts-v2-chunker.md |
| F5 | `session_id`가 없는 v2 첨부 |  | basis D1, X1 | A3 |  | feb05ab6 | 1-session-facts-v2-chunker.md |
| F6 | v1, v2가 아닌 `vault-session-facts/` 판 |  | basis D6 | A6 |  | 0d0a12e5 | 1-session-facts-v2-chunker.md |
| F7 | 이 변경 전에 이미 색인한 v2 첨부 |  | basis D1, X6 | A7 |  | b188ee10 | 1-session-facts-v2-chunker.md |
| R1 | 어느 Vault에 이미 v2 첨부가 있을 수 있다 |  | basis X6, D1 |  |  | 033cd669 |  |
| R2 | 키워드 토큰 분리가 `repo:path`를 경로 조각으로 나누는지 확인하지 않았다 |  | basis X4, D2 |  |  | 418b157f |  |
| R3 | 복사한 계약이 vault-builder가 실제로 쓰는 첨부와 다를 수 있다 |  | basis X9 |  |  | e5fd6481 |  |
| A1 | v2 사실 조각이 같은 줄의 v1 조각과 같다 |  | covers D1, D3, I2, F4 |  |  | 5e940949 | 1-session-facts-v2-chunker.md |
| A2 | 태그, 경로, 저장소 id, commit으로 키워드 검색이 v2 사실에 닿는다 |  | covers D2, I3 |  |  | 19b550ba | 1-session-facts-v2-chunker.md |
| A3 | v1 첨부 결과가 그대로다 |  | covers I1, F3, F5 |  |  | c3f54625 | 1-session-facts-v2-chunker.md |
| A4 | 해석 함수가 사실마다 종류, 태그, 앵커를 돌려준다 |  | covers D4 |  |  | 35f18855 | 1-session-facts-v2-chunker.md |
| A5 | 잘못된 하위 줄과 떨어진 하위 줄은 경고 하나로 건너뛴다 |  | covers D5, F1, F2 |  |  | b9b157b3 | 1-session-facts-v2-chunker.md |
| A6 | 모르는 판은 경고 하나로 건너뛴다 |  | covers D6, F6 |  |  | 16f5f234 | 1-session-facts-v2-chunker.md |
| A7 | 조각기 판이 `session-facts-v2`로 올라 다시 읽는다 |  | covers D1, F7 |  |  | 90d18866 | 1-session-facts-v2-chunker.md |
| A8 | 저장소 전체 검증이 통과한다 |  | covers D1, D2, D4, D5 |  |  | 0e46b40a | 1-session-facts-v2-chunker.md |
| A9 | 릴리즈와 PR이 없다 |  | covers D7 |  |  | bab392a6 | 1-session-facts-v2-chunker.md |
| O1 | 사실에 붙은 태그와 경로를 키워드 검색에만 넣을까? |  | decides D2 |  |  | 1248c986 |  |
| O2 | 조각기 판 `session-facts-v1`을 그대로 둘까? |  | decides D1 |  |  | 992a55aa |  |
| X1 | 사실 조각기는 v1만 색인하고 다른 판은 경고 하나로 건너뛴다 |  |  |  |  | 725ef97e |  |
| X2 | 사실 조각 id는 경로와 boundary_key로만 정해진다 |  |  |  |  | 51b38a4c |  |
| X3 | 저장과 순위 계산이 `SESSION_FACTS_VERSION`으로 사실 조각을 알아본다 |  |  |  |  | 72d369e5 |  |
| X4 | `keyword_metadata`는 키워드 행에만 들어가고 임베딩 입력에는 들어가지 않는다 |  |  |  |  | d42cd0c8 |  |
| X5 | 검색 결과는 사실 조각을 보이지 않고 원래 교환 창으로 바꿔 보인다 |  |  |  |  | 16480630 |  |
| X6 | 조각기 판 문자열이 그대로면 이미 색인한 파일을 다시 읽지 않는다 |  |  |  |  | b08cf6a5 |  |
| X7 | 조각기 선택은 `vault-session-facts/`로 시작하는 모든 schema를 사실 조각기에 넘긴다 |  |  |  |  | 417f144e |  |
| X8 | 테스트가 v2를 모르는 판의 예로 쓴다 |  |  |  |  | 6b6829c2 |  |
| X9 | v2 첨부의 하위 줄 형식 |  |  |  |  | aa4c320f |  |
<!-- bake: index end -->

## 1. Problem

색인은 지금 `vault-session-facts/v1` 첨부만 읽는다. `src/vault_graph/indexing/ingestion/session_facts_chunker.py`의 `plan()`은 다른 판을 받으면 조각을 하나도 만들지 않고 `unknown_session_facts_schema` 경고만 남긴다(research X1). 조각기 선택은 `vault-session-facts/`로 시작하는 schema를 모두 이 조각기에 넘기므로(research X7) v2 첨부도 여기서 버려진다. 그래서 vault-builder가 v2 첨부(계약 `docs/contracts/vault-session-facts-v2.md`, vault-builder PR #17)를 쓰기 시작하면 그 사실은 검색에 하나도 잡히지 않는다. 테스트도 v2를 모르는 판의 예로 쓰고 있다(research X8).

확인 방법: base f5619f7에서 조각기, 조각기 선택, 조각 id, 키워드 색인, 결과 조립 코드와 계약 문서를 읽었다. 근거 줄은 `research/current-chunker.md`에 있다.

부모 spec은 `2026-11-25-memory-intent-layers` §4.3 3c이고 `docs/TODO.md`의 후속1이다. 첨부 쓰기(후속2 backfill, 후속3 사실 작업기의 v2 입력)보다 먼저 들어가야 한다.

## 2. Intent

사용자는 후속1(v2 첨부 읽기)부터 시작하자고 했고, 정리한 내용을 토대로 spec을 쓰고 바로 구현하라고 했다(2026-11-26). 바뀐 뒤에는 v2 첨부의 사실도 v1과 똑같이 검색에서 원래 교환으로 이어져야 한다. 첨부를 쓰는 작업(후속2, 후속3)이 들어가는 순간 사실이 검색에서 빠지는 일이 없어야 하기 때문이다.

[가정] 사실에 붙은 개념 태그, 파일 경로, 저장소 id, commit으로도 키워드 검색에서 그 사실을 찾을 수 있으면 좋겠다. v1 첨부와 이미 만든 벡터는 그대로여서 다시 색인할 필요가 없어야 한다.

[가정] 뒤의 작업(개념 사전 4c, 코드 앵커)이 같은 해석기를 다시 쓸 수 있게 사실 한 줄을 읽은 결과를 함수 하나로 내놓는다.

릴리즈는 아직 하지 않고, PR은 사용자가 요청할 때까지 열지 않는다.

## 3. Non-goals

- v2 첨부 쓰기: 사실 작업기의 v2 입력(후속3)과 backfill(후속2)은 따로 한다.
- 개념 사전과 동의어 정리(결정필요1 옵션1B): 이번에는 첨부에 적힌 태그를 그대로 읽기만 한다.
- 앵커나 개념을 담는 새 저장 표, 종류나 앵커로 거르는 검색 옵션.
- 저장소 id나 commit이 실제로 있는지 확인하기. 쓰는 쪽(vault-graph 작업기와 Vault 명령)이 맡는다.
- 사실 조각의 순위 가중치, 시각 처리 변경.
- 릴리즈와 PR.

## 4. Design

바꾸는 파일은 `src/vault_graph/indexing/ingestion/session_facts_chunker.py`와 테스트다. 조각기 판을 올리므로(D1) 판 문자열을 적은 문서(`docs/ARCHITECTURE.md` M02 줄)도 맞춘다. 조각기 선택(`chunker_selection.py`)은 이미 모든 `vault-session-facts/*`를 이 조각기에 넘기므로 손대지 않는다.

해석기와 조각 만들기를 나눈다.

- `SESSION_FACTS_SCHEMA_V2 = "vault-session-facts/v2"` 상수를 더한다. `SESSION_FACTS_VERSION`을 `session-facts-v2`로 올린다(D1, O2 답). 저장과 순위 코드는 이 상수를 그대로 비교하므로 고치지 않는다. 판이 바뀌면 다음 색인에서 모든 파일을 다시 읽어 옛 판 행이 남지 않는다(X6).
- 사실 하나를 읽은 결과 `SessionFact`(frozen dataclass): 사실 줄(`SourceLine`), 날짜, 문장, 교환 id, 종류(`str | None`), 개념 태그(`tuple[str, ...]`), 파일 앵커(`tuple[tuple[str, str], ...]`, 저장소 id와 경로), commit 앵커(`tuple[tuple[str, str], ...]`, 저장소 id와 commit).
- 순수 함수 `parse_session_facts(document: ExtractedDocument) -> ParsedSessionFacts`. 결과에는 사실 목록, 건너뛴 사실 줄 번호, 건너뛴 하위 줄 번호가 들어 있다. 판을 모르면 `None`을 돌려준다. v1이면 하위 줄을 보지 않는다.
- `plan()`은 frontmatter `session_id`를 확인하고 이 함수를 불러 사실마다 지금과 같은 `ChunkDraft`를 만든다. v2 사실에 종류, 태그, 앵커가 있으면 `keyword_metadata`만 더 채운다.

`keyword_metadata` 꼴은 있는 값만 이 순서로 적는다. `kind: <종류>`, `concepts: <태그를 , 로 이은 값>`, `files: <repo:path를 공백으로 이은 값>`, `commits: <repo:commit을 공백으로 이은 값>`. 값 하나 없는 사실은 `None`이다. 앵커 항목은 첨부에 적힌 그대로 둔다.

### I1. v1 첨부를 색인한 결과는 조각기 판과 조각 id 말고는 바뀌지 않는다
- by: 가정 (D1의 판 올림을 따른다)
- area: 사실 색인
- basis: X1, X3, X6, D1

어떤 v1 첨부를 넣어도 조각(문장, `boundary_key`, `parent_key`, 시각, 위치, 순서, 임베딩 입력, `keyword_metadata` 없음)과 경고가 지금과 같다. `chunker_version`은 `session-facts-v2`가 되고, 조각 id는 판을 담아 해시하므로 바뀐다. v1 본문에 하위 줄처럼 생긴 줄이 있어도 지금처럼 잘못된 사실 줄로 센다.

### I2. v2 사실 줄 조각은 같은 줄을 v1 파일에 넣었을 때와 같다
- by: 가정 (brief의 첫 가정)
- area: 사실 색인
- basis: X2, X3, D1, D3

v2 파일의 사실 줄 조각은 같은 줄이 v1 파일의 같은 줄 번호에 있을 때와 문장, 조각 id, `boundary_key`, `parent_key`, 시각, `source_locators`, `section_path`, 임베딩 입력, `chunker_version`이 같다. 다른 것은 `keyword_metadata` 하나뿐이다.

### I3. 하위 줄 값은 조각 문장과 임베딩 입력에 들어가지 않는다
- by: 가정 (기존 사실의 벡터가 바뀌지 않게 한다)
- area: 사실 색인
- basis: X4, D2

종류, 태그, 앵커는 `keyword_metadata`에만 들어간다.

## 5. Decisions

### D1. v2 첨부를 같은 조각기로 색인하고 조각기 판을 `session-facts-v2`로 올린다
- by: 사람 (2026-11-26 spec gate O2 답 "v2로 올리기")
- status: decided
- area: 사실 색인
- basis: X1, X3, X6, X7, X9

`SessionFactsChunker`가 v1과 v2를 함께 받는다. 사실 줄 형식이 같으므로 조각도 v1 규칙대로 만든다. 조각기 판은 `session-facts-v2` 하나로 올린다. 판이 바뀌면 다음 색인에서 모든 파일을 한 번 다시 읽으므로(X6), 이 변경 전에 경고만 남기고 건너뛴 v2 첨부(vault-builder Vault에 1개 있다)도 들어온다. 저장과 순위 계산은 상수 `SESSION_FACTS_VERSION`과 같은지만 보므로(X3) 상수를 바꾸면 따라온다. 다시 읽은 뒤에는 옛 판 행이 남지 않으므로 두 판을 함께 알아볼 코드는 두지 않는다. 사실 조각 id가 바뀌므로 사실 조각의 벡터는 한 번 다시 만든다. 문장과 임베딩 입력은 그대로라 벡터 값은 같다.

### D2. 종류, 개념 태그, 앵커는 `keyword_metadata`에만 넣는다
- by: 사람 (2026-11-26 spec gate O1 답 "키워드 검색만")
- status: decided
- area: 사실 색인
- basis: X4, X9
- depends: D1

v2 교환 조각기가 파일과 명령을 넣는 자리와 같다(X4). 키워드 행에는 들어가지만 조각 문장, 조각 id, 임베딩 입력에는 들어가지 않는다. 그래서 같은 사실 문장의 벡터는 v1이든 v2든 같고, 태그나 경로로 찾는 질의는 키워드 검색에서 그 사실에 닿는다. 꼴은 §4에 적은 대로 `kind: ... concepts: ... files: ... commits: ...`이다.

### D3. 사실 조각의 `source_locators`는 사실 줄 하나만 가리킨다
- by: 사람 (2026-11-26 spec gate 승인, 제안: dispatch가 이 질문을 spec 작성자에게 맡겼다)
- status: decided
- area: 사실 색인
- basis: X2, X5
- depends: D4, I2

brief는 하위 줄까지 넓히는 쪽을 가정했지만 사실 줄 하나로 둔다. 검색 결과는 사실 조각 대신 원래 교환 창을 보여 주고 그 위치는 교환 전체다(X5). 그래서 넓혀도 사용자가 보는 결과는 바뀌지 않는다. 넓히지 않으면 v2 조각이 v1 조각과 같아서(I2) 비교 테스트가 단순해진다. 태그가 필요한 뒤의 작업은 위치를 다시 읽지 않고 D4의 해석기를 쓰면 된다. 조각 id는 위치와 관계없으므로(X2) 나중에 넓혀도 id는 그대로다.

### D4. 사실 해석을 순수 함수 하나로 내놓는다
- by: 사람 (2026-11-26 spec gate 승인, 제안: 뒤의 작업 4c와 앵커가 같은 해석기를 다시 쓴다)
- status: decided
- area: 사실 색인
- basis: X9

`parse_session_facts`가 frontmatter와 본문 줄만 보고 `SessionFact` 목록과 건너뛴 줄 번호를 돌려준다. 파일, 색인, 시계를 건드리지 않는다. `plan()`은 이 결과로 조각과 경고를 만든다. 이번에는 새 저장 표를 만들지 않는다.

### D5. 잘못된 하위 줄은 그 줄만 건너뛰고 파일마다 경고 하나를 남긴다
- by: 사람 (2026-11-26 spec gate 승인, 제안: brief의 하위 줄 가정)
- status: decided
- area: 사실 색인
- basis: X1, X9
- depends: D4

다음 하위 줄은 건너뛴다. 모르는 키, 빈 값, 다섯 값 밖의 `kind`, `:` 앞이나 뒤가 빈 앵커 항목, 소문자 hex 40자나 64자가 아닌 commit, 한 사실 아래 같은 키가 두 번째로 나온 줄, 바로 위에 사실 줄이 없는 줄. 목록 값의 항목 하나가 틀리면 그 하위 줄 전체를 건너뛴다. 사실 자체는 색인한다. 건너뛴 하위 줄이 있으면 파일마다 `session_facts_subline_invalid` 경고 하나에 줄 번호를 모아 적는다. 계약이 말하는 모르는 키 경고도 이 경고에 들어간다. 키 순서는 따지지 않는다. Vault 명령이 이미 형식을 검사하므로 색인은 값을 나누는 데 필요한 만큼만 본다.

### D6. v1, v2가 아닌 판은 지금처럼 경고 하나로 건너뛴다
- by: 사람 (2026-11-26 spec gate 승인, 제안: 계약 §5)
- status: decided
- area: 사실 색인
- basis: X1, X8, X9

경고 문구와 코드 `unknown_session_facts_schema`는 그대로다. 테스트의 모르는 판 예는 `vault-session-facts/v3`로 옮긴다.

### D7. 릴리즈와 PR 없이 현재 branch에 commit만 한다
- by: 사람 (2026-11-26 "릴리즈는 아직 하지 말아줘", "PR은 내가 요청하기 전가지 열지 않는다")
- status: decided
- area: global

작업은 `feat/jh/memory-followups` branch에 commit으로만 남긴다. 버전 태그, 배포, PR은 만들지 않는다.

## 6. Failure and boundary behavior

### F1. 하위 줄의 키를 모르거나 값이 계약 형식에 맞지 않는다
- basis: D5, X9

그 하위 줄만 건너뛴다. 사실 조각은 만들고, 같은 사실의 다른 하위 줄은 그대로 읽는다. 파일마다 `session_facts_subline_invalid` 경고 하나에 줄 번호가 모인다.

### F2. 바로 위에 사실 줄이 없는 하위 줄
- basis: D5

본문 첫 줄의 하위 줄, 빈 줄 다음의 하위 줄, 잘못된 사실 줄 아래의 하위 줄이 여기에 든다. 빈 줄은 사실의 하위 줄 묶음을 끝낸다. 이런 줄은 `session_facts_subline_invalid` 경고에 줄 번호로 들어간다. 잘못된 사실 줄 자체는 지금처럼 `session_facts_line_invalid`에 들어간다.

### F3. v1 첨부에 하위 줄처럼 생긴 줄이 있다
- basis: D1, I1

v1은 하위 줄을 보지 않는다. 그 줄은 지금처럼 잘못된 사실 줄로 세어 `session_facts_line_invalid`에 들어간다.

### F4. 하위 줄이 하나도 없는 v2 사실
- basis: D2, X9

종류, 태그, 앵커가 없는 사실이다. 조각은 v1과 같고 `keyword_metadata`는 `None`이다. 경고는 없다.

### F5. `session_id`가 없는 v2 첨부
- basis: D1, X1

v1과 같은 `session_facts_invalid` 경고 하나를 남기고 조각을 만들지 않는다.

### F6. v1, v2가 아닌 `vault-session-facts/` 판
- basis: D6

조각 없이 `unknown_session_facts_schema` 경고 하나를 남긴다.

### F7. 이 변경 전에 이미 색인한 v2 첨부
- basis: D1, X6

조각기 판이 바뀌므로 다음 색인에서 다시 읽혀 조각이 생긴다. 2026-11-26에 vault-builder Vault에 v2 첨부 1개가 있었다.

## 7. What could be wrong

### R1. 어느 Vault에 이미 v2 첨부가 있을 수 있다
- basis: X6, D1

2026-11-26에 등록 Vault를 찾아보니 vault-builder Vault에 v2 첨부가 1개 있었다. 조각기 판을 올리므로(D1) 다음 색인에서 다시 읽힌다. 대신 모든 Vault 파일을 한 번 다시 읽는 시간이 든다.

### R2. 키워드 토큰 분리가 `repo:path`를 경로 조각으로 나누는지 확인하지 않았다
- basis: X4, D2

키워드 색인의 토큰 규칙을 읽지 않았다. `:`나 `/`에서 나누지 않으면 `cli.py`나 저장소 이름 하나로 질의할 때 사실이 잡히지 않을 수 있다. §8의 키워드 검색 기준이 실제 키워드 색인으로 이를 확인한다.

### R3. 복사한 계약이 vault-builder가 실제로 쓰는 첨부와 다를 수 있다
- basis: X9

계약은 vault-builder main 73ed3a7에서 복사했고 그 쪽 구현(`tools/wiki/lib/session_capture.py`)의 출력은 읽지 않았다. 하위 줄 들여쓰기나 구분자가 다르면 하위 줄이 모두 경고로 빠진다. 사실 줄은 v1과 같으므로 사실 조각은 그래도 만들어진다.

## 8. Acceptance criteria

### A1. v2 사실 조각이 같은 줄의 v1 조각과 같다
- covers: D1, D3, I2, F4
- check: tests/test_session_facts_index.py
- evidence: tests/test_session_facts_index.py `test_v2_fact_chunks_equal_the_v1_chunks_of_the_same_lines` (20 passed)

같은 본문을 v1과 v2 frontmatter로 각각 색인하고 사실 조각의 문장, id, `boundary_key`, `parent_key`, 시각, `source_locators`, `section_path`, 임베딩 입력, `chunker_version`을 비교한다. 하위 줄을 붙인 v2 본문은 사실 줄 번호가 달라지므로 id와 위치는 같은 줄 번호끼리 비교한다. 하위 줄 없는 v2 사실의 `keyword_metadata`는 `None`이다. 경고는 없다.

### A2. 태그, 경로, 저장소 id, commit으로 키워드 검색이 v2 사실에 닿는다
- covers: D2, I3
- check: tests/test_session_facts_index.py
- evidence: tests/test_session_facts_index.py `test_keyword_search_reaches_a_v2_fact_by_tag_path_repo_and_commit` and `test_v2_sub_lines_go_to_keyword_metadata_only

계약 §3 예시 같은 v2 첨부와 part 파일을 색인한다. 개념 태그 하나, 파일 경로 조각(`cli.py`), 저장소 id 조각, commit 값으로 키워드 검색을 하면 그 사실 조각이 키워드 후보에 든다. 같은 조각의 문장과 임베딩 입력에는 하위 줄 값이 없다. `keyword_metadata`는 §4에 적은 꼴과 같다.

### A3. v1 첨부 결과가 그대로다
- covers: I1, F3, F5
- check: tests/test_session_facts_index.py
- evidence: tests/test_session_facts_index.py: existing v1 tests unchanged except the v3 example, plus `test_v1_body_with_sub_lines_counts_them_as_bad_fact_lines` and `test_v2_without_session_id_gives_one_warning

모르는 판 예를 v3로 바꾼 것 말고는 기존 v1 테스트를 고치지 않고 통과한다. 하위 줄처럼 생긴 줄을 넣은 v1 본문은 그 줄을 `session_facts_line_invalid`로 센다. `session_id`가 없는 v2 첨부는 `session_facts_invalid` 경고 하나만 낸다.

### A4. 해석 함수가 사실마다 종류, 태그, 앵커를 돌려준다
- covers: D4
- check: tests/test_session_facts_index.py
- evidence: tests/test_session_facts_index.py `test_parse_session_facts_returns_kind_concepts_and_anchors

계약 §3 예시를 `parse_session_facts`에 넣으면 사실 둘이 나온다. 첫 사실은 종류 `decision`, 태그 둘, 파일 앵커 두 쌍(저장소 id, 경로), commit 앵커 한 쌍이고 둘째 사실은 모두 비었다. 경로에 `:`가 있는 앵커는 첫 `:`에서만 나뉜다. v1 첨부의 사실은 종류, 태그, 앵커가 모두 비었다.

### A5. 잘못된 하위 줄과 떨어진 하위 줄은 경고 하나로 건너뛴다
- covers: D5, F1, F2
- check: tests/test_session_facts_index.py
- evidence: tests/test_session_facts_index.py `test_bad_and_loose_sub_lines_are_skipped_with_one_warning`, now including a repeated key after an invalid first line

모르는 키, 다섯 값 밖의 `kind`, `:` 없는 앵커, hex가 아닌 commit, 같은 키 두 번, 본문 첫 줄의 하위 줄, 빈 줄 다음 하위 줄, 잘못된 사실 줄 아래 하위 줄을 담은 v2 본문을 색인한다. 사실 조각은 모두 만들어지고 맞는 하위 줄 값만 `keyword_metadata`에 들어간다. 경고는 `session_facts_subline_invalid` 하나(와 잘못된 사실 줄 몫의 `session_facts_line_invalid` 하나)이고 건너뛴 줄 번호가 모두 적혀 있다.

### A6. 모르는 판은 경고 하나로 건너뛴다
- covers: D6, F6
- check: tests/test_session_facts_index.py
- evidence: tests/test_session_facts_index.py `test_unknown_facts_version_is_not_indexed_with_one_warning

`vault-session-facts/v3` 첨부는 조각이 없고 `unknown_session_facts_schema` 경고 하나를 낸다.

### A7. 조각기 판이 `session-facts-v2`로 올라 다시 읽는다
- covers: D1, F7
- check: tests/test_session_facts_index.py
- evidence: tests/test_session_facts_index.py `test_version_is_session_facts_v2_and_v1_is_gone`, plus the stored-row and fact-ranking tests in the same file

`SESSION_FACTS_VERSION`이 `session-facts-v2`이고 `CHUNKER_VERSIONS`에 `session-facts-v1`이 없다. 사실 조각의 `chunker_version`이 `session-facts-v2`이고, 저장(사실 날짜 범위)과 순위(사실 키 가중치)가 이 조각을 사실 조각으로 다룬다.

### A8. 저장소 전체 검증이 통과한다
- covers: D1, D2, D4, D5
- check: 수동: 저장소의 전체 검증(lint, type check, 전체 테스트)을 실행한다
- evidence: 수동, with evidence: bake-verify.log at 390df67 reads `4184 passed, 22 skipped, 1 warning in 143.76s`; `ruff check src tests` All checks passed; `mypy src` Success

### A9. 릴리즈와 PR이 없다
- covers: D7
- check: 수동: 작업이 끝난 뒤 새 버전 태그와 이 branch의 PR이 없는지 본다
- evidence: 수동: the person checks there is no new version tag and no PR. `git tag --contains 6c4988b` and `git ls-remote --heads origin feat/jh/memory-followups` both print nothing

## 9. Open decisions

### O1. 사실에 붙은 태그와 경로를 키워드 검색에만 넣을까?
- decides: D2

배경: v2 사실에는 종류, 개념 태그, 파일 경로, commit이 붙는다. 이 값을 어디에 넣느냐에 따라 검색 결과와 재색인 비용이 달라진다.

추천: 키워드 검색에만 넣는다. 태그나 파일 이름으로 찾으면 그 사실이 잡히고, 사실 문장의 벡터는 v1과 같아서 다시 임베딩하지 않아도 된다.

답(2026-11-26 spec gate): "키워드 검색만". D2에 적었다.

다른 답: 임베딩 입력에도 넣으면 뜻이 비슷한 질의에도 더 잘 걸릴 수 있지만 v2 사실 벡터가 v1과 달라지고 경로 문자열이 벡터를 흐릴 수 있다. 아무 데도 넣지 않으면 이번 변경은 사실 줄만 읽고, 태그는 뒤의 개념 사전 작업이 쓸 때까지 검색에 쓰이지 않는다.

### O2. 조각기 판 `session-facts-v1`을 그대로 둘까?
- decides: D1

배경: 조각기 판 문자열이 바뀌면 다음 색인에서 모든 Vault 파일을 한 번 다시 읽는다. 저장과 순위 계산도 이 문자열로 사실 조각을 알아본다.

추천: 그대로 둔다. v1 첨부 결과가 바뀌지 않으므로 다시 읽을 까닭이 없고, 저장과 순위 코드도 손대지 않아도 된다.

다른 답: `session-facts-v2`로 올리면 이미 색인된 v2 첨부(있다면)도 다시 읽히지만, 모든 파일을 한 번 다시 읽고 저장과 순위 코드가 두 판을 함께 알아보도록 고쳐야 한다.

답(2026-11-26 spec gate): "v2로 올리기". D1에 적었다. 다시 읽은 뒤에는 옛 판 행이 남지 않으므로 두 판을 함께 알아볼 코드는 두지 않는다.
