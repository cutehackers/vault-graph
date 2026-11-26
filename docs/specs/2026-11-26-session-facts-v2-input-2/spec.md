# 사실 작업기의 세션 사실 입력 v2

<!-- bake: index -->
| ID | title | status | relations | covered by | area | hash | tasks |
|---|---|---|---|---|---|---|---|
| I1 | 앵커는 LLM 답에서 오지 않는다 |  | basis X10, D3, D6 | A1 | 사실 입력 | 6b94f605 | 3-worker-input-v2.md |
| I2 | 보내는 앵커는 모두 계약 §2 형식을 지킨다 |  | basis X10, D3, D4, D6 | A2 | 사실 입력 | e983d752 | 2-fact-anchors.md |
| I3 | 확인하지 못한 commit은 보내지 않는다 |  | basis X10, D6 | A5 | 사실 입력 | 316db679 | 2-fact-anchors.md |
| I4 | `/1`로 다시 보내는 입력은 지금 작업기가 만드는 입력과 같다 |  | basis X1, X7, D2 | A6 | 사실 입력 | a6c7b5e4 | 3-worker-input-v2.md |
| D1 | `/2` 입력에 종류와 앵커만 담고 개념 태그는 아직 보내지 않는다 | decided | basis X8, X10, X11 | A1, A11, A12 | global | 734e2620 | 3-worker-input-v2.md |
| D2 | 옛 Vault가 `/2`를 `bad_input`으로 거부하면 같은 사실을 `/1`로 한 번 더 보낸다 | decided | basis X5, X7, X8, X11, I4; depends D1 | A6, A13 | 사실 입력 | 76ea1446 | 3-worker-input-v2.md |
| D3 | 파일 앵커는 교환 메타 `files=`의 경로마다 그 파일의 git root에서 만든다 | proposed | basis X10, X12, X15; depends D4 | A1, A2, A12 | 사실 입력 | 3eaca026 | 2-fact-anchors.md |
| D4 | 저장소 id는 `origin`의 `host/owner/name`이고, 없으면 git root 폴더 이름이다 | proposed | basis X10, X14, X16, X17; depends D5 | A3, A12, A13 | 사실 입력 | ad6c2dbb | 2-fact-anchors.md |
| D5 | SSH remote의 호스트 별명은 `ssh -G <host>`의 `hostname`으로 푼다 | decided | basis X14, X16 | A4, A13 | 사실 입력 | bc6865fd | 2-fact-anchors.md |
| D6 | commit 앵커는 교환 문장의 hex 토큰을 그 교환의 저장소마다 확인해 만든다 | decided | basis X10, X13, X15; depends D3, D4 | A5, A12 | 사실 입력 | 41f44740 | 2-fact-anchors.md |
| D7 | 한 교환에서 나온 사실은 모두 그 교환의 앵커를 똑같이 받는다 | proposed | basis X10, I1; depends D3, D6 | A1 | 사실 입력 | bca5059d | 3-worker-input-v2.md |
| D8 | 종류는 추출기가 여섯 값 중 하나로 꼭 답하고, `other`는 보내지 않는다 | proposed | basis X3, X4, X6, X10 | A8, A9, A12 | 사실 입력 | 439efae7 | 1-extractor-kind.md |
| D9 | 앵커는 보내기 직전에 만들고 캐시하지 않으며, git이 실패해도 job은 계속한다 | proposed | basis X4, X15, I1; depends D3, D6 | A10, A12 | 사실 입력 | 650b3565 | 2-fact-anchors.md |
| D10 | 릴리즈와 PR 없이 현재 branch에 commit만 한다 | decided |  | A14 | global | bec3c7cc | 3-worker-input-v2.md |
| D11 | `/2`의 새 칸 때문에 날 수 있는 거부는 `/1`로 한 번 더 보낸다 | proposed | basis X5, X10, I2, I4; depends D2 | A7, A12 | 사실 입력 | 99037632 | 3-worker-input-v2.md |
| F1 | 옛 Vault가 `/2` 입력을 `bad_input`으로 거부한다 |  | basis D2, X7 | A6 |  | 931b40ab | 3-worker-input-v2.md |
| F2 | `/1`로 다시 보낸 입력도 거부된다 |  | basis D2, D11 | A6 |  | 00abe6cf | 3-worker-input-v2.md |
| F3 | `/2` 입력이 `bad_kind`, `bad_concept`, `bad_anchor`, `secret`으로 거부된다 |  | basis D11, I2 | A7 |  | 2da420a7 | 3-worker-input-v2.md |
| F4 | `files=`의 파일이 디스크에 없다 |  | basis D3, X12, X13 | A2 |  | 087c9e9c | 2-fact-anchors.md |
| F5 | `files=`의 파일이 git 저장소 밖에 있다 |  | basis D3, X10, X12 | A2 |  | dda4fbc9 | 2-fact-anchors.md |
| F6 | 저장소 안 파일이지만 경로가 계약 규칙에 맞지 않는다 |  | basis D3, I2 | A2 |  | 6d473033 | 2-fact-anchors.md |
| F7 | `origin`이 없거나 로컬 경로이거나 id 형식에 맞지 않는다 |  | basis D4 | A3 |  | 15042e45 | 2-fact-anchors.md |
| F8 | `ssh -G`가 없거나 실패하거나 `hostname` 줄이 없다 |  | basis D5 | A4 |  | 647162d0 | 2-fact-anchors.md |
| F9 | git이 없거나 git 명령이 실패하거나 5초를 넘긴다 |  | basis D9 | A10 |  | daaebad3 | 2-fact-anchors.md |
| F10 | hex 토큰이 commit이 아니거나 여러 객체에 걸린다 |  | basis D6, I3 | A5 |  | 7809f7bd | 2-fact-anchors.md |
| F11 | 교환의 파일이 32개, 확인된 commit이 16개를 넘는다 |  | basis D3, D6, X10 | A2, A5 |  | 84b3d2fb | 2-fact-anchors.md |
| F12 | 추출기가 여섯 값 밖의 `kind`를 답하거나 `kind`를 빠뜨린다 |  | basis D8, X3 | A8 |  | cb7b58af | 1-extractor-kind.md |
| F13 | 캐시에 판 1 항목만 있다 |  | basis D8, X4 | A9 |  | 90733a6c | 3-worker-input-v2.md |
| F14 | 교환에 파일도 확인된 commit도 없다 |  | basis D1, D7 | A11 |  | 29b50c62 | 3-worker-input-v2.md |
| F15 | part에 `cwd`가 없거나 그 폴더가 지워졌다 |  | basis D6, X13 | A5 |  | ff2fce5c | 2-fact-anchors.md |
| R1 | vault-builder main의 `/2` 세부 검사가 이 작업기 입력과 맞는지 실제로 돌려 보지 않았다 |  | basis X9, D2 |  |  | 92a47427 |  |
| R2 | 파일 경로나 저장소 id가 Vault 가림 규칙에 걸릴 수 있다 |  | basis X10, D11 |  |  | 03547596 |  |
| R3 | 캐시 판을 올리면 남은 job이 다시 추출된다 |  | basis X4, D8 |  |  | 4bb004ec |  |
| R4 | 작은 모델이 종류를 잘못 붙일 수 있다 |  | basis D8 |  |  | b2004350 |  |
| R5 | `ssh -G`가 SSH 설정의 `Match exec` 명령을 돌릴 수 있다 |  | basis D5 |  |  | 188e1785 |  |
| R6 | `git cat-file --batch-check`가 여러 commit에 걸리는 짧은 토큰을 어떻게 적는지 시험하지 않았다 |  | basis D6, X15 |  |  | bc0531c3 |  |
| R7 | 뒤의 코드 색인이 저장소를 다른 규칙으로 부를 수 있다 |  | basis D4, D5, X8 |  |  | ef1648bf |  |
| A1 | git 저장소 파일을 건드린 교환의 사실이 `/2` 입력으로 저장소 id, 상대 경로, 종류를 달고 나간다 |  | covers D1, D3, D7, I1 |  |  | 9fb53d92 | 3-worker-input-v2.md |
| A2 | 쓸 수 없는 파일은 그 파일만 빠지고 남은 앵커는 계약 형식을 지킨다 |  | covers D3, I2, F4, F5, F6, F11 |  |  | 7438f119 | 2-fact-anchors.md |
| A3 | 저장소 id는 remote 꼴과 관계없이 같고, remote가 없으면 폴더 이름이다 |  | covers D4, F7 |  |  | a10c5af1 | 2-fact-anchors.md |
| A4 | SSH 호스트 별명을 풀고, 못 풀면 적힌 호스트를 쓴다 |  | covers D5, F8 |  |  | 9cc4993d | 2-fact-anchors.md |
| A5 | 확인된 commit만 전체 SHA로 나가고 짧은 토큰은 풀린다 |  | covers D6, I3, F10, F11, F15 |  |  | 2487d5fb | 2-fact-anchors.md |
| A6 | 옛 Vault가 `/2`를 거부하면 같은 사실이 `/1`로 다시 나간다 |  | covers D2, I4, F1, F2 |  |  | 337d15bd | 3-worker-input-v2.md |
| A7 | 새 칸 때문에 난 거부도 `/1`로 다시 보낸다 |  | covers D11, F3 |  |  | 766100ff | 3-worker-input-v2.md |
| A8 | 추출기가 종류를 받고 `other`는 종류 없음이 된다 |  | covers D8, F12 |  |  | 5e6b1ed3 | 1-extractor-kind.md |
| A9 | 캐시 판이 2이고 항목이 종류를 담는다 |  | covers D8, F13 |  |  | 5fff7ee8 | 3-worker-input-v2.md |
| A10 | git이 실패해도 job은 앵커 없이 끝나고 앵커는 캐시에 없다 |  | covers D9, F9 |  |  | 679ce762 | 2-fact-anchors.md, 3-worker-input-v2.md |
| A11 | 앵커도 종류도 없는 사실은 세 키만 보낸다 |  | covers D1, F14 |  |  | daa0944e | 3-worker-input-v2.md |
| A12 | 저장소 전체 검증이 통과한다 |  | covers D1, D3, D4, D6, D8, D9, D11 |  |  | b5e25720 | 3-worker-input-v2.md |
| A13 | 실제 Vault 도구로 이 저장소 세션 part의 첨부를 쓴다 |  | covers D2, D4, D5 |  |  | 8fdcb7d2 | 3-worker-input-v2.md |
| A14 | 릴리즈와 PR이 없다 |  | covers D10 |  |  | ba87b61c | 3-worker-input-v2.md |
| O1 | 개념 태그 없이 종류와 앵커만 먼저 보낼까? |  | decides D1 |  |  | fb1d1cf4 |  |
| O2 | 설치된 Vault가 `/2`를 모르면 `/1`로 다시 보낼까? |  | decides D2 |  |  | 4a4c32a9 |  |
| O3 | SSH 호스트 별명을 실제 호스트로 풀까? |  | decides D5 |  |  | ddabb182 |  |
| O4 | 세션에 적힌 짧은 commit 해시도 앵커로 받을까? |  | decides D6 |  |  | 415c34bb |  |
| X1 | 작업기는 `/1` 입력에 날짜, 문장, 교환 id만 담아 보낸다 |  |  |  |  | 48774635 |  |
| X2 | 교환 메타에서 id, 시작 시각, `tools=`만 읽고 `files=`는 읽지 않는다 |  |  |  |  | 4e6f0f22 |  |
| X3 | 추출기 답 형식은 정확히 세 키이고 두 추출기가 같이 쓴다 |  |  |  |  | 6436c06a |  |
| X4 | 캐시 키에 schema 판이 들어가고 항목에는 문장과 날짜만 있다 |  |  |  |  | 96193ea0 |  |
| X5 | Vault 명령 결과에 따라 작업을 닫거나 남긴다 |  |  |  |  | 3cdbeccd |  |
| X6 | `ExtractedFact`는 문장, 날짜, 교환 id 세 칸이다 |  |  |  |  | fdfe8252 |  |
| X12 | 교환 메타 `files=`는 URL 인코딩한 절대 경로를 쉼표로 잇는다 |  |  |  |  | 065ab88c |  |
| X13 | part frontmatter에 세션의 작업 폴더 `cwd`가 있다 |  |  |  |  | b911b526 |  |
| X14 | `normalize_remote`는 호스트 remote를 `host/path`로, 로컬 remote를 절대 경로로 바꾼다 |  |  |  |  | b3e75113 |  |
| X15 | `run_git`은 git 명령 하나를 돌리고 실패하면 None을 돌려준다 |  |  |  |  | 7409781e |  |
| X16 | 이 저장소의 `origin` 호스트는 SSH 설정 별명이다 |  |  |  |  | 15e9e4c7 |  |
| X17 | 작업기 쪽 adapter는 이미 vault map 모듈을 가져다 쓴다 |  |  |  |  | 8f857aa1 |  |
| X7 | 설치된 Vault는 `/1`만 알고 다른 입력 판은 `bad_input`으로 거부한다 |  |  |  |  | 7e2dabd4 |  |
| X8 | 첨부가 이미 있으면 검사 없이 `exists`를 돌려준다 |  |  |  |  | 8ea4f59a |  |
| X9 | vault-builder main 73ed3a7은 `/1`과 `/2`를 모두 받는다 |  |  |  |  | fa116bfd |  |
| X10 | 계약 v2의 입력 규칙과 이유 코드 |  |  |  |  | 0da6274c |  |
| X11 | vault-builder 릴리즈는 막혀 있고 backfill은 릴리즈 뒤에 한다 |  |  |  |  | 81bb3b47 |  |
<!-- bake: index end -->

## 1. Problem

사실 작업기는 지금 Vault 명령 `sessions attach-facts`에 `vault-session-facts-input/1`만 보낸다. 사실마다 날짜, 문장, 교환 id 세 칸뿐이다(research X1). 그래서 앞 변경(spec `2026-11-26-session-facts-v2-index`)으로 색인이 v2 첨부의 종류와 앵커를 키워드 검색에 넣을 수 있게 됐어도, 작업기가 만드는 첨부에는 그 값이 하나도 없다.

막히는 곳은 세 군데다.

- 추출기 답 형식이 정확히 `text`, `date`, `exchange_id`만 받는다. 종류를 받을 칸이 없고 캐시 항목도 문장과 날짜만 담는다(research X3, X4).
- 작업기가 교환 메타의 `files=`를 읽지 않고 part의 `cwd`도 버린다(research X2). 파일 앵커와 commit 앵커를 만들 재료가 작업기 안에 없다.
- 계약은 저장소 id를 vault-graph가 git에서 정하라고 하지만(research X10) 그 규칙을 구현한 코드가 없다. remote를 `host/path`로 바꾸는 함수는 vault map 비교용으로만 있다(research X14).

시간 문제도 있다. Vault 명령은 첨부가 이미 있으면 검사 없이 `exists`를 돌려준다(research X8). 그래서 지금 `/1`로 쓰는 part는 나중에 종류와 앵커를 받을 길이 없다. 한편 설치된 Vault는 `/2`를 `bad_input`으로 거부하고(research X7) vault-builder 릴리즈는 막혀 있다(research X11).

확인 방법: a53039c에서 작업기, 두 추출기, 캐시, Vault 명령 adapter, `normalize_remote`, `run_git`을 읽었다. 설치된 Vault 도구와 vault-graph Vault의 실제 part 파일도 읽었다. 근거 줄은 `research/current-worker.md`, `research/vault-command.md`, `research/git-and-paths.md`에 있다.

부모는 `docs/TODO.md`의 후속2와 spec `2026-11-25-memory-intent-layers` §4.3 3c, 4a, 4b다. 계약은 `docs/contracts/vault-session-facts-v2.md`다.

## 2. Intent

사용자는 2026-11-26에 "후속2 시작"이라고 했다. 후속2는 작업기가 `vault-session-facts-input/2`를 보내 사실에 종류와 코드 앵커를 붙이는 일이다. 사용자는 앵커마다 저장소 칸을 두라고 했다("저장소 칸 추가"). 여러 저장소를 오가는 세션에서도 파일 경로가 어느 저장소 것인지 알 수 있어야 하기 때문이다. 개념 태그는 결정필요1 옵션1B("옵션1B로")대로 씨앗 개념 사전에서 고르게 하기로 했고, 그 사전은 아직 없다.

[가정] 바뀐 뒤에는 git 저장소 안 파일을 건드린 교환에서 나온 사실이 저장소 id, 그 저장소 기준 경로, 실제로 있는 commit을 달고 Vault에 들어가야 한다. 앵커는 LLM 답이 아니라 part와 디스크에서 결정적으로 만들어야 한다. 계약이 그렇게 정했고, 앵커가 틀리면 검색이 엉뚱한 코드로 이어지기 때문이다.

[가정] 설치된 Vault가 `/2`를 모르는 동안에도 새 세션의 사실은 검색에 들어가야 한다. 어느 쪽으로 처리할지는 O2에서 정한다.

릴리즈는 하지 않고 PR은 사용자가 요청할 때까지 열지 않는다.

## 3. Non-goals

- 개념 사전과 개념 태그 고르기(결정필요1 옵션1B). 사전을 만드는 일, 시범 추출, `vg review` 인증, 교환마다 가까운 개념 20개 고르기는 따로 한다.
- 심볼 앵커(`anchors.symbols`, 후속6).
- backfill(후속3)과 vault-builder 릴리즈, 설치 Vault 갱신(후속5).
- 이미 쓴 `/1` 첨부를 `/2`로 바꾸기. Vault 명령은 있는 첨부를 바꾸지 않는다.
- 색인 쪽 변경. v2 첨부 읽기는 앞 spec에서 끝났다.
- 계약 문서 고치기. 이번 변경은 계약 v2를 그대로 따른다.
- vault map의 remote 비교 규칙 바꾸기.
- 릴리즈와 PR.

## 4. Design

작업기는 추출(캐시 포함)까지 지금처럼 하고, Vault에 보내기 직전에 part와 디스크에서 앵커를 만든다. 종류는 추출기 답에서 오고 캐시에 남는다. 앵커는 캐시하지 않는다.

바꾸는 파일과 심볼:

- `adapters/fact_extractor.py`: `ExtractedFact`에 `kind: str | None = None`을 더한다.
- `adapters/claude_fact_extractor.py`: `FACTS_SCHEMA` 사실 항목에 필수 `kind`(여섯 값 enum)를 더하고, `_PROMPT_HEAD`에 종류 정의를 넣고, `parse_facts_answer`가 네 키를 본다(D8). llama-server 추출기는 같은 schema와 해석 함수를 쓰므로 코드는 그대로다.
- `adapters/fact_cache.py`: `FACT_SCHEMA_VERSION`을 2로 올리고 `CachedFact`에 `kind: str | None`을 더한다. 항목의 사실은 `{"text", "date", "kind"}`다.
- `adapters/fact_worker.py`: `_Exchange`에 `files: tuple[str, ...]`(메타 `files=`를 `,`로 나누고 항목마다 `unquote`), `_Part`에 `cwd: str | None`을 더한다. `_attach`는 `/2` 입력을 만들고, 거부되면 D2, D11대로 `/1`로 한 번 더 보낸다.
- `adapters/vault_attach_facts_cli.py`: `ATTACH_FACTS_INPUT_SCHEMA`를 `ATTACH_FACTS_INPUT_SCHEMA_V1`, `ATTACH_FACTS_INPUT_SCHEMA_V2` 두 상수로 나눈다.
- 새 모듈 `adapters/fact_anchors.py`: 앵커를 만든다. `exchange_anchors(files: Sequence[str], text: str, cwd: str | None, git: GitProbe) -> FactAnchors`, `repo_id(root: Path, *, ssh_hostname: Callable[[str], str | None]) -> str | None`, `commit_candidates(text: str) -> list[str]`. `GitProbe`는 job 하나 동안 폴더별 git root, root별 저장소 id, root별 commit 확인 결과를 기억한다. `FactAnchors`는 `files: tuple[tuple[str, str], ...]`, `commits: tuple[tuple[str, str], ...]`다.
- `operation/scope/git_command.py`: `run_git(folder, *arguments, timeout_s=None, stdin: str | None = None)`. commit 확인을 git 한 번에 하려고 표준 입력을 받는다(D6).

보내는 `/2` 사실 하나는 `date`, `text`, `exchange_id` 다음에 값이 있을 때만 `kind`, `anchors`를 둔다. `anchors` 안에는 빈 목록을 쓰지 않고, 둘 다 비면 `anchors` 자체를 뺀다. `concepts`는 보내지 않는다(D1).

`/1`로 다시 보낼 때는 같은 사실에서 `date`, `text`, `exchange_id`만 남긴다. 다시 보냈다는 사실은 job 결과의 `message`에 남긴다.

### I1. 앵커는 LLM 답에서 오지 않는다
- by: 가정 (계약 §2 "anchors는 LLM에 맡기지 않는다"를 따른다)
- area: 사실 입력
- basis: X10, D3, D6

추출기 schema와 프롬프트에는 파일, 저장소, commit 칸이 없다. 앵커는 교환 메타 `files=`, 교환 문장, part `cwd`, 디스크의 git 저장소에서만 만든다. 같은 part와 같은 디스크 상태면 같은 앵커가 나온다.

### I2. 보내는 앵커는 모두 계약 §2 형식을 지킨다
- by: 가정 (Vault가 작업기 입력을 `bad_anchor`로 거부하지 않게 한다)
- area: 사실 입력
- basis: X10, D3, D4, D6

저장소 id 형식(1~128자, 조각 규칙), 경로 규칙(1~300자, 금지 문자와 조각), commit 형식(소문자 hex 40자나 64자), 개수 상한(파일 32, commit 16), 같은 쌍 중복 없음을 작업기가 보내기 전에 지킨다. 규칙에 맞지 않는 항목은 그 항목만 뺀다.

### I3. 확인하지 못한 commit은 보내지 않는다
- by: 사람 (brief 성공 조건 "an unverified commit is never sent")
- area: 사실 입력
- basis: X10, D6

commit 앵커의 `commit`은 그 `repo`의 git root에서 commit 객체로 확인된 전체 SHA다. 어느 저장소에서도 확인되지 않은 토큰, 여러 commit에 걸리는 짧은 토큰은 보내지 않는다.

### I4. `/1`로 다시 보내는 입력은 지금 작업기가 만드는 입력과 같다
- by: 가정 (옛 Vault가 지금처럼 받아야 한다)
- area: 사실 입력
- basis: X1, X7, D2

같은 사실 목록이면 `/1` 입력의 최상위 키와 사실 키(`date`, `text`, `exchange_id`)가 이 변경 전과 같다. `kind`와 앵커는 들어가지 않는다.

## 5. Decisions

### D1. `/2` 입력에 종류와 앵커만 담고 개념 태그는 아직 보내지 않는다
- by: 사람 (2026-11-26 spec gate O1 답 "태그 없이")
- status: decided
- area: global
- basis: X8, X10, X11

사실마다 `kind`와 `anchors`를 보내고 `concepts`는 보내지 않는다. 옵션1B는 개념을 씨앗 사전의 후보에서 고르게 하는데 사전이 아직 없다. 지금 자유 태그를 쓰면 사전과 맞지 않는 태그가 첨부에 영원히 남는다(X8). 대신 사전이 생기기 전에 쓰는 part는 개념 태그를 받지 못한다. 값이 없는 사실은 `kind`나 `anchors` 키를 빼고, 둘 다 없으면 세 키만 보낸다.

### D2. 옛 Vault가 `/2`를 `bad_input`으로 거부하면 같은 사실을 `/1`로 한 번 더 보낸다
- by: 사람 (2026-11-26 spec gate O2 답 "/1로 다시 보냄")
- status: decided
- area: 사실 입력
- basis: X5, X7, X8, X11, I4
- depends: D1

`/2` 보내기가 `rejected`(`bad_input`)로 끝나면 같은 사실을 `/1` 입력으로 곧바로 다시 보낸다. 그 결과(`written`, `exists`, `rejected` 등)를 지금 규칙대로 처리한다. 한 실행 안에서 어느 Vault root가 `/2`를 `bad_input`으로 거부했으면, 그 실행의 다음 job은 그 Vault에 처음부터 `/1`을 보낸다. 다시 보낸 job의 결과 `message`에는 `vault rejected input/2 with bad_input; sent input/1`을 남긴다.

릴리즈(후속5)가 언제 될지 모르므로 새 세션의 사실이 검색에 바로 들어가는 쪽을 고른다. 이렇게 쓴 part는 첨부가 바뀌지 않으므로(X8) 나중에도 종류와 앵커를 받지 못한다. 작업기 버그로 `/2` 입력이 틀려도 `bad_input`이 나오므로 그 버그가 `/1` 첨부 뒤에 숨는다. 테스트로 이를 막는다.

### D3. 파일 앵커는 교환 메타 `files=`의 경로마다 그 파일의 git root에서 만든다
- by: 사람 (2026-11-26 "저장소 칸 추가"), 가정 (brief의 앵커 가정)
- status: proposed
- area: 사실 입력
- basis: X10, X12, X15
- depends: D4

`files=`의 절대 경로를 순서대로 본다. 파일이 디스크에 일반 파일로 있어야 한다. 그 파일의 폴더에서 `git rev-parse --show-toplevel`로 git root를 찾고, 파일 경로와 root를 둘 다 실제 경로(symlink 풀기)로 바꾼 뒤 root 기준 POSIX 상대 경로를 만든다. 경로가 root 밖이거나 계약 경로 규칙에 맞지 않으면 뺀다. 저장소 id는 D4로 정하고, 못 정하면 그 파일을 뺀다. 같은 (저장소 id, 경로) 쌍은 처음 것만 남기고 32개에서 멈춘다.

파일 자체가 있어야 한다고 정한 까닭: 지워진 worktree 안 파일을 가장 가까운 폴더에서 찾으면 바깥 저장소의 `.worktrees/<이름>/...` 경로가 나와 틀린 앵커가 된다. 세션 안에서 지운 파일은 앵커를 잃는다.

### D4. 저장소 id는 `origin`의 `host/owner/name`이고, 없으면 git root 폴더 이름이다
- by: 가정 (계약 §2 권장 규칙)
- status: proposed
- area: 사실 입력
- basis: X10, X14, X16, X17
- depends: D5

git root의 `origin_url`을 `normalize_remote`로 바꾼다. 결과가 호스트 꼴(절대 경로가 아님)이면 호스트를 D5로 풀고, 전체를 소문자로 바꾸고 `.git`을 뗀다. 이 값이 계약 저장소 id 형식에 맞으면 쓴다. `origin`이 없거나, 로컬 경로나 `file://`이거나, 형식에 맞지 않으면 git root 폴더 이름을 그대로 쓴다. 폴더 이름도 형식에 맞지 않으면 그 저장소의 앵커는 만들지 않는다.

worktree는 원래 저장소와 `origin` 설정을 같이 쓰므로 같은 id가 나온다. 이 규칙은 `repo_id` 함수 하나에 두어 뒤의 코드 색인(4a)이 같은 함수를 쓸 수 있게 한다.

### D5. SSH remote의 호스트 별명은 `ssh -G <host>`의 `hostname`으로 푼다
- by: 사람 (2026-11-26 spec gate O3 답 "실제 호스트로")
- status: decided
- area: 사실 입력
- basis: X14, X16

`origin`이 scp 꼴이거나 `ssh://` URL이면 `ssh -G <host>`를 5초 제한으로 한 번 돌려 출력의 `hostname <값>` 줄을 호스트로 쓴다. 명령이 없거나 실패하거나 시간이 넘거나 그 줄이 없으면 적힌 호스트를 쓴다. `https://` remote는 풀지 않는다. 결과는 job 하나 동안 호스트별로 기억한다.

이렇게 하면 `me.github.com`이 `github.com`이 되어 계약 예시, 다른 기계, 다른 사람의 같은 저장소와 id가 같다. 저장소 id는 첨부에 영원히 남으므로 처음부터 같은 값이 나오게 한다. 대신 id가 작업기를 돌리는 기계의 SSH 설정에 따라 달라진다.

### D6. commit 앵커는 교환 문장의 hex 토큰을 그 교환의 저장소마다 확인해 만든다
- by: 사람 (2026-11-26 spec gate O4 답 "전체 SHA로 풀기")
- status: decided
- area: 사실 입력
- basis: X10, X13, X15
- depends: D3, D4

후보 토큰: part에 적힌 교환 문장 전체(사용자, assistant, 도구 호출 줄)에서 소문자 hex 7~40자나 64자인 낱말. a-f 글자와 숫자를 하나 이상씩 담아야 하고, 앞뒤가 영문자, 숫자, `_`, `-`가 아니어야 한다(UUID 조각과 이어진 낱말을 거른다). 처음 나온 순서로 중복 없이 256개까지 본다.

확인할 저장소: 그 교환의 파일 앵커 저장소(D3 순서), 다음에 part `cwd`의 git root. 저장소마다 `git cat-file --batch-check`를 한 번 돌려 `<토큰>^{commit}`을 표준 입력으로 넘기고, commit으로 풀린 줄의 전체 SHA만 받는다. 없거나 여러 객체에 걸리는 토큰은 버린다. 계약의 `cat-file -e <sha>^{commit}`과 같은 검사를 git 한 번으로 한다. 같은 (저장소 id, SHA) 쌍은 처음 것만 남기고 16개에서 멈춘다.

### D7. 한 교환에서 나온 사실은 모두 그 교환의 앵커를 똑같이 받는다
- by: 가정 (brief의 둘째 가정)
- status: proposed
- area: 사실 입력
- basis: X10, I1
- depends: D3, D6

계약은 앵커를 교환 메타와 교환 문장에 묶고 LLM이 고르지 않게 한다. 그래서 사실마다 어느 파일이 관련 있는지 가려내지 않는다. 앵커는 교환마다 한 번 만들고 그 교환의 사실 모두에 붙인다. 파일이 많은 교환에서는 관련 없는 사실에도 경로가 붙지만, 색인은 앵커를 키워드 검색에만 쓰므로 벡터 검색 결과는 바뀌지 않는다.

### D8. 종류는 추출기가 여섯 값 중 하나로 꼭 답하고, `other`는 보내지 않는다
- by: 가정 (brief의 종류 가정, 필수와 선택 중 필수를 골랐다)
- status: proposed
- area: 사실 입력
- basis: X3, X4, X6, X10

`FACTS_SCHEMA` 사실 항목에 필수 `kind`를 더한다. 값은 `decision`, `change`, `problem`, `preference`, `question`, `other` 중 하나다. 프롬프트에 다섯 종류의 뜻을 한 줄씩 적고, 어디에도 맞지 않으면 `other`를 쓰라고 한다. `parse_facts_answer`는 네 키를 정확히 요구하고, 여섯 값 밖의 `kind`는 `FactOutputInvalid`다. `other`는 `ExtractedFact.kind`와 캐시에 `None`으로 들어가고 `/2` 입력에서 `kind`를 뺀다.

필수로 둔 까닭: 선택 키로 두면 모델이 빼먹어도 schema가 막지 못한다(재 보지는 않았다). 필수로 두면 해석 규칙이 지금처럼 "정확히 이 키들"로 단순하다. `other`를 둔 까닭: 다섯 값만 강제하면 맞지 않는 사실에도 틀린 종류가 붙는다.

`FACT_SCHEMA_VERSION`을 2로 올린다. 판 1 항목은 모두 빗나가 다시 추출한다(X4).

### D9. 앵커는 보내기 직전에 만들고 캐시하지 않으며, git이 실패해도 job은 계속한다
- by: 가정 (brief "Anchors are not cached")
- status: proposed
- area: 사실 입력
- basis: X4, X15, I1
- depends: D3, D6

캐시 키는 교환 문장 해시라서 같은 문장이 다른 part, 다른 저장소 상태에서 다시 나올 수 있다. 그래서 앵커는 캐시에 넣지 않고 `_attach` 직전에 part와 디스크에서 만든다. git 명령마다 5초 제한을 둔다. git이 없거나, 실패하거나, 시간이 넘으면 그 폴더나 저장소의 앵커만 빠지고 job은 앵커 없이 계속한다. 앵커 때문에 job이 실패하거나 다시 시도되는 일은 없다. `GitProbe`가 job 하나 동안 결과를 기억하므로 같은 폴더나 저장소에 git을 두 번 돌리지 않는다.

### D10. 릴리즈와 PR 없이 현재 branch에 commit만 한다
- by: 사람 (brief "No release, no PR until asked", "릴리즈는 아직 하지 말아줘")
- status: decided
- area: global

작업은 `feat/jh/memory-followups` branch에 commit으로만 남긴다. 새 branch, 버전 태그, 배포, PR은 만들지 않는다.

### D11. `/2`의 새 칸 때문에 날 수 있는 거부는 `/1`로 한 번 더 보낸다
- by: 가정 (앵커 하나 때문에 part의 사실을 모두 잃지 않게 한다)
- status: proposed
- area: 사실 입력
- basis: X5, X10, I2, I4
- depends: D2

`/2` 보내기가 `bad_kind`, `bad_concept`, `bad_anchor`, `secret`으로 거부되면 같은 사실을 `/1`로 한 번 더 보낸다. 이 코드들은 `kind`, 개념, 앵커 값에서도 나온다. 특히 파일 경로나 저장소 id가 Vault 가림 규칙에 걸리면 `secret`이 난다. `/1`도 거부되면(예: 사실 문장의 `secret`) 지금처럼 `attach_rejected`로 닫는다. 결과 `message`에는 `/2` 거부 코드와 `/1`로 다시 보냈다는 것을 남긴다. 작업기가 앵커 형식을 미리 지키므로(I2) `bad_anchor`는 버그일 때만 나온다.

## 6. Failure and boundary behavior

### F1. 옛 Vault가 `/2` 입력을 `bad_input`으로 거부한다
- basis: D2, X7

같은 사실을 `/1`로 다시 보내고 그 결과대로 job을 끝낸다. 같은 실행의 다음 job은 그 Vault에 `/1`부터 보낸다. job 결과 `message`에 다시 보냈다고 적힌다.

### F2. `/1`로 다시 보낸 입력도 거부된다
- basis: D2, D11

다시 보내는 것은 한 번뿐이다. `/1`의 거부 코드로 지금처럼 `attach_rejected`를 남기고 job을 닫는다.

### F3. `/2` 입력이 `bad_kind`, `bad_concept`, `bad_anchor`, `secret`으로 거부된다
- basis: D11, I2

같은 사실을 `/1`로 한 번 다시 보낸다. 이 경우 그 Vault를 `/2`를 모르는 Vault로 기억하지 않는다. 다음 job은 다시 `/2`부터 보낸다.

### F4. `files=`의 파일이 디스크에 없다
- basis: D3, X12, X13

지워진 worktree 안 파일, 세션에서 지운 파일이 여기에 든다. 그 파일은 앵커에서 빠진다. 가장 가까운 폴더에서 바깥 저장소를 찾지 않는다.

### F5. `files=`의 파일이 git 저장소 밖에 있다
- basis: D3, X10, X12

`$HOME/.bake/...` 같은 파일이다. `git rev-parse --show-toplevel`이 실패하므로 앵커에서 빠진다.

### F6. 저장소 안 파일이지만 경로가 계약 규칙에 맞지 않는다
- basis: D3, I2

쉼표, `\`, 제어 문자, 앞뒤 공백이 있는 경로, 300자를 넘는 경로, symlink를 푼 뒤 root 밖으로 나가는 경로다. 그 파일만 빠진다.

### F7. `origin`이 없거나 로컬 경로이거나 id 형식에 맞지 않는다
- basis: D4

git root 폴더 이름을 저장소 id로 쓴다. 폴더 이름도 형식에 맞지 않으면(공백, 한글 등) 그 저장소의 파일 앵커와 commit 앵커를 만들지 않는다.

### F8. `ssh -G`가 없거나 실패하거나 `hostname` 줄이 없다
- basis: D5

remote에 적힌 호스트를 그대로 쓴다. job은 계속한다.

### F9. git이 없거나 git 명령이 실패하거나 5초를 넘긴다
- basis: D9

그 폴더나 저장소에서 나올 앵커만 빠진다. job은 앵커가 적거나 없는 채로 Vault에 보낸다. 실패나 다시 시도로 남지 않는다.

### F10. hex 토큰이 commit이 아니거나 여러 객체에 걸린다
- basis: D6, I3

UUID 조각, 파일 sha256, 다른 저장소의 commit, 짧아서 여러 commit에 걸리는 토큰이다. 확인되지 않으므로 보내지 않는다. 숫자만 있거나 글자만 있는 낱말은 후보도 되지 않는다.

### F11. 교환의 파일이 32개, 확인된 commit이 16개를 넘는다
- basis: D3, D6, X10

순서대로 앞의 32개, 16개만 보내고 나머지는 버린다. 경고는 남기지 않는다.

### F12. 추출기가 여섯 값 밖의 `kind`를 답하거나 `kind`를 빠뜨린다
- basis: D8, X3

`FactOutputInvalid`로 지금처럼 `extractor_output_invalid`를 남기고 30분 뒤 다시 한다.

### F13. 캐시에 판 1 항목만 있다
- basis: D8, X4

항목이 빗나가므로 그 교환을 다시 추출한다. 큐에 남아 있던 job(예: `facts_writer_missing`)도 다시 추출한다.

### F14. 교환에 파일도 확인된 commit도 없다
- basis: D1, D7

그 교환의 사실에는 `anchors` 키가 없다. 종류도 `other`면 사실은 `date`, `text`, `exchange_id` 세 키만 담는다.

### F15. part에 `cwd`가 없거나 그 폴더가 지워졌다
- basis: D6, X13

commit은 파일 앵커의 저장소에서만 확인한다. 파일 앵커도 없으면 commit 앵커는 없다.

## 7. What could be wrong

### R1. vault-builder main의 `/2` 세부 검사가 이 작업기 입력과 맞는지 실제로 돌려 보지 않았다
- basis: X9, D2

2026-11-26 확인: 로컬 vault-builder checkout의 main(691176a)은 `/1`만 알지만, `origin/main` 73ed3a7의 `tools/wiki/lib/session_capture.py`에는 `FACTS_INPUT_SCHEMA_V2 = "vault-session-facts-input/2"`(1446행)가 있고, 모르는 schema 검사 문구가 `/1`과 `/2`를 함께 이름한다. 남은 위험은 세부 검사다. 그쪽 키 이름이나 빈 `anchors` 처리가 계약과 다르면 `/2`가 늘 거부되고 D2 때문에 모든 part가 `/1`로 들어간다. §8의 수동 기준이 main 도구로 실제 첨부를 써서 확인한다.

### R2. 파일 경로나 저장소 id가 Vault 가림 규칙에 걸릴 수 있다
- basis: X10, D11

설치된 Vault의 가림 규칙에는 `token`, `secret` 같은 키 이름을 찾는 패턴이 있다. 경로가 이 패턴에 걸리는지는 vault-builder v2 코드를 읽지 못해 확인하지 않았다. 걸리면 그 part는 D11 때문에 `/1`로 들어가 앵커를 잃는다.

### R3. 캐시 판을 올리면 남은 job이 다시 추출된다
- basis: X4, D8

큐에 남은 job과 다시 나온 교환이 한 번씩 LLM을 다시 부른다. 2026-11-26에 큐에 남은 job 수는 세지 않았다. llama-server면 시간만, Claude면 사용량도 든다.

### R4. 작은 모델이 종류를 잘못 붙일 수 있다
- basis: D8

`qwen3-8b` 같은 llama-server 모델이 여섯 값을 얼마나 맞게 고르는지 재지 않았다. 필수 칸이 늘어 사실 문장 질이 떨어질 수도 있다. 틀린 종류도 첨부에 영원히 남는다.

### R5. `ssh -G`가 SSH 설정의 `Match exec` 명령을 돌릴 수 있다
- basis: D5

`ssh -G`가 설정을 읽을 때 `Match exec` 줄의 명령을 실행할 수 있다. 실행한다면 작업기가 사용자 명령을 돌리게 된다. 2026-11-26 확인: 이 기계의 `~/.ssh/config`에는 `Match exec` 줄이 없고, `ssh -G me.github.com`은 `hostname github.com`을 낸다.

### R6. `git cat-file --batch-check`가 여러 commit에 걸리는 짧은 토큰을 어떻게 적는지 시험하지 않았다
- basis: D6, X15

2026-11-26 확인: 이 저장소에서 `a53039c^{commit}`, `390df67^{commit}`을 넣으면 전체 SHA와 `commit`이, 없는 `deadbee^{commit}`은 `deadbee^{commit} missing`이 나왔다. 여러 객체에 걸리는 토큰의 `ambiguous` 출력은 아직 돌려 보지 않았다. §8의 commit 기준이 실제 git 저장소로 확인한다.

### R7. 뒤의 코드 색인이 저장소를 다른 규칙으로 부를 수 있다
- basis: D4, D5, X8

4a 코드 앵커가 저장소를 vault map 규칙(호스트 별명 그대로)으로 부르면 사실 앵커와 이어지지 않는다. 첨부는 바뀌지 않으므로 지금 정한 id가 남는다. D4의 `repo_id` 하나를 같이 써야 한다.

## 8. Acceptance criteria

### A1. git 저장소 파일을 건드린 교환의 사실이 `/2` 입력으로 저장소 id, 상대 경로, 종류를 달고 나간다
- covers: D1, D3, D7, I1
- check: tests/test_fact_worker.py
- evidence: tests/test_fact_worker.py `test_facts_of_an_exchange_in_a_git_repository_go_as_input_2_with_repo_paths_and_kind` (직접 실행: 127 passed)

임시 폴더에 `origin`이 `https://github.com/Me/App.git`인 git 저장소를 만들고 그 안 파일 둘을 `files=`에 적은 part로 job을 돌린다. 가짜 추출기는 한 교환에서 사실 둘(`decision`, `other`)을 낸다. 가짜 Vault 실행기가 받은 입력은 `schema`가 `/2`이고, 두 사실 모두 `anchors.files`가 `github.com/me/app`과 root 기준 경로 두 쌍이다. 첫 사실만 `kind: decision`을 담고 어느 사실에도 `concepts`가 없다. 추출기에 넘긴 입력과 schema에는 앵커 칸이 없다.

### A2. 쓸 수 없는 파일은 그 파일만 빠지고 남은 앵커는 계약 형식을 지킨다
- covers: D3, I2, F4, F5, F6, F11
- check: tests/test_fact_anchors.py
- evidence: tests/test_fact_anchors.py `test_unusable_files_drop_out_and_the_first_32_pairs_stay_in_order`, `test_a_symlinked_folder_inside_the_repo_yields_the_real_path

`exchange_anchors`에 다음을 넣는다. 없는 파일, 지운 worktree 안 파일(바깥 저장소의 `.worktrees/` 아래 경로), git 밖 파일, 이름에 쉼표가 있는 파일, root 밖을 가리키는 symlink, 같은 파일 두 번, 저장소 파일 40개. 결과에는 앞의 32개 쌍만 순서대로 중복 없이 있고, 빠진 파일의 경로는 없다. 모든 저장소 id와 경로가 계약 §2 형식 검사 함수를 통과한다.

### A3. 저장소 id는 remote 꼴과 관계없이 같고, remote가 없으면 폴더 이름이다
- covers: D4, F7
- check: tests/test_fact_anchors.py
- evidence: tests/test_fact_anchors.py `test_repo_id_is_the_same_for_every_remote_form`, `test_repo_id_falls_back_to_the_folder_name`, `test_a_repo_whose_folder_name_breaks_the_format_gets_no_anchors`, `test_a_worktree_and_its_main_repo_get_the_same_id

`git@github.com:me/app.git`, `https://github.com/me/app`, `ssh://git@github.com/me/app.git`인 `origin`은 모두 `github.com/me/app`이 된다. `origin`이 없거나 로컬 경로인 저장소는 git root 폴더 이름이 된다. 폴더 이름에 공백이 있고 `origin`이 없는 저장소의 파일과 commit은 앵커에 들어가지 않는다. 원래 저장소와 그 worktree의 파일은 같은 id를 받는다.

### A4. SSH 호스트 별명을 풀고, 못 풀면 적힌 호스트를 쓴다
- covers: D5, F8
- check: tests/test_fact_anchors.py
- evidence: tests/test_fact_anchors.py `test_ssh_host_alias_resolves_and_falls_back_to_the_written_host`, `test_ssh_url_remotes_resolve_and_https_remotes_never_ask`, `test_parse_ssh_hostname_reads_the_hostname_line

`repo_id`에 `me.github.com`을 `github.com`으로 돌려주는 가짜 `ssh_hostname`을 주면 `git@me.github.com:cutehackers/vault-graph.git` 저장소가 `github.com/cutehackers/vault-graph`가 된다. 가짜가 `None`을 돌려주면 `me.github.com/cutehackers/vault-graph`가 된다. `https://` remote에는 가짜를 부르지 않는다. `ssh -G` 출력에서 `hostname` 줄을 읽는 함수는 출력 예시 문자열로 따로 시험한다.

### A5. 확인된 commit만 전체 SHA로 나가고 짧은 토큰은 풀린다
- covers: D6, I3, F10, F11, F15
- check: tests/test_fact_anchors.py
- evidence: tests/test_fact_anchors.py `test_only_real_commits_go_out_as_full_shas_file_repo_first`, `test_commits_stop_at_16`, `test_without_cwd_only_the_file_repo_is_checked`, `test_commit_candidates_keep_hex_words_in_first_seen_order

commit 몇 개가 있는 임시 git 저장소 둘(파일 저장소, `cwd` 저장소)을 만든다. 교환 문장에 각 저장소 commit의 전체 SHA와 7자 토큰, 없는 40자 hex, UUID, 64자 파일 해시, `2026`과 `deadbeef` 같은 낱말을 넣는다. 결과의 commit 앵커는 두 저장소의 실제 commit만 (저장소 id, 전체 SHA)로 담고, 파일 저장소 것이 먼저 온다. 두 commit에 걸리는 짧은 토큰은 빠진다. 확인된 commit이 20개면 16개만 남는다. `cwd`가 없는 part에서는 파일 저장소에서만 확인한다.

### A6. 옛 Vault가 `/2`를 거부하면 같은 사실이 `/1`로 다시 나간다
- covers: D2, I4, F1, F2
- check: tests/test_fact_worker.py
- evidence: tests/test_fact_worker.py `test_old_vault_rejecting_input_2_gets_the_same_facts_as_input_1`, `test_input_1_sent_again_and_rejected_closes_the_job_after_two_calls

가짜 Vault 실행기가 `/2`에 `rejected`(`bad_input`), `/1`에 `written`을 돌려준다. job은 `written`으로 끝나고 `message`에 다시 보냈다는 문장이 있다. 두 번째 입력은 최상위 키와 사실 키가 이 변경 전 테스트의 `/1` 입력과 같다. 같은 실행에서 같은 Vault의 다음 job은 `/1` 한 번만 보낸다. `/1`도 `rejected`면 job은 `attach_rejected`로 닫히고 Vault는 두 번만 불린다.

### A7. 새 칸 때문에 난 거부도 `/1`로 다시 보낸다
- covers: D11, F3
- check: tests/test_fact_worker.py
- evidence: tests/test_fact_worker.py `test_input_2_rejected_for_a_new_field_goes_again_as_input_1_without_remembering_the_vault`, `test_other_rejections_of_input_2_are_not_sent_again

`/2`가 `bad_kind`, `bad_concept`, `bad_anchor`, `secret` 중 하나로 거부되는 네 경우마다 `/1`로 한 번 더 보내고 그 결과로 job이 끝난다. 다음 job은 다시 `/2`부터 보낸다. 다른 이유 코드(`source_mismatch` 등)는 다시 보내지 않고 지금처럼 닫는다.

### A8. 추출기가 종류를 받고 `other`는 종류 없음이 된다
- covers: D8, F12
- check: tests/test_fact_extractors.py
- evidence: tests/test_fact_extractors.py `test_facts_schema_matches_the_contract_fields`, `test_kind_decision_is_kept_and_other_becomes_none`, `test_missing_or_unknown_kind_is_invalid`, `test_prompt_names_the_five_kinds_and_other`, `test_llama_posts_chat_completion_with_schema_to_the_configured_endpoint

`FACTS_SCHEMA` 사실 항목의 필수 키가 `text`, `date`, `exchange_id`, `kind`이고 `kind` enum이 여섯 값이다. llama-server 요청 본문에도 같은 schema가 들어간다. `parse_facts_answer`는 `kind: decision`을 그대로, `kind: other`를 `None`으로 돌려준다. `kind`가 없거나 `Decision`, `note`면 `FactOutputInvalid`를 낸다. 프롬프트에 다섯 종류와 `other`가 적혀 있다.

### A9. 캐시 판이 2이고 항목이 종류를 담는다
- covers: D8, F13
- check: tests/test_fact_worker.py
- evidence: tests/test_fact_worker.py `test_cache_is_version_2_holds_kind_and_a_version_1_entry_is_extracted_again

`FACT_SCHEMA_VERSION`이 2다. 같은 교환을 두 번 돌리면 두 번째는 추출기를 부르지 않고 첫 번째와 같은 `kind`를 보낸다. 판 1로 쓴 항목만 있는 캐시에서는 추출기를 다시 부른다.

### A10. git이 실패해도 job은 앵커 없이 끝나고 앵커는 캐시에 없다
- covers: D9, F9
- check: tests/test_fact_worker.py, tests/test_fact_anchors.py
- evidence: tests/test_fact_worker.py `test_without_git_the_job_is_written_without_anchors_and_nothing_is_cached_but_facts`, tests/test_fact_anchors.py `test_git_probe_asks_each_folder_and_root_once_with_a_5_second_limit

`PATH`에 git이 없는 환경(또는 늘 실패하는 가짜 git 실행기)에서 job을 돌리면 job은 `written`으로 끝나고 사실에 `anchors`가 없다. 실패 기록과 다시 시도 시각이 생기지 않는다. 캐시 항목 파일에는 `anchors`, `files`, `commits` 키가 없다. 같은 job 안에서 같은 폴더의 git root는 한 번만 묻는다.

### A11. 앵커도 종류도 없는 사실은 세 키만 보낸다
- covers: D1, F14
- check: tests/test_fact_worker.py
- evidence: tests/test_fact_worker.py `test_a_fact_with_no_kind_and_no_anchors_sends_only_three_keys

`files=`가 비고 hex 토큰이 없는 교환에서 `other` 사실이 나오면, `/2` 입력의 그 사실 키는 `date`, `text`, `exchange_id`뿐이다. 빈 `anchors`, 빈 목록, `concepts`가 없다.

### A12. 저장소 전체 검증이 통과한다
- covers: D1, D3, D4, D6, D8, D9, D11
- check: 수동: 저장소의 전체 검증(lint, type check, 전체 테스트)을 실행한다
- evidence: bake-verify.log (`.git/worktrees/feat-jh-memory-followups/bake-verify.log`, 20:11에 기록돼 commit 시각 20:02보다 뒤): `4235 passed, 22 skipped, 1 warning in 141.18s`. 직접 실행: `uv run ruff check src tests`의 결과 `All checks passed!`, `uv run mypy src`의 결과 `Success: no issues found in 283 source files

### A13. 실제 Vault 도구로 이 저장소 세션 part의 첨부를 쓴다
- covers: D2, D4, D5
- check: 수동: 이 저장소 파일을 건드린 실제 part 하나를 복사한 임시 Vault 둘(설치된 sgp-981-app 도구, vault-builder main 도구)에 job으로 넣고 `vg facts worker`를 돌린다
- evidence: 수동: 사람이 실제 part 복사본을 쓴 임시 Vault 둘에서 run_fact_worker를 돌렸습니다. 설치된 sgp-981-app 도구 쪽은 `written`, 메시지 "vault rejected input/2 with bad_input; sent input/1", `vault-session-facts/v1` 첨부가 나왔습니다. vault-builder 73ed3a7 도구 쪽은 `vault-session-facts/v2` 첨부에 `kind: decision`, `github.com/cutehackers/vault-graph:<path>` 파일 앵커 셋, 전체 SHA commit 셋이 나왔습니다.

설치된 도구 쪽은 `/2` 거부 뒤 `/1` 첨부가 생기고 job 결과에 다시 보냈다는 문장이 있다. main 도구 쪽은 `vault-session-facts/v2` 첨부가 생기고 `files:` 하위 줄이 `github.com/cutehackers/vault-graph:<상대 경로>`이며 `commits:` 값이 이 저장소의 실제 commit이다. 실제 Vault 폴더는 건드리지 않는다.

### A14. 릴리즈와 PR이 없다
- covers: D10
- check: 수동: 작업이 끝난 뒤 새 버전 태그, 새 branch, 이 branch의 PR이 없는지 본다
- evidence: 수동, 직접 확인함: `git tag --points-at 61446bc`와 `gh pr list --head feat/jh/memory-followups --state all`의 결과가 없고, commit은 feat/jh/memory-followups에만 있습니다.

## 9. Open decisions

### O1. 개념 태그 없이 종류와 앵커만 먼저 보낼까?
- decides: D1

배경: 계약 v2는 사실마다 개념 태그를 받는다. 결정필요1에서 고른 옵션1B는 씨앗 개념 사전의 후보에서 태그를 고르게 하는데 사전은 아직 없다. Vault는 한 part에 처음 쓴 첨부를 바꾸지 않는다.

추천: 종류와 앵커만 보내고 태그는 사전이 생긴 뒤에 붙인다. 사전 없이 쓴 자유 태그는 같은 개념이 여러 이름으로 흩어지고, 그 태그가 첨부에 영원히 남는다.

답(2026-11-26 spec gate): "태그 없이". D1에 적었다.

이 답으로 바뀌는 것: 추천대로면 사전이 생기기 전에 쓰는 part는 태그를 영영 받지 못한다. 문장, 종류, 앵커로는 찾힌다.

다른 답: 지금 자유 태그도 보낸다. 모든 part가 태그를 갖지만 인증되지 않은 태그가 섞이고, 사전의 별명 표가 그 흩어진 이름을 나중에 모아야 한다. 추출기 schema와 캐시 판을 사전이 생길 때 한 번 더 바꿔야 하는 것은 두 답이 같다.

### O2. 설치된 Vault가 `/2`를 모르면 `/1`로 다시 보낼까?
- decides: D2

배경: 설치된 Vault는 `/2` 입력을 `bad_input`으로 거부한다. `/2`를 받는 vault-builder 릴리즈(후속5)는 사용자가 막아 두었다. 계약은 다시 보낼지 기다릴지를 vault-graph에 맡겼다.

추천: 같은 사실을 `/1`로 다시 보낸다. 새 세션의 사실이 릴리즈를 기다리지 않고 바로 검색에 들어간다.

답(2026-11-26 spec gate): "/1로 다시 보냄". D2에 적었다.

이 답으로 바뀌는 것: 추천대로면 릴리즈 전에 쓴 part는 첨부가 바뀌지 않으므로 종류와 앵커를 영영 받지 못한다.

다른 답: job을 남겨 두고 Vault가 올라갈 때까지 기다린다. 릴리즈 뒤 모든 part가 종류와 앵커를 받고, 추출 결과는 캐시에 있어 LLM을 다시 부르지 않는다. 대신 릴리즈 전까지 새 세션의 사실이 검색에 하나도 들어가지 않고, 큐와 실패 기록에 job이 쌓인다.

### O3. SSH 호스트 별명을 실제 호스트로 풀까?
- decides: D5

배경: 이 저장소의 `origin`은 `me.github.com`이라는 SSH 설정 별명을 쓴다. 그대로 쓰면 저장소 id가 `me.github.com/cutehackers/vault-graph`가 되어 계약 예시의 `github.com/cutehackers/vault-graph`와 다르다. 저장소 id는 첨부에 영원히 남는다.

추천: `ssh -G <host>`가 알려 주는 `hostname`으로 푼다. 같은 저장소가 기계, 사람, 별명과 관계없이 같은 id를 받는다.

답(2026-11-26 spec gate): "실제 호스트로". D5에 적었다.

이 답으로 바뀌는 것: 추천대로면 작업기가 job마다 `ssh -G`를 호스트당 한 번 돌리고, id가 작업기를 돌리는 기계의 SSH 설정을 따른다. SSH 설정의 `Match exec` 명령이 같이 돌 수 있다.

다른 답: 적힌 호스트를 그대로 쓴다. 외부 명령이 없고 단순하지만, 별명을 쓰는 저장소는 다른 기계나 다른 사람의 같은 저장소와 id가 갈린다.

### O4. 세션에 적힌 짧은 commit 해시도 앵커로 받을까?
- decides: D6

배경: 세션 대화는 commit을 보통 `a53039c`처럼 7자로 적는다. 계약은 앵커에 전체 SHA(40자나 64자)만 받는다.

추천: 7~40자 hex 토큰을 받아 저장소에서 전체 SHA로 풀고, 풀린 것만 보낸다. 숫자만이나 글자만인 낱말, UUID 조각은 후보에서 거른다. 그래야 대부분의 commit 언급이 앵커가 된다.

답(2026-11-26 spec gate): "전체 SHA로 풀기". D6에 적었다.

이 답으로 바뀌는 것: 추천대로면 저장소마다 git을 한 번 더 돌리고, 짧은 토큰이 우연히 다른 commit 앞부분과 맞을 아주 작은 가능성이 생긴다. 여러 commit에 걸리는 토큰은 버린다.

다른 답: 적힌 40자나 64자 토큰만 받는다. 틀린 commit이 붙을 일은 거의 없지만, 짧게 적힌 commit 언급은 거의 다 앵커가 되지 못한다.
