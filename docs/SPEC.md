# Vault Graph Specification: Local-Graph

- 상태: 활성 제품 계약
- 시작: 2026-10-29 (결정4 옵션1, [DECISIONS](DECISIONS.md))
- 상세 설계: [spec 2026-10-29-local-graph-memory-layer](specs/2026-10-29-local-graph-memory-layer/spec.md)
- 보관 문서: SPEC v1.2와 SPEC v5.0 Software Invariant Engine은 git history의 `docs/archive/SPEC-v1.2.md`, `docs/archive/SPEC-v5.0.md`(커밋 `9ddce0c`)에 있다

## 목차

0. 의도
1. 제품 정의와 원칙
2. 역할 분담
3. 가치
4. 읽기·쓰기 경계
5. 인터페이스
6. 외부 계약
7. Context Pack 계약
8. 독립 모듈 5개
9. 단계
10. 보관 문서

## 0. 의도

이 절은 자주 바뀌지 않고, 바꿀 때는 사용자 확인이 필요하다. 아래 절의 세부 계약은 모두 이 절의 의도 중 하나를 따라야 한다(2026-11-02 사용자 확정, 2026-11-25 의도1~5로 다시 씀, [spec 2026-11-25-memory-intent-layers](specs/2026-11-25-memory-intent-layers/spec.md)).

vault-graph는 지난 작업 경험에서 지금 유효한 뜻을 뽑아, Claude Code가 작업하는 순간에 상태와 출처를 붙여 전달한다.

제품 목표는 하나다(2026-12-04 사용자 결정, [DECISIONS](DECISIONS.md)). Claude가 이미 정한 결정·규칙·교정을 놓치지 않아 사용자가 같은 교정을 두 번 하지 않게 한다. 모든 기능은 아래 세 고리 중 하나에 속하고, 세 고리 밖의 기능은 지웠다(§5 "지운 것").

- 담기: 세션을 Vault에 저장한다(`vg hook capture`, `vg session export`). 사용자가 말한 사실을 MCP `remember`와 나머지 쓰기 도구로 저장한다.
- 다듬기: 드리밍(`vg dream`)과 사실 추출(`vg facts`)이 제안과 관측을 만든다. 사람이 `vg review` 하나로 모든 제안을 수락하거나 거절한다.
- 꺼내기: 세션 시작 회상(`vg hook session-start`), 프롬프트 회상(`vg hook prompt`), 찾기 도구 `recall`·`search`·`explore_project`·`trace`가 기억을 전달한다.
- 개념 사전(`vg concepts`)은 다듬기와 꺼내기를 돕는다. 운영 명령(setup, index, status, serve, mcp, embedding, reranker)은 설치와 색인을 맡는다.

1. 의도1 원천은 작업 경험이다. 세션의 대화와 행동, 바뀐 파일, 사용자가 직접 한 말, commit이 원천이다. 원천은 Vault `raw/`에 저장하고(세션, 자동 기억 노트 사본, 외부 문서), commit은 git에 두고 가리키기만 한다. 원천은 한 번 쓰면 바뀌지 않는다. wiki 페이지는 원천에서 뽑아 확정한 지식을 담고, 고치거나 대체하거나 폐기할 수 있다.
2. 의도2 기억은 상태와 시간을 가진다. 모든 기억 단위는 관측, 제안, 확정, 대체됨 중 한 상태와 날짜를 가진다. 질의는 기본으로 지금 유효한 것을 답하고, 요청하면 이력을 답한다.
3. 의도3 뜻은 쓸 때 만들고 읽을 때는 전달만 한다. LLM은 수집 뒤(사실 추출, 드리밍)에만 쓰고 질의 때는 부르지 않는다. vg는 검색 조각이 아니라 정리된 기억 단위를 돌려준다.
4. 의도4 전달 시점은 작업 흐름을 따른다. 세션 시작, 사용자 프롬프트(개념이 강하게 걸릴 때만), 요청할 때 기억을 준다. 파일을 읽거나 고칠 때마다 넣지는 않는다. 코드 경로는 기억을 찾는 일급 열쇠다.
5. 의도5 저장 경계는 그대로다. Vault가 저장소이고, 쓰기는 Vault 도구를 거치며, vg는 다시 만들 수 있는 색인만 가진다. SPEC 원칙2~6은 바뀌지 않는다.

2026-11-25 전 이 절의 다섯 규칙에 있던 세부 중 위 문장에 없는 것은 아래 절에 있다. 사용자가 말한 사실과 추론한 사실의 쓰기 길은 원칙4와 §4, 세션 원문 수집의 실행 시점은 원칙5와 §4 쓰기 경로3, 사용 기록과 정리 건너뜀 기록의 예외는 §4, Vault 종류는 결정15와 §6-1, 세션 시작 회상 예산은 결정14와 §5에 있다.

기억 층(2026-11-25 사용자 결정, [spec 2026-11-25-memory-intent-layers](specs/2026-11-25-memory-intent-layers/spec.md) §4.1): 층은 "어디에 저장하나"가 아니라 "기억이 어떤 상태에 있나"로 나눈다. 아래 네 층이 예전의 세 층 이름을 대신한다.

| 층 | 담는 것 | 만드는 방법 | 상태 | 위치 |
|---|---|---|---|---|
| 기록 | 세션 교환 원문, 가져온 자동 기억 노트, 외부 문서, commit(가리키기만) | `sessions capture`, `import-source`, ingest | 바뀌지 않음 | Vault `raw/`, commit은 git |
| 관측 | 교환마다 날짜가 붙은 사실. 교환 위치, 종류, 개념 태그, 코드 앵커를 단다 | 사실 작업자가 자동으로 | 관측(검토 전) | `raw/…/*.facts.md` |
| 지식 | 결정, 규칙, 개념을 근거 링크와 대체 링크가 달린 주장으로 | 사용자가 말한 것(stated) 또는 수락된 제안(드리밍, 정리) | 확정, 대체됨 | `wiki/` |
| 현재 상태 | 유효한 결정과 규칙, 열린 일, 최근 관측 | 질의 때 계산 | 저장하지 않음 | 없음 |

Claude Code 자동 기억 노트는 이제 기록 층의 원천 하나다. 회상이 계산하던 목록(열린 일, 현재 결정, 교정·규칙)은 현재 상태 목록이 된다. 프로젝트 brief는 지식 층 페이지(`type: project`)로 남는다. 의도2의 "제안" 상태는 Vault 검토 대기열에 있는 지식 후보이고, 수락 전에는 회상과 검색에 나오지 않는다. 그래프는 두 가지 일만 한다. 대체 사슬을 따라가는 일과 개념·코드 경로를 잇는 일이다. 관측 층의 종류·개념 태그·코드 앵커와 질의 설계는 아직 구현 전이고, 방향마다 나중 spec으로 구현한다.

이유: Claude Code 기본 기억은 매 세션 통째로 읽는 평평한 파일 몇 개이고, 대화 기록은 기본 30일 뒤 지워진다. vault-graph는 기억을 Vault에 영구히 두고, 지금 작업에 필요한 부분을 찾아 정해진 예산 안에 넣는다.

여러 Vault 규칙(결정12~15):

- 결정12 새 기억의 저장 Vault: (1) 에이전트가 `vault`를 지정하면 그 Vault. (2) 없으면 프로젝트의 기본 저장 Vault(`vault-map.json`에 둔다, 보통 project Vault). (3) 그것도 없고 후보가 여럿이면 저장하지 않고 `vault_required`로 묻는다. 기억 유형으로 Vault를 자동 선택하지 않는다.
- 결정13 검색 결합: 프로젝트에 연결된 모든 Vault를 검색해 관련도 순 한 목록으로 돌려준다. 결과마다 Vault 이름과 종류를 붙인다. 종류 간 고정 우선순위는 없다.
- 결정14 세션 시작 회상 예산: 고정(pin) 기억을 Vault와 상관없이 먼저 넣고, 나머지는 모든 Vault를 합친 순위로 한도까지 채운다. Vault별 고정 비율은 두지 않고, 측정에서 한 Vault가 예산을 독차지할 때 다시 정한다.
- 결정15 Vault 종류: 종류는 `vault-map.json`의 이름표다. 코드는 특정 종류 이름으로 분기하지 않으므로, 새 종류는 설정만 더하면 된다.

참고한 사례: OpenWiki의 workspace 규칙(위키마다 독립, 사용자 범위 등록부, 후보가 여럿이고 선택이 없으면 `workspace_required`, 결과마다 출처 위키 표시).

실제 Vault로 시나리오 ①~⑥을 도는 자동 E2E(`tests/e2e/test_long_term_memory_scenarios.py`)는 `VAULT_BUILDER_ROOT`를 주고 실행해 6개 모두 통과했다(2026-11-02, [실행 기록](specs/2026-11-02-vault-long-term-memory/research/e2e-run.log)). `VAULT_BUILDER_ROOT`가 없으면 이 테스트는 건너뛴다. 실제 Claude Code 세션 하나로 하는 수동 확인도 마쳤다(2026-11-02, 장기 기억 spec 작업23).

## 1. 제품 정의와 원칙

vault-graph는 Vault 위에서 도는 로컬 장기 기억 계층이다. Vault 원문, wiki, 코드를 읽어 색인하고, 에이전트가 필요한 기억을 출처와 함께 토큰 예산 안에 돌려주며, 기억 기록은 Vault 도구에 맡긴다. Vault는 저장소로서(ingest, update, query와 검증) vault-graph 없이도 동작한다. 기억 관리는 vault-graph가 맡는다.

방향 이름은 Local-Graph다. 핵심은 Local이고, Graph(관계 추적)는 보조 가치다.

1. 원칙1 Local: 검색, 색인, 회상은 이 컴퓨터 안에서 끝난다. 호스팅 서비스를 직접 부르지 않는다(결정7). 검색, 색인, 회상에서는 LLM을 부르지 않고, 질의 때도 LLM을 부르지 않는다(의도3). 모델은 수집 뒤 두 곳에서만 쓴다. 세션 사실 추출(기본 켜짐, `vg facts off`로 끈다)과 드리밍 판정(기본 꺼짐, `vg dream on`으로 켠다)이다. 둘 다 기본으로 로컬 llama-server(기본 주소 `127.0.0.1:8080`)의 Gemma 4(`$HOME/llm/models/gemma-4-31B-it-Q4_K_M.gguf`)를 쓴다. 로그인된 Claude Code(`claude -p`, 도구 없음)는 사용자가 `vg facts on --extractor claude`나 `vg dream on --judge claude`로 명시할 때만 쓴다. 로컬 서버가 답하지 않으면 작업은 실패로 끝나고 Claude로 넘어가지 않는다. 추출기 `auto`는 없어졌고, 예전 설정 파일의 `auto`는 `llama-server`로 읽는다(2026-12-04 결정). 세션 시작 회상은 지금 추출기를 한 줄로 보인다. 추출기는 사용자 대화만 읽고 도구 호출 줄은 뺀다. 드리밍은 수집 뒤와 매일 정한 현지 시각(기본 01:00, macOS launchd)에만 세션 교환을 판단해 추론 제안을 검토 대기열에 올린다(2026-11-19·2026-11-24 사용자 결정). API 키는 쓰지 않고, 문서를 Claude API로 보내는 경로는 없다. `vg concepts extract`가 실행하는 `onto`도 로컬 llama-server만 쓴다. 질의 답변과 요약은 vault-graph 안에서 생성하지 않는다. 추론은 호출한 에이전트가 한다. 기억 관리에서 vg는 판단 재료를 결정적으로 만들고, 무엇을 기억·수정·폐기할지는 호출한 에이전트가 정한다.
2. 원칙2 원본은 Vault: 기억의 원본은 Vault의 Markdown 파일이다. vault-graph 색인은 지워도 다시 만들 수 있는 파생 데이터이며 지식 원본이 아니다.
3. 원칙3 `wiki/`는 검증 경로로만 바뀐다: Vault `wiki/`는 Vault 도구의 검증 경로(publish-draft 등)를 거쳐서만 바뀐다.
4. 원칙4 vault-graph는 Vault 파일을 직접 쓰지 않는다: vault-graph 프로세스는 Vault 파일을 직접 만들거나 고치거나 이름을 바꾸거나 지우지 않는다. Vault에 쓸 때는 Vault 도구를 실행해 그 검증을 거친다. 구현된 길은 여섯 가지다. 사용자가 말한 사실의 추가·수정·폐기는 publish-draft, 에이전트가 추론한 사실은 `review propose`(사람이 여섯째 길로 승인), 세션 원문은 훅 실행기를 거친 `sessions capture`, Claude Code 자동 기억 노트의 근거 사본은 Vault `import-source`다(§4). 다섯째는 사실 첨부(Vault 명령이 세션 옆에 쓴다)다. 수집이 끝난 세션에서 뽑은 사실을 Vault `sessions attach-facts`가 세션 part 파일 옆 첨부 파일로 쓴다(`docs/contracts/vault-session-facts-v1.md`, `docs/contracts/vault-session-facts-v2.md`). 여섯째는 `review resolve`다. 사람이 친 `vg review` 명령에서만 실행해 대기 중인 기억 제안을 수락하거나 거절한다. MCP 도구, 훅, 드리밍 작업자, 사실 추출 작업자, 색인, 회상은 실행하지 않는다(2026-11-20 결정, §4). vg는 자동 기억 파일을 고치거나 옮기거나 지우지 않는다.
5. 원칙5 `raw/`에 직접 쓰지 않는다: vault-graph는 Vault `raw/`에 직접 쓰지 않는다. 세션 원문은 Vault의 `sessions capture`가 쓰고, vault-graph는 그 실행 시점과 넘길 정규화 파일을 정한다. 자동 기억 노트의 사본도 Vault `import-source`가 쓴다(의도5).
6. 원칙6 연결 정보는 `vault-map.json` 하나: 프로젝트와 Vault의 연결 정보는 사용자 범위의 `vault-map.json`이 원본이고, vault-graph는 이 파일을 읽기만 한다(결정9).

## 2. 역할 분담

| 영역 | Vault (llm-wiki) | 사용자 범위 (vault-builder가 설치) | vault-graph |
|---|---|---|---|
| 저장 | 기억 원본 Markdown | 없음 | 없음. 색인은 지워도 다시 만든다 |
| 쓰기 | `wiki/`는 publish-draft 등 검증 경로로만. 추론 사실은 `review propose`로 검토 대기열 `scratch/review/`에 두고, 사람이 `review resolve --status accepted`로 승인하면 발행한다 | 없음 | `remember`·`update_memory`·`retire_memory`가 draft를 만들어 Vault 도구에 맡긴다. `basis: stated`는 publish-draft, `basis: inferred`는 `review propose`를 실행한다. 직접 쓰는 곳은 Graph Home뿐이다 |
| 세션 수집 | `sessions capture`가 `raw/sessions/`에 새 턴만 덧붙인다 | 훅 실행기 `vault_hooks.py`가 PreCompact·SessionEnd 훅을 받아 vg가 있으면 `vg hook capture`, 없으면 직접 수집을 실행한다. 수집할 Vault를 고른다 | `vg hook capture`가 원본 세션을 정규화 JSONL로 바꾸고, 실행 시점과 넘길 정규화 파일을 정해 실행기의 `capture --direct --normalized`를 부른다. Vault는 고르지 않고 수집 뒤 색인하지 않는다 |
| Vault·프로젝트 연결 | 자기 폴더 하나만 다룬다 | `vault-map.json`, llm-wiki router. vault-builder가 install·link·unlink·`set-role`·`set-default-write`로 고친다 | `vault-map.json`을 읽기만 한다(결정9). 프로젝트 연결 Vault, Vault 종류(`role`), 기본 저장 Vault(`default_write_vault`)를 읽는다 |
| 검색 | `wiki/`만. 질의마다 파일을 다시 읽고 한국어 조사를 뗀다 | router가 연결된 Vault 전체에 검색을 보낸다 | `raw/`·`wiki/`·`docs/`·`scratch/reports/`를 상시 색인하고 키워드·의미·그래프 후보를 합친다. 범위를 주지 않으면 `cwd` 프로젝트에 연결된 Vault 전부를 관련도 순 한 목록으로 찾고, 결과마다 Vault 이름과 종류를 붙인다 |
| 회상 | 없음 | `recall.sh`: 고정 섹션 3개, 1,500토큰 | 세션 시작 회상. 고정(`pin: true`) 기억을 400토큰 구획에 먼저 넣고, 프로젝트 요약을 넣고, 나머지는 모든 연결 Vault를 합쳐 최신 5개만 목록으로 넣는다. 프롬프트 회상(`vg hook prompt`)은 프롬프트에 개념이 강하게 걸릴 때만 기억을 5개까지 넣는다. vault-graph가 없으면 훅 실행기가 `recall.sh`를 쓴다(결정10) |
| 코드 | 없음 | 없음 | `explore_project`가 `cwd`의 git 저장소를 등록 없이 직접 읽어 작업과 관련된 코드와 Vault의 결정 기록을 함께 돌려준다. 코드 색인은 두지 않는다 |
| LLM | 정리 스킬에서 쓴다 | 없음 | 검색, 색인, 회상에서는 부르지 않는다(결정7). 수집 뒤 세션 사실 추출과 드리밍 판정에서만 로컬 llama-server의 Gemma 4를 쓰고, Claude는 사용자가 명시할 때만 쓴다(원칙1) |

## 3. 가치

| 코드 | 가치 | Vault만으로는 | vault-graph 현재 | 남은 일 |
|---|---|---|---|---|
| 가치1 | 대량 원문 검색: 세션 원문 수천 개에서 찾기 | `wiki/`만 찾고 매번 전체를 다시 읽는다 | 구현. `raw/` 포함 상시 색인, 증분 색인 | 세션 수집(의존2, 의존3)이 먼저 있어야 성립한다. 규모 측정 |
| 가치2 | 의미 검색: "인증 실패"로 "로그인 오류" 찾기 | 없음 | 구현. 기본 임베딩 모델은 `arctic-m`(snowflake-arctic-embed-m-v2.0)이고 `e5-small`은 대안으로 남는다(DECISIONS 2026-11-12 Default To Arctic-M) | 모델 비교(n차-4)는 사용자 Vault로 재서 끝났다. 한국어 키워드는 지금 Vault 검색이 낫다(1차-5에서 보강) |
| 가치3 | 코드와 결정 기록을 함께 조회 | 코드를 읽지 않는다 | 일부. `explore_project`가 `cwd`의 git 저장소에서 Python·Dart 파일을 읽어 Vault 근거와 함께 돌려준다. 코드 색인과 `vg code` 명령은 2026-12-04에 지웠다 | 코드 경로로 기억 찾기(코드 앵커) |
| 가치4 | 관련 기억만 담은 회상 | `recall.sh`는 고정 섹션만 출력한다 | 구현. 세션 시작 회상(고정 기억 구획, 프로젝트 요약, 최신 5개 목록), 개념이 걸린 프롬프트에만 하는 프롬프트 회상, MCP `recall`의 `ids`로 본문 열기 | 프롬프트 회상의 UserPromptSubmit 훅 등록(vault-builder 쪽 일) |
| 가치5 | 문단 단위 근거: 중복 제거, 인용 검증 | 페이지 단위 결과 | 구현. 문단 조각, provenance 묶음, 인용 검증 | 대체된 claim 제외를 Vault와 맞추기(n차-1) |
| 가치6 | 관계 추적(보조) | 링크와 지도만 있다 | 구현. MCP `trace`와 `vg trace`, 개념 그래프의 `vg concepts path`·`explain` | 없음 |

가치가 아닌 것:

- 세션 수집 자체. Vault 도구의 몫이다.
- `wiki/`만 대상으로 한 "빠른 검색". `wiki/` 126쪽 규모에서는 측정 전이고 근거가 약하다.
- 쓰기 검증과 Vault·프로젝트 연결 설정. 검증은 Vault 도구, `vault-map.json` 수정은 vault-builder의 몫이다. vault-graph는 Vault 도구를 실행해 기억을 쓰고, `vault-map.json`을 읽어 여러 Vault를 함께 검색한다.

가치1과 가치2는 아직 숫자로 확인되지 않았다. 측정1(6절)로 확인한다.

## 4. 읽기·쓰기 경계

읽는 대상:

- Vault의 `raw/`, `wiki/`, `docs/`, `scratch/reports/` (기본 색인 범위 `DEFAULT_CONTENT_SCOPES`). 검토 대기열 `scratch/review/`는 색인하지 않는다(결정6).
- `cwd`가 속한 git 저장소의 소스. `explore_project`가 읽기만 한다. 저장소 등록은 없다.
- 사용자 범위의 `vault-map.json`.
- Claude Code 자동 기억 폴더(`<key>/memory/`). 읽기만 한다.
- Claude Code 원본 세션 기록(`$HOME/.claude/projects/<key>/<session_id>.jsonl`과 `subagents/`). `vg hook capture`와 `vg session export`가 읽기만 한다.

쓰는 대상:

- Graph Home(`$HOME/.vault-graph` 등) 아래의 파생 데이터와 설정. 명시적 명령(setup, index, MCP 등록 등)과 바로 아래의 색인 갱신 두 경우에서만 기록한다. 정상 조회는 색인·설정을 기록하지 않는다. 예외는 세션 시작 회상, 프롬프트 회상, MCP `recall`의 `ids` 조회, MCP 페이지 리소스 읽기가 Graph Home `usage/`에 사용 기록을 덧붙여 쓰는 것 하나다. `vg hook capture`는 세션 기록에서 Claude의 출력이 회상한 기억을 가리킨 경우를 찾아 같은 곳에 `used` 이벤트를 남기고, `vg status`가 넣은 수, 연 수, 쓴 수와 비율을 보인다. 사용 기록은 순위에 영향을 주지 않는다. 회상의 구획C 알림 중복 방지에만 쓰므로, `usage/`를 지워도 검색 결과와 회상 구획A·B는 같다.
- Graph Home 색인은 두 경우에 명시적 `vg index` 없이도 갱신된다(2026-11-02 의도 검수 F1). 저장한 기억이 다음 세션 회상과 검색에 바로 나오게 하기 위해서다. 둘 다 Vault 파일은 읽기만 한다.
  1. MCP 쓰기 도구가 `published`를 돌려주면, MCP 서버가 그 Vault의 증분 색인(`vg index --vault-id`와 같은 동작)을 백그라운드로 시작하고, 끝나면 검색 서비스를 다시 연다. 도구 결과는 색인을 기다리지 않고, 색인이 실패해도 쓰기 결과는 바뀌지 않는다. MCP 도구와 페이지·문서·그래프 리소스는 읽을 때마다 활성 세대를 확인해, 다른 프로세스가 새 세대를 발행했으면 서비스를 다시 연다(2026-11-02 3차 검수 발견7).
  2. `vg hook session-start`는 색인하지 않는다. 회상은 그 시점의 색인을 그대로 읽는다. 훅은 이미 색인된 연결 Vault에서 바뀐 파일을 찾기만 한다. `*.md` 파일마다 SHA-256을 색인과 비교한다. 이 일의 시간 한도는 기본 2초(`--refresh-budget`)다. 한도를 넘으면 경고 한 줄을 내고, 색인된 연결 Vault를 모두 바뀐 것으로 본다. 찾기가 실패해도 경고 한 줄만 내고 훅은 실패하지 않는다. `--refresh-budget 0`이면 바뀐 파일 찾기와 아래 백그라운드 색인을 둘 다 하지 않는다. 훅은 이 과정에서 색인과 Vault 파일을 쓰지 않는다(`interface/composition/recall_index_refresh.py`, DECISIONS 2026-12-04 Session Start Never Indexes).
  3. 같은 훅은 바뀐 파일 찾기가 끝나면 분리된 백그라운드 프로세스 하나를 띄운다. 이 프로세스는 훅이 놓아줄 때까지 기다린 뒤, 바뀐 파일이 있는 연결 Vault와 벡터가 오래됐거나 없는 연결 Vault마다 일반 `vg index --vault-id`(임베딩 포함)를 실행한다. 그래서 vault-graph 밖에서 바뀐 파일(손으로 고친 페이지, 수집한 세션 원문 등)은 이 색인이 끝난 뒤부터 회상과 검색에 나온다. `remember`로 쓴 페이지와 `vg review`로 수락한 페이지는 쓴 명령이 직접 색인을 시작하므로 이 색인을 기다리지 않는다. 연결 Vault 가운데 색인된 것이 하나도 없으면(설치 뒤 첫 세션 시작) 이 프로세스가 첫 색인을 만든다. 중간에 죽은 색인은 다음 세션 시작에서 다시 실행된다. 훅은 기다리지 않는다. 이 프로세스는 살아 있는 동안 Graph Home `logs/session-start-index.lock`에 flock을 쥐고, 잠금이 잡혀 있으면 다음 세션 시작은 새로 띄우지 않는다. 출력은 `logs/session-start-index.log`에 쓴다(2026-11-02 재검수 발견1·3, 3차 검수 발견10).
  4. 재시도 간격(2026-11-05 spec 4.3.1, 결정21): `vg index`의 벡터 단계가 실패하면 Vault마다 Graph Home `logs/vector-index-failures.json`에 `{vault_id, error_digest, error_head, first_failed_at, last_failed_at, count}`를 남긴다. 같은 오류(숫자는 무시)면 `count`가 오르고 다른 오류면 1부터 다시 센다. 세션 시작 백그라운드 색인은 그 Vault의 벡터 색인을 마지막 실패에서 `min(2^(count-1), 24)`시간이 지나기 전에는 하지 않는다. 메타데이터·그래프 색인은 막지 않는다. 벡터가 성공하면 항목을 지운다. 실패 항목이 있으면 `vg hook session-start`가 회상 출력 뒤 표준 오류에 경고 한 줄을 낸다. 사람이 직접 실행한 `vg index`는 간격을 보지 않는다.
- 색인이 Graph Home에 쓰는 파일(2026-11-05 spec). 모두 지워도 다시 만든다.
  - 임베딩 캐시 `cache/embeddings.sqlite3`: 임베딩 키(모델 spec 키 + 임베딩 입력의 sha256) → 벡터. 세대 밖에 두며, 내용이 같은 입력은 모델에 다시 넣지 않고 중간에 죽은 run을 이어 간다. 발행이 성공하면 활성 세대에 없는 키를 지운다. 파일이 깨지면 캐시 없이 임베딩하고 경고 한 줄을 낸다.
  - `memory-scan` 결과 `memory/memory-scan-<vault>.json`: `vg index`(세션 시작 백그라운드 색인이 실행하는 `vg index` 포함)가 발행한 뒤 색인한 Vault마다 읽기 전용 Vault 명령 `memory-scan --json`을 실행해 저장한다. MCP 백그라운드 색인은 실행하지 않는다. 실패해도 발행을 되돌리지 않고 경고 한 줄을 낸다.
- 기억 정리 기록 `memory/reviewed.jsonl`(2026-11-05 spec 4.4.4, 결정44): MCP `mark_candidates_reviewed`와, `candidate_key`를 받은 쓰기 도구가 결과 `published`·`proposed`일 때 `{candidate_key, at, outcome}`을 덧붙인다. 정리 후보 제안에만 쓰고 회상·검색 순위에는 쓰지 않는다(위 사용 기록 문단과 같은 예외).
- 드리밍(spec 2026-11-19, 2026-11-24): 설정 `configs/dream.json`(판정 모델 `judge`, llama-server 주소 `endpoint`, `model`, 매일 실행 시각 `run_at` 포함), 판단만 하고 제안하지 않은 후보 `dream/judged.jsonl`, 실행 기록 `logs/dream-runs.jsonl`(보낸 제안마다 `proposal` 줄, 실행마다 `run` 줄, `run` 줄에는 실행 길 `trigger`가 `hook`, `manual`, `schedule` 중 하나로 적힌다), 매일 실행의 출력 `logs/dream-schedule.log`, 작업자 잠금 `logs/dream-worker.lock`. Graph Home 밖에는 `vg dream on`, `at`, `off`만 `$HOME/Library/LaunchAgents/io.vault-graph.dream.<Graph Home 경로 해시>.plist` 하나를 쓰고 지운다. 드리밍 작업자는 Vault에 `review propose`(둘째 길)로만 쓰고 `basis`는 언제나 `inferred`다. `dream/judged.jsonl`은 드리밍 작업자만 읽고 정리 후보 목록, 회상, 검색에는 쓰지 않는다. 제안한 후보는 `memory/reviewed.jsonl`에 결과 `dream_proposed`로 적는다.
- 세션 export 설정 `configs/session-export.json`(`path`, `agents`, `raw`). 형식 확인과 읽기·쓰기는 M01 `operation/scope/session_export_settings.py`가 한다. 이 파일이 있으면 `vg hook capture`가 수집 때마다 같은 export를 한다.
- export 폴더: `vg session export --out PATH`와 export 설정의 `path`. Vault 밖이어야 하고, Graph Home에 등록된 Vault나 `vault-map.json`의 Vault 안이면 쓰지 않고 오류로 끝난다. 폴더 권한은 0700, 파일은 0600이다. 정규화 파일은 export 설정이 없으면 OS 임시 폴더에 쓰고 실행기가 끝나면 지운다. 정규화 JSONL 형식은 [vg-session-jsonl/1 계약](contracts/vg-session-jsonl-v1.md)이다.
- 세대 발행은 프로세스 간 파일 잠금(`projections/.publish.lock`)으로 한 번에 하나만 한다. 발행 뒤에는 현재 세대와 바로 이전 세대만 남기고 나머지 세대 폴더를 지운다. 중단된 실행이 남긴 스테이징 폴더는 1시간이 지나면 다음 스테이징을 시작할 때 지운다(2026-11-02 재검수 발견4·5).
- Vault에는 Vault 도구를 실행하는 여섯 경로로만 쓴다.
  1. publish-draft: `remember`(추가), `update_memory`(수정), `retire_memory`(폐기)에 `basis: stated`를 주면 Vault 검증을 통과하는 순간 확정된다.
  2. `review propose`: 같은 세 도구에 `basis: inferred`를 주면 검토 항목을 만들고 `proposed`와 `review_path`를 돌려준다. 사람이 프로젝트 폴더에서 `vg review`로 수락하거나(경로 6), Vault 폴더에서 `review resolve <review_path> --status accepted`를 직접 실행하면 Vault가 발행한다. 승인 전에는 회상과 검색에 나오지 않는다. 사람이 `--status rejected`로 거부하면 기억 페이지는 만들어지거나 바뀌지 않고, `wiki/log.md`에 "Review rejected" 한 줄만 더해진다(2026-11-02 사용자 결정).
  3. 수집 실행기: `vg hook capture`가 훅 실행기 `vault_hooks.py capture --direct`를 실행하고, 실행기가 Vault `sessions capture`로 세션 원문을 쓴다. vault-graph는 실행 시점과 넘길 정규화 파일을 정한다. 렌더링과 저장은 Vault 도구가 하고, Vault는 vault-graph가 고르지 않는다.
  4. `import-source`: 자동 기억 노트를 근거로 남길 때 vg가 Vault `import-source`를 실행한다. 복사는 Vault 명령이 한다.
  5. 사실 첨부: 세션 수집이 끝나면 사실 추출 작업자가 그 세션에서 날짜가 붙은 사실을 뽑고 Vault `sessions attach-facts`를 실행한다. Vault 명령이 세션 part 파일 옆에 첨부 파일을 쓴다(`docs/contracts/vault-session-facts-v1.md`, `docs/contracts/vault-session-facts-v2.md`). 세션 원문 파일은 바뀌지 않는다.
  6. `review resolve`: 사람이 친 `vg review` 명령(`vg review`의 수락·거절 선택, `vg review accept`, `vg review reject`. 둘 다 id 여러 개나 `--all`을 받는다)이 Vault `review resolve <review_path> --status accepted|rejected --resolution <이유> --json`을 실행한다. 대상은 연결된 Vault의 검토 대기열에 있는 기억 제안(memory-proposal)뿐이다. 수락하면 Vault가 발행하고 항목의 `resolution`에 "Published:"를 적는다. vg는 항목 파일, 위키 페이지, `wiki/log.md`를 직접 고치지 않는다. MCP 도구, 훅, 드리밍 작업자, 사실 추출 작업자, 색인, 회상은 이 경로를 실행하지 않고, 수락·거절하는 MCP 도구는 없다. `VAULT_GRAPH_FACTS_CHILD=1`인 세션에서는 `vg review`가 아무것도 읽거나 실행하지 않고 종료 코드 1로 끝난다. 한계: 에이전트가 셸에서 `vg review accept`를 직접 치는 것은 막지 못한다. Vault 명령도 같은 상태다(spec 2026-11-20, 2026-11-20 결정).
- 일반 조회·색인·회상과 다른 MCP 도구는 이 여섯 쓰기 경로를 실행하지 않는다. 색인은 `memory-scan --json`, `review list --json` 같은 읽기 전용 Vault 명령을 실행하고 결과를 Graph Home에 둘 수 있다.
- vg는 기계가 만든 내용(요약, 목록, 점수)을 Vault에 쓰지 않는다. 에이전트나 사람이 판단한 내용만 경로 1, 2, 4로 들어간다. 경로 6은 경로 2가 올린 제안을 수락하거나 거절할 뿐이다. 세션 사실 첨부(경로 5)만 예외이고, 원래 세션을 찾는 단서로만 색인한다.
쓰지 않는 대상:

- Vault 파일을 직접 만들거나 고치거나 이름을 바꾸거나 지우지 않는다.
- Vault `raw/`에 직접 쓰지 않는다. 세션 원문 저장은 Vault `sessions capture`의 몫이다(의도5, 원칙5).
- 코드 저장소 소스와 `vault-map.json`은 고치지 않는다.

이 경계는 `AGENTS.md` Project Boundary, [ARCHITECTURE.md](ARCHITECTURE.md) §4, [VG-MOD](design/specs/2026-10-15-vault-graph-modular-architecture-ko.md) INV-01·INV-02·INV-04와 같은 원칙이다.

## 5. 인터페이스

현재 표면(2026-12-04). 실제 인자는 `vg <명령> --help`와 MCP 도구 설명(`src/vault_graph/interface/mcp/mcp_tools.py`, `mcp_memory_tools.py`)이 기준이다. 기능별 설명은 [FEATURES.md](FEATURES.md)에 있다.

| 고리 | CLI | MCP |
|---|---|---|
| 담기 | `vg hook capture`, `vg session export` | `remember`, `update_memory`, `retire_memory`, `supersede_claim`, `restore_memory`, `import_auto_memory` |
| 다듬기 | `vg review [list\|show\|accept\|reject]`, `vg dream on\|off\|at\|status\|run`, `vg facts on\|off\|status\|worker\|backfill` | `list_memory_candidates`, `mark_candidates_reviewed`, prompt `curate_memory` |
| 꺼내기 | `vg hook session-start`, `vg hook prompt`, `vg search`, `vg trace` | `recall`, `search`, `explore_project`, `trace` |
| 개념 사전 | `vg concepts propose\|extract\|report\|query\|path\|explain` | 없음 |
| 운영 | `vg setup`, `vg index`, `vg status`, `vg serve --mcp`, `vg mcp register\|unregister`, `vg embedding list\|use`, `vg reranker use\|off` | 리소스 `vault://...` |

- MCP 도구는 12개다: `search`, `trace`, `recall`, `explore_project`, `list_memory_candidates`, `mark_candidates_reviewed`, `remember`, `update_memory`, `retire_memory`, `import_auto_memory`, `supersede_claim`, `restore_memory`.
- `search`, `trace`, `recall`은 선택 입력 `cwd`와 `scope`를 받는다. `cwd`가 없으면 MCP 서버 프로세스의 작업 디렉터리를 쓰고, 그 프로젝트에 연결되고 등록된 Vault 전부를 범위로 쓴다. 결과 안에서 `vault_id`를 가진 객체에는 선택 필드 `vault_name`, `vault_role`이 붙는다. 지도에 없는 Vault는 둘 다 `null`이다(2026-11-03 F12, §0 결정13).
- `recall(scope=None, limit=10, cwd=None, ids=None)`: `ids`가 없으면 프로젝트 요약(현재 상태, 결정, 열린 질문, 제약, 다음 우선순위)을 돌려준다. `ids`가 있으면 그 기억의 본문을 돌려준다. id는 세션 시작 회상과 프롬프트 회상이 기억 줄 앞에 붙이는 `m:...` 표시다. 연 기억마다 `usage/`에 `fetched` 이벤트를 남긴다.
- `explore_project(task, project_path=None, max_tokens=None, depth, limit, cwd=None)`: `cwd`가 속한 git 저장소를 직접 읽고, `vault-map.json`이 그 프로젝트에 연결한 Vault에서 결정, 규칙, 지난 작업을 찾는다. `project_path`가 `cwd`보다 먼저다. git 저장소 밖이면 `not_a_git_repository`를 돌려준다.
- `vg serve`는 stdio MCP 서버만 띄운다(`--mcp`).
- 호환 규칙: 남은 도구의 기존 필드는 바꾸지 않는다. 선택 필드를 더하는 것은 허용한다. 기존 호출자는 모르는 필드를 무시하면 그대로 동작한다(2026-11-02, 위험12).
- `project-bindings.json`, `vg setup --vault`는 지우지 않았다. 제거는 n차-7이다. `vg init`, `vg vault add|list`는 지웠다. Data Home 초기화와 Vault 등록은 `vg setup`이 하고, 등록된 Vault 목록은 `vg status`가 보여 준다.

지운 것(2026-12-04 결정). 아래 이름은 더 이상 없다.

- CLI: `ask`, `context`, `related`, `projection-audit`, `watch`, `code`, `harness`, `project`, `serve --http`, `concepts pilot`, `session migrate`, `mcp config`. `decision-trace`는 `trace`로 이름을 바꿨다.
- MCP 도구: `ask_vault`, `build_context_pack`, `check_index_status`, `explain_result`, `find_related`, `get_recent_changes`, `get_open_questions`. `search_vault`는 `search`, `get_decision_trace`는 `trace`, `summarize_project_memory`는 `recall`로 이름을 바꿨다.
- 로컬 HTTP 서버(FastAPI)와 REST 응답, 코드 저장소 등록과 코드 색인, 사실 추출기 `auto`.

아래 "추가한다" 목록은 각 spec이 더한 계약을 시간 순서로 적은 것이다. 지운 이름은 지금 이름으로 고쳐 적었다.

추가한다(1차):

- CLI `vg hook session-start [--graph-home PATH] [--vault-map PATH] [--max-tokens N] [--refresh-budget S]`. 표준 입력으로 Claude Code SessionStart 훅 JSON을 받아 회상 묶음(Markdown)을 표준 출력에 낸다. 종료 코드 0은 "처리함"(출력이 비어 있을 수 있음), 3은 "회상할 수 없음"이다. 세부는 상세 설계 4.2.3. 훅은 색인하지 않고, 연결 Vault의 바뀐 파일을 찾아 백그라운드 색인에 넘긴다(§4). `--refresh-budget`은 바뀐 파일을 찾는 시간 한도(초, 기본 2)이고 0이면 찾기와 백그라운드 색인을 둘 다 하지 않는다. `--vault-map`이 없을 때의 경로 규칙은 §6-1이다.
- MCP 쓰기 도구 3개.  세부는 [장기 기억 spec](specs/2026-11-02-vault-long-term-memory/spec.md) V3.
  - `remember(title, kind, body, evidence, basis, cwd=None, vault=None, pin=False, memory_kind=None)`: 새 페이지를 추가한다. 같은 경로가 있으면 `rejected`이고 `update_memory`를 쓰라고 안내한다.
  - `update_memory(path, body, evidence, basis, vault=None, cwd=None, title=None, pin=None, memory_kind=None)`: 페이지 본문을 통째로 바꾼다. frontmatter는 현재 값을 두고 준 값과 `updated`만 바꾼다. 읽은 뒤 페이지가 바뀌었으면 `rejected`다.
  - `retire_memory(path, reason, basis, vault=None, cwd=None, replaced_by=None)`: frontmatter만 바꾼다. 대체가 없으면 `status: retired`와 `retired_reason`, `retired_at`, 대체가 있으면 `status: deprecated`와 `superseded_by`다.
  - `basis`(`stated` 또는 `inferred`)는 세 도구 모두 필수이고 기본값이 없다.
  - 도구 스키마는 `basis`, `kind`(`decision`, `system`, `project`), `memory_kind`(`rule`, `correction`, `decision`, `preference`)의 허용 값을 enum으로 보인다(2026-11-02 의도 검수 F8).
  - `cwd`가 없으면 MCP 서버 프로세스의 작업 디렉터리를 `cwd`로 쓴다. 그래서 다른 프로젝트 Vault에 쓰지 않는다(2026-11-02 의도 검수 F7).
  - 결과 `status`는 `published`, `proposed`, `rejected`, `vault_required`, `error` 중 하나다. `proposed`면 `review_path`가 붙고, `messages`에 사람이 실행할 승인 명령 `review resolve <review_path> --status accepted --resolution "<reason>"`과, 사람이 프로젝트 폴더에서 `vg review`를 실행해도 된다는 안내 한 줄이 들어간다. `vault_required`면 후보 `{name, role}` 목록이 붙는다.
  - 새 페이지의 저장 Vault는 결정12대로 고른다. `vault`는 `cwd` 프로젝트의 연결 Vault 안에서만 찾고, 연결되지 않은 이름이면 `rejected`와 연결 Vault 목록을 돌려준다. 새 페이지의 `vault_required` 메시지에는 기본 저장 Vault를 정하는 vault-builder 명령 `set-default-write --project <id>`가 들어간다(2026-11-03 F9). 수정·폐기는 `path`가 있는 연결 Vault를 찾는다. 하나면 그 Vault, 없으면 `rejected`, 둘 이상이면 `vault_required`다.
  - `published`면 MCP 서버가 그 Vault를 백그라운드로 색인한다(§4). 색인을 시작하면 `messages`의 "`vg index`를 실행하라" 안내가 "백그라운드로 색인 중" 안내로 바뀐다.
- CLI `vg hook capture [--vault-map PATH] [--timeout S]`. 표준 입력으로 Claude Code PreCompact 또는 SessionEnd 훅 JSON을 받는다. 훅 JSON의 `transcript_path`를 Claude Code adapter로 정규화 JSONL `vg-session-jsonl/1`로 바꾸고(SessionEnd면 마지막 교환을 닫는다), `vault-map.json` 폴더의 `vault_hooks.py capture --direct --normalized <파일>`에 훅 JSON을 그대로 넘긴다(2026-11-05 spec 4.2.5). 정규화에 실패하거나, 실행기가 `--normalized`를 몰라 종료 코드 2로 끝나거나, 요청S10 전에 설치된 실행기가 usage 줄과 종료 코드 0으로 답하면 같은 훅에서 `capture --direct`로 다시 실행해 v1 파일을 쓰게 한다. 결과(`status`, `vault`, `path`)를 표준 오류에 한 줄로 요약한다. 종료 코드 0은 실행기가 정상으로 끝났음(written, no-new-turns, skipped 모두), 3은 실행기를 찾지 못했거나 실패했거나 시간 제한(기본 20초)을 넘었음이다. 3이면 훅 실행기가 직접 수집한다. 정규화 파일과 export 폴더(§4) 말고는 쓰지 않고 수집 뒤 색인하지 않는다. 수집한 원문은 다음 `vg hook session-start`가 띄우는 백그라운드 색인이 반영한다.
- `vg setup --agent claude --mcp`: Claude Code 사용자 설정 `.claude.json`의 `mcpServers.vault-graph`에 `vg serve --mcp` 항목을 더한다(2026-11-02 의도 검수 F5). 파일 위치는 Claude Code와 같다. `CLAUDE_CONFIG_DIR`가 비어 있지 않으면 `$CLAUDE_CONFIG_DIR/.claude.json`, 아니면 `$HOME/.claude.json`이다(2026-11-02 재검수 발견6). 한글 등 ASCII가 아닌 글자는 `\u` 이스케이프로 바꾸지 않고 그대로 쓴다. 다른 키와 MCP 서버는 그대로 두고, 바꾸기 전 파일을 `.claude.json.bak`으로 남기며, 파일이 JSON이 아니면 쓰지 않는다. `--mcp-config-path`, `--dry-run`, `--print-mcp-config`는 codex와 같다. `vg mcp register`도 `--agent claude`를 받는다.

추가한다(2026-11-05 [세션·색인·기억 관리 spec](specs/2026-11-05-session-memory-indexing/spec.md)):

- 새 MCP 도구 다섯 개. 기존 도구에는 선택 입력만 더한다(호환 규칙).
  - `list_memory_candidates(cwd=None, kinds=None, limit=20)`: 읽기 도구. 정리 후보 꾸러미를 돌려준다. `kinds`는 `l1_note`(자동 기억 노트, 이름 변경은 구현 spec에서 한다), `session_exchange`, `merge`, `retire`, `brief`다. 후보마다 후보 키, 근거 위치, 비교 재료(비슷한 기존 페이지와 status)가 붙는다. 같은 색인과 같은 기록이면 같은 결과다. 이 호출이 "한 정리"를 시작한다.
  - `mark_candidates_reviewed(keys, cwd=None)`: 건너뛴 후보 키를 Graph Home `memory/reviewed.jsonl`에 기록한다. Vault에 쓰지 않는다.
  - `import_auto_memory(note, cwd=None, vault=None, candidate_key=None)`: Claude Code 자동 기억 노트 하나를 Vault 명령 `import-source --into raw/imports/claude-memory/ --json`(쓰기 경로4)으로 Vault에 복사하고 그 경로를 돌려준다. 같은 sha256이면 새 파일 없이 기존 경로를 돌려준다. 저장 Vault는 결정12로 고른다.
  - `supersede_claim(path, claim, new_claim, evidence, basis, cwd=None, vault=None, candidate_key=None)`: 기존 페이지의 claim 행 하나를 대체한다. Vault `patch-page`의 `supersede-claim` 편집을 `basis`에 따라 publish-draft 또는 `review propose`로 보낸다.
  - `restore_memory(path, reason, basis, cwd=None, vault=None, candidate_key=None)`: status가 `retired`, `deprecated`, `superseded`인 페이지의 frontmatter를 `status: active`, `restored_at`, `restored_reason`으로 바꾼다. `retired_reason`, `retired_at`, `superseded_by`는 이력으로 남긴다. 그 밖의 페이지는 Vault를 부르지 않고 `rejected`다.
- 쓰기 도구(`remember`, `update_memory`, `retire_memory`와 위의 셋)는 선택 입력 `candidate_key`를 받는다. 결과가 `published`나 `proposed`면 처리 기록을 남겨 그 후보가 다시 올라오지 않는다. `rejected`나 `error`면 기록하지 않는다. 한 정리에서 `basis: inferred` 제안은 10개까지이고 11번째부터 `rejected`다.
- `remember`의 `kind` 허용 값에 `project`를 더한다. `kind="project"`는 프로젝트 brief를 쓴다. 경로는 제목이 아니라 `cwd` 프로젝트 id로 정한 `wiki/projects/<project>.md`이고, 저장 Vault는 `vault`를 비웠을 때 결정12가 고르는 Vault 하나(보통 기본 저장 Vault)다. 프로젝트가 정해지지 않거나 `vault`가 그 Vault가 아니면 `rejected`다. brief를 고칠 때는 `update_memory`를 쓴다.
- `search`와 `vg search`에 선택 입력 `include_retired`(CLI `--include-retired`, 기본 false)를 더한다. 기본 검색은 지금처럼 status `retired` 페이지만 뺀다. 참이면 `retired` 페이지도 넣고, 결과마다 `status`, `retired_reason`, `retired_at`, `superseded_by`를 붙인다. 회상과 현재 상태 목록은 이 옵션을 쓰지 않는다.
- MCP prompt `curate_memory(cwd=None)`: 에이전트에게 정리 순서를 준다. `list_memory_candidates`로 후보를 받고, 후보마다 `remember`, `supersede_claim`, `update_memory`, `retire_memory(replaced_by=...)`, `restore_memory`, 건너뜀 중 하나를 고른다. 자동 기억 노트를 근거로 쓰기 전에 `import_auto_memory`로 사본을 남기고, 세션 교환은 교환 위치(`<path> L<a>-L<b>`)를 근거로 적는다. 세션 파일은 원본 근거라 기본 knowledge 모드 검색에 나오지 않으므로, 세션 내용은 `search(mode="evidence")`나 `vg search --mode evidence`로 찾는다. 정리는 사용자가 시작하고 훅 안에서 하지 않는다.
- CLI `vg session export --agent {claude-code,codex} --out PATH [--session ID | --since DATE | --all] [--raw/--no-raw] [--recapture] [--graph-home PATH] [--vault-map PATH]`. `PATH/normalized/<agent>/<session_id>.jsonl`에 정규화 JSONL을, `--raw`(기본)면 `PATH/raw/<agent>/<session_id>/`에 원본 jsonl과 `subagents/`를 바이트 그대로 가림 없이 복사한다. 쓸 바이트가 기존 파일과 같으면 다시 쓰지 않는다. `--out`이 Vault 안이면 쓰지 않고 오류로 끝나고, git 작업 트리나 동기화 폴더 안이면 경고 한 줄을 낸 뒤 쓴다. `--recapture`는 export한 세션마다 훅 실행기 `capture --direct --normalized <파일> --rerender`를 실행해 Vault가 v2 파트를 다시 쓰게 하는 선택이다. `--agent codex`는 backlog B-1 전까지 "Codex adapter 없음" 오류로 끝난다. 형식은 [vg-session-jsonl/1 계약](contracts/vg-session-jsonl-v1.md)이다.
- 세션 시작 회상(`vg hook session-start`)에 더하는 것: brief 앞부분과 현재 상태 목록(열린 일, 현재 결정, 교정·규칙)을 담은 현재 상태 구획, brief 갱신 안내 한 줄(brief 뒤 새 결정이 5개 이상일 때). 정리 대기 수(자동 기억 노트 수와 근거로 쓰이지 않은 세션 교환 수)는 회상에 넣지 않고 `vg status`가 보인다(아래 2026-12-04 항목). 총 예산 1,500토큰은 그대로다. MCP `recall`도 같은 현재 상태 목록을 돌려준다. 회상, 현재 상태 목록, 정리 꾸러미의 페이지 범위는 §6-4다.

추가한다(2026-11-19 [기억 드리밍 spec](specs/2026-11-19-memory-dreaming/spec.md)):

- CLI `vg review [list|show ID|accept [ID...]|reject [ID...]] [--all] [--reason TEXT] [--cwd PATH] [--vault NAME] [--all-vaults] [--graph-home PATH] [--vault-map PATH]`(spec 2026-11-20, 일괄 처리는 2026-12-04). 프로젝트 폴더에 연결된 모든 Vault의 검토 대기열에서 기억 제안을 읽는다. Graph Home에 등록되지 않은 Vault도 읽는다. `--all-vaults`를 주면 프로젝트 연결 대신 Graph Home에 등록된 모든 Vault를 읽는다. 추론한 `remember`, 드리밍, `vg concepts propose`가 만든 제안이 모두 이 명령을 거친다.
  - `vg review`는 대기 중인 제안을 하나씩 보여주고 수락, 거절, 건너뛰기, 그만두기를 묻는다. 제안마다 Vault 이름, 대상 페이지, 요약, 바뀌는 글, 근거 인용문을 보인다. 표준 입력과 표준 출력이 둘 다 터미널일 때만 묻고, 아니면 목록만 내고 0으로 끝난다. 건너뛴 제안은 다음 실행에 다시 나온다.
  - `list`와 `show`는 읽기만 한다. `list`는 대기 중인 제안, 미발행 수락, 다른 종류의 대기 항목 수를 보인다. 기억 제안이 아닌 검토 항목은 처리하지 않는다.
  - `accept`와 `reject`는 Vault `review resolve`를 실행한다(§4 경로 6). id를 여러 개 받고, `--all`을 주면 명령이 읽은 대기 제안 전부를 처리한다. `reject`는 `--reason`이 필수이고 `accept`는 기본 이유가 있다. 같은 id가 연결된 두 Vault에 있으면 `--vault`로 고른다. Vault가 `resolved`로 답했을 때만 수락 또는 거절로 알리고, 그 밖의 답은 실패이며 종료 코드 1이다. 제안 글을 여기서 고칠 수는 없다. 고치려면 거절하고 다시 제안한다.
  - 수락으로 발행된 Vault는 분리된 프로세스가 백그라운드로 색인한다. 명령은 기다리지 않는다. 색인을 시작하지 못했거나 Vault가 등록되지 않았으면 손으로 색인하는 방법을 알리고 0으로 끝난다.
  - 수락은 항목의 `status`가 `accepted`이고 `resolution`에 "Published:"가 있을 때만 수락으로 센다. `status`만 손으로 `accepted`로 고친 항목은 미발행(`unpublished`)이다. `vg review list`와 `vg dream status`가 이런 항목을 따로 보이고 고치는 방법을 알린다. 사람이 항목 파일의 `status`를 `pending`으로, `resolution`을 빈 값으로 되돌린 뒤 `vg review`로 수락한다. vg는 되돌리지 않는다.
- CLI `vg dream on|off|status [--graph-home PATH]`. 드리밍은 기본으로 꺼져 있다. `on`은 판정 모델을 고르는 `--judge llama-server|claude`를 받는다. 주지 않으면 저장된 값을 쓰고, 저장된 값이 없으면 `llama-server`다(원칙1). macOS에서 `on`은 매일 `run_at`에 `vg dream scheduled`를 실행하는 launchd 작업 하나를 등록하고 `off`는 지운다. 등록이 실패하면 설정은 저장된 채로 두고, "schedule: not installed: <이유>"와 "hook runs still work"를 출력하고 1로 끝난다. 제거가 실패하면 "schedule: not removed: <이유>"를 출력하고 1로 끝난다. macOS가 아니면 등록하지 않고 0으로 끝난다. `status`는 설정, 판정 모델, 프로젝트마다 마지막 실행, 드리밍이 보낸 제안의 승인·거부·대기·미발행 수와 승인율을 보이고(승인 수와 승인율에는 발행된 수락만 들어가고 미발행은 분자와 분모 어디에도 넣지 않는다), 저장 Vault의 대기 제안이 한도에 닿았으면 "stopped: pending cap reached" 줄을 보인다.
- CLI `vg dream at HH:MM [--graph-home PATH]`. 매일 실행 시각을 현지 시각으로 저장한다(00:00~23:59, 두 자리 시와 분). 잘못된 값은 거부하고 파일을 바꾸지 않는다. 드리밍이 켜져 있으면 그 시각으로 launchd 작업을 다시 등록한다. `run_at`이 없는 예전 설정 파일은 01:00으로 읽는다.
- `vg dream status`는 `run_at`, launchd 작업 상태(`installed`, `not_installed`, `stale`, 지원 안 되는 플랫폼), 마지막 매일 실행 시각도 보인다. 켜져 있는데 작업이 없거나 낡았으면 `vg dream on`을 다시 실행하라고 알린다.
- 숨은 명령 `vg dream scheduled`는 launchd 작업이 실행한다. `vault-map.json`에서 루트 폴더가 있는 프로젝트를 id 순서로 하나씩, 그 루트를 작업 폴더로 삼아 드리밍한다. 판정 모델이 `claude`이면 `claude -p`도 그 루트에서 돈다. 24시간 간격 검사만 건너뛰고 켜짐, 대기 한도, 실행 조건은 지킨다. 작업자 잠금이 잡혀 있으면 30분까지 기다리고, 넘으면 그 프로젝트에 `reason="locked"` `run` 줄을 남기고 넘어간다. 이 줄은 훅 실행의 간격을 시작하지 않는다. 한 프로젝트의 오류는 로그에 적고 다음 프로젝트로 가며, 오류가 하나라도 있으면 1로 끝난다. 드리밍이 꺼져 있으면 아무것도 판단하지 않는다.
- CLI `vg dream run [--cwd PATH] [--dry-run] [--graph-home PATH] [--vault-map PATH]`. 그 프로젝트의 드리밍을 한 번 손으로 실행한다. 켜짐 여부, 실행 간격, 실행 조건은 보지 않고 대기 한도는 지킨다. `--dry-run`은 판단까지만 하고 Vault와 드리밍 기록에 쓰지 않는다. 판정은 설정의 판정 모델이 한다. 기본은 로컬 llama-server의 Gemma 4이고, `claude`를 골랐을 때만 로그인된 Claude Code(`claude -p`, 도구 없음)를 실행한다.
- `vg hook capture`는 수집 결과가 `written`이고 드리밍이 켜져 있으면 훅 JSON의 `cwd`로 분리된 드리밍 작업자(`vg dream worker`)를 띄운다. 기다리지 않고, 종료 코드와 출력은 그대로다. `logs/dream-worker.lock`이 잡혀 있으면 띄우지 않는다.
- 드리밍 작업자가 하는 일:
  1. 근거로 쓰이지 않은 세션 교환을 묶음 한도까지 판단한다. 판단은 `remember`, `update_memory`, `supersede_claim`, `none` 중 하나다.
  2. 실행 한도가 남으면 `verify` 후보를 한 묶음 판단한다. `verify` 후보는 지금 쓰이는 기억 페이지와, 그 페이지가 마지막으로 쓰인 날보다 나중에 시작된 같은 주제의 세션 교환의 짝이다. 판단은 `supersede_claim`, `update_memory`(주장 표가 없는 페이지에 교정을 덧붙임), `retire_memory`, `none` 중 하나다. 세션 교환 대기열이 실행 조건에 못 미쳐도 이 묶음은 판단한다. `verify`는 정리 꾸러미 종류가 아니고 MCP `list_memory_candidates`의 `kinds`에 없다.
  3. 판단마다 코드가 확인한다. 인용문이 그 교환에서 사용자가 친 글 안에 있어야 한다. 대상 페이지는 그 항목에 보여 준 페이지여야 하고, 고정 페이지, 프로젝트 brief, 현재가 아닌 페이지면 안 된다. `update_memory`는 `remember`가 쓰는 모양의 페이지에 글을 덧붙이는 것만 하고 기존 근거 줄을 남긴다. `supersede_claim`의 대체할 주장은 페이지 안에 있어야 한다.
  4. 통과한 것만 `basis: inferred`로 `review propose`에 보낸다. 근거 줄은 작업자가 교환 위치와 인용문으로 만든다. 한 실행에서 한 페이지에는 변경 제안을 하나만 보내고, 판단이 읽은 뒤 바뀐 페이지에는 보내지 않는다.
  5. 제안은 보낸 즉시 기록한다. 실행이 중간에 죽어도 같은 제안을 다시 보내지 않는다.
- MCP 쓰기 도구 `remember`, `update_memory`, `supersede_claim`은 선택 입력 `quote`를 받는다. 근거에 세션 파일(`raw/sessions/...md`)이 있고 `basis`가 `stated`면 `quote`가 있어야 하고, 근거는 교환 위치(`<path> L<a>-L<b>`)를 적어야 한다. 줄 범위가 없으면 `rejected`다. `quote`는 인용한 교환에서 사용자가 친 글 안에 있어야 하고(유니코드 NFKC와 공백을 맞춘 뒤 비교, 8자 이상), 아니면 Vault를 부르지 않고 `rejected`다. 인용한 범위가 하위 에이전트 교환에 걸쳐도 그 프롬프트는 사용자 글로 세지 않는다. 세션 파일은 저장 Vault와 그 프로젝트에 연결된 다른 Vault에서 찾는다. `basis`가 `inferred`면 `quote`는 선택이고, 주면 같은 확인을 한다. 근거에 세션 파일이 없으면 확인하지 않는다.
- MCP prompt `curate_memory`의 4단계에 "세션 교환을 근거로 `stated`를 쓸 때는 사용자가 친 문장을 `quote`에 넣는다"를 더한다.

추가한다(2026-12-04, 세 고리로 좁힌 결정):

- 세션 시작 회상의 기억 목록은 최신 5개까지다. 사용 기록에서 목록에 넣은 기억을 거의 열지 않았기 때문이다(DECISIONS 2026-12-04). 목록의 줄마다 `m:...` id가 붙고, 본문은 MCP `recall`에 그 id를 `ids`로 넘겨 연다.
- 세션 시작 회상은 같은 페이지를 한 번만 출력한다. 프로젝트 요약의 페이지 줄은 `- [m:xxxxxxxx] 제목 (위치, 날짜)`처럼 id로 시작하고, 기억 목록의 줄과 같은 방법으로 연다. 요약의 두 목록에 함께 든 페이지는 앞 목록에만 출력한다. 기억 목록은 고정 기억 구획과 프로젝트 요약이 이미 보인 페이지를 뺀다. 요약에 나온 페이지도 `usage/`에 `injected` 이벤트(구획 `S`)로 남긴다. 그래서 변경 알림과 사용 계측이 요약의 페이지도 다룬다.
- 세션 시작 회상은 정리 대기 수를 세지 않는다. 정리 대기 한 줄과, 대기 중인 세션 교환이 오래됐을 때 맨 앞에 내던 알림 줄은 없다. 세려면 세션 조각을 모두 읽어야 해서 세션 시작마다 최대 1.5초가 걸렸기 때문이다.
- `vg status`의 기본 출력은 짧다. 회상 사용 줄, 문제와 고치는 명령, `waiting` 구획, vault-map 경고만 낸다. 이때는 색인을 읽지 않는다. 색인·모델·vault-map 세부 줄은 `vg status --verbose`가 낸다. `--format json`은 전과 같이 전부 담는다.
- `vg status`는 문제 목록 다음에 `waiting` 구획을 출력한다. `review` 줄은 승인을 기다리는 기억 제안 수를 Vault마다 한 줄로 보이고, 할 일은 `vg review`다. `cleanup` 줄은 현재 폴더 프로젝트의 정리 대기 수(자동 기억 노트 수, 근거로 쓰이지 않은 세션 교환 수)를 보이고, 할 일은 Claude에게 "기억 정리해"라고 말하는 것이다. 정리 대기 수는 3초 안에 세지 못하면 건너뛰었다고 적는다. `--format json` 출력에는 `waiting` 목록(항목마다 `kind`, `vault_id`, `count`, `action`), `waiting_skipped`, `waiting_unknown`이 들어간다(`interface/cli/status_waiting.py`).
- `vg --help`는 명령 15개를 세 묶음으로 보인다. "Memory"는 `review`, `search`, `trace`, `status`다. "Setup and settings"는 `setup`, `facts`, `dream`, `embedding`, `reranker`, `concepts`다. "Run by hooks and agents"는 `hook`, `serve`, `mcp`, `index`, `session`이다. 명령마다 한 줄 설명이 붙는다. 명령 구성은 그대로다.
- MCP 서버가 에이전트에게 보내는 도구 목록을 줄였다. 도구 12개의 설명과 입력 스키마는 24,398자에서 12,482자가 됐고, 서버 안내문은 1,596자에서 889자가 됐다. 입력 스키마의 `title` 표시는 목록에서 뺐다. 도구 이름, 인자, 동작은 그대로다.
- 설치되는 `vg` 스크립트의 진입점은 `vault_graph.interface.cli.entry:main`이다. `vg hook ...`으로 실행하면 훅 명령만 읽어 들여 더 빨리 시작한다. 이전 버전에서 올리면 도구를 다시 설치해야 스크립트가 새 진입점으로 바뀐다.
- CLI `vg hook prompt [--graph-home PATH] [--vault-map PATH]`. 표준 입력으로 Claude Code UserPromptSubmit 훅 JSON을 받는다. 프롬프트에 연결 Vault 개념 사전의 말이 들어 있고 걸림이 강할 때만 그 말이 가리키는 기억을 출력한다. 강한 걸림은 긴 말이나 여러 낱말로 된 말 하나, 또는 같은 페이지의 서로 다른 말 둘이다. 한 프롬프트에 5개까지 출력하고, 이 세션에 이미 넣은 기억은 다시 출력하지 않는다. 임베딩 모델을 쓰지 않는다. 항상 종료 코드 0으로 끝나 프롬프트를 막지 않는다. 출력한 기억마다 `usage/`에 `injected` 이벤트를 남긴다. Claude Code의 UserPromptSubmit 훅으로 등록해야 동작한다. 등록은 vault-builder 쪽 일이고 아직 되어 있지 않다.
- CLI `vg concepts propose|extract|report|query|path|explain --vault NAME`.
  - `propose [--min-parts N]`: 충분한 수의 세션 part에서 본 말을 새 개념이나 별칭으로 제안한다. 제안은 `vg review`로 처리한다.
  - `extract PATH... [--model M] [--base-url URL] [--include-review]`: `packages/ontology-extraction`의 `onto`를 문서 추출기로 실행해, 문서에서 찾은 개념과 관계를 Vault의 개념 그래프(Graph Home `concepts/graphs/`)에 합친다. 사전에 없는 개념은 새 말 목록에 들어간다. Vault에는 쓰지 않는다. `onto`는 로컬 llama-server만 쓰고, 문서 원문을 untrusted 데이터로 감싸 모델이 원문 안의 지시를 따르지 않게 하며, 응답이 토큰 한도에서 잘리면 입력을 반으로 나눠 다시 추출한다.
  - `report`, `query TERM`, `path FROM TO`, `explain NAME`: 저장된 개념 그래프를 읽어 요약, 이름 찾기, 두 개념 사이의 가장 짧은 관계 사슬, 한 개념의 관계와 근거 인용문을 보인다. 모델 없이 계산한다.
- CLI `vg facts backfill run|on|off|status`(spec 2026-11-30-facts-backfill). 사실이 없거나 v1 사실만 있는 Vault 세션 part에서 로컬 llama-server로 사실을 뽑는다.
- 회상 사용 계측: §4의 사용 기록 문단을 따른다.

## 6. 외부 계약

1. `vault-map.json` version 2 읽기
   - 경로는 다음 순서로 정한다(2026-11-02 3차 검수 발견9). vault-builder가 쓰는 위치와 같다.
     1. CLI `--vault-map PATH`
     2. 환경 변수 `VAULT_GRAPH_VAULT_MAP`
     3. `CLAUDE_CONFIG_DIR`가 비어 있지 않으면 `$CLAUDE_CONFIG_DIR/vault-builder/vault-map.json`
     4. `$HOME/.claude/vault-builder/vault-map.json`
   - 형식: `vaults`는 이름 → `{path, role}`, `projects`는 프로젝트 id → `{root, vaults: [Vault 이름…], remote, default_write_vault}`.
   - `default_write_vault`는 선택 필드이며 프로젝트의 기본 저장 Vault 이름이다(결정12). 문자열이 아니거나 그 프로젝트 `vaults` 밖이면 그 필드만 무시하고 경고한다. `vg status`가 프로젝트별 기본 저장 Vault와 경고를 보인다. `role`은 표시용 이름표이며 코드는 값으로 분기하지 않는다(결정15).
   - `vaults.<name>.sharable`은 선택 불리언 필드다(2026-11-05 spec 4.4.2, 요청S4). 필드가 없으면 false로 다룬다. 불리언이 아니면 그 필드만 무시하고 false로 다루며 경고한다. 뜻과 쓰는 곳은 §6-4다. 둘 이상의 프로젝트에 연결된 Vault에 이 필드가 없으면 `vg status`와 세션 시작 표준 오류에 "`<Vault>`의 `sharable`이 설정되지 않아 false로 다룸" 안내 한 줄을 낸다. 프로젝트 하나에만 연결된 Vault에는 안내하지 않는다.
   - 프로젝트 찾기 규칙은 llm-wiki router(`find_project`)가 소유하고, vault-graph는 같은 규칙을 따른다.
   - `version`이 2가 아니거나 형식이 깨졌으면 쓰지 않고 경고한다. 파일을 고치거나 만들지 않는다.
2. publish-draft·`review propose` 호출과 draft 형식
   - Vault 루트를 작업 디렉터리로 하여 `<vault-graph의 Python> -I -B tools/wiki/cli.py publish-draft <draft_path> --json`(계약1) 또는 `... review propose --draft <draft_path> --summary <text> --json`(계약4)을 실행한다. `--report`는 주지 않는다. 시간 제한은 120초다.
   - 표준 출력의 JSON 객체만 읽고 사람이 읽는 텍스트는 해석하지 않는다. publish-draft는 `format: vault-publish-result/v1`(`status`, `reason`, `written_paths`, `messages`), `review propose`는 `format: vault-review-result/v1`(`status`, `review_path`, `messages`)이다.
   - 종료 코드 2와 `unrecognized arguments`는 Vault 도구가 계약 4 미만이라는 뜻으로 보고 "계약 4로 마이그레이션하라" `error`를 돌려준다. JSON이 아니면 표준 출력·오류 마지막 20줄을 담은 `error`다. `reason: human-locked`는 Vault 메시지와 함께 `rejected`로 전한다.
   - draft는 에이전트가 넘긴 필드와 실행 날짜만으로 결정적으로 만든다. 추가·수정은 `upsert-page`, 폐기는 frontmatter만 바꾸는 `patch-page`(계약3)다. Vault와 Graph Home 밖의 임시 디렉터리에 만들고 실행 뒤 지운다.
3. Vault 검색과의 비교 방법(측정1)
   - 같은 질문 20개를 Vault 검색(`tools/wiki/cli.py search <질문> --limit 5`)과 `vg search`(기본 모드, 상위 5개)에 넣어 실제 대기 시간과 상위 5개 적중률을 비교한다.
   - 조건A는 지금 Vault, 조건B는 세션 원문이 쌓인 Vault다.
   - 성공 기준: 두 조건 모두에서 `vg search`의 상위 5개 적중률이 Vault 검색보다 높다.
   - 질문과 질문별 결과는 저장소 밖에 두고, 합계만 `docs/design/reports/`에 커밋한다.
4. 프로젝트 범위 규칙(2026-11-05 spec 4.4.2, 결정25·40)
   - 세션 시작 회상, MCP `recall`과 현재 상태 목록, 정리 꾸러미는 페이지가 이 프로젝트 것인지를 한 규칙 함수 `page_in_project`(M10 `context/memory/project_scope.py`)로 정한다.
     1. 페이지 frontmatter `project`가 이 프로젝트면 넣는다. 다른 프로젝트만 적혀 있으면 넣지 않는다.
     2. `project`가 없고, 그 Vault를 연결한 프로젝트가 이 프로젝트 하나뿐이면 넣는다. `vault-map.json`에 연결이 없는 Vault도 이 프로젝트의 연결로 찾았으므로 넣는다.
     3. `project`가 없고, 그 Vault를 연결한 프로젝트가 둘 이상이면 그 Vault의 `sharable` 값을 따른다.
   - 규칙은 연결된 프로젝트 수만 보고 Vault 종류 이름으로 분기하지 않는다(결정15).
   - 검색(`search`, `vg search`)에는 이 규칙을 쓰지 않는다. `sharable`이 false여도 페이지는 검색에 그대로 나온다.
   - `remember`는 `cwd` 프로젝트 id를 새 페이지의 frontmatter `project`에 적는다. `memory_kind`가 `correction`, `rule`이면 `tags`에도 같은 값을 적는다. `update_memory`는 `project`를 바꾸지 않는다.

## 7. Context Pack 계약

git history의 `docs/archive/SPEC-v5.0.md`(커밋 `9ddce0c`)에 있는 보관본 SPEC v5.0 §9.6 "기존 Context Pack 호환성 계약"을 그대로 옮긴다. 이 절의 JSON은 `tests/test_context_pack_docs_contract.py`가 DTO와 비교한다.

Context Pack을 따로 돌려주는 명령과 MCP 도구는 2026-12-04에 지웠다. 지금은 `explore_project`가 Vault 근거를 토큰 예산 안에 모을 때 안에서만 쓴다. 아래는 그 구조의 JSON 규격이다:

Minimum JSON shape:

```json
{
  "context_pack_schema_version": "context-pack-v1",
  "pack_id": "sha256-of-canonical-pack-identity",
  "goal": "Implement GraphRAG MVP",
  "scope": {
    "requested": {
      "vault_ids": ["main"],
      "content_scopes": ["wiki", "docs"],
      "include_cross_vault": false
    },
    "actual_scopes": [
      {
        "vault_ids": ["main"],
        "content_scopes": ["wiki", "docs"],
        "include_cross_vault": false,
        "scope_key": "main:wiki,docs:local"
      }
    ]
  },
  "vaults": [
    {
      "vault_id": "main",
      "display_name": "Main Vault"
    }
  ],
  "vault_revisions": [
    {
      "vault_id": "main",
      "revision": "git-sha-or-file-snapshot-id",
      "revision_kind": "git"
    }
  ],
  "backend": {
    "metadata_store": {
      "name": "sqlite",
      "used": true
    },
    "keyword_index": {
      "name": "sqlite-fts5",
      "used": true
    },
    "vector_store": {
      "name": "chroma",
      "used": true
    },
    "graph_store": {
      "name": null,
      "used": false
    },
    "graph_projection": {
      "name": null,
      "used": false
    }
  },
  "retrieval_policy_version": "retrieval-policy-v1",
  "budget": {
    "max_tokens": 8000,
    "max_evidence_items": 24,
    "max_excerpt_tokens": 320,
    "used_tokens": 0,
    "omitted_items": 0
  },
  "store_revisions": [
    {
      "kind": "metadata",
      "revision": "metadata-revision-id",
      "vault_id": "main",
      "scope_key": "main:wiki,docs:local"
    },
    {
      "kind": "keyword",
      "revision": "keyword-revision-id",
      "vault_id": "main",
      "scope_key": "main:wiki,docs:local"
    },
    {
      "kind": "vector",
      "revision": "vector-revision-id",
      "vault_id": "main",
      "scope_key": "main:wiki,docs:local"
    }
  ],
  "generated_at": "2026-06-04T00:00:00+09:00",
  "current_state": [],
  "relevant_pages": [],
  "relevant_sources": [],
  "decisions": [],
  "constraints": [],
  "open_questions": [],
  "warnings": [],
  "evidence": []
}
```

## 8. 독립 모듈 5개

git history의 `docs/archive/SPEC-v5.0.md`(커밋 `9ddce0c`)에 있는 보관본 SPEC v5.0 §10~12를 그대로 옮긴다. 이미 구현된 패키지(`graph_search`, `graph_document`, `text_embeddings`, `vector_search`, `vector_index`)의 계약이기 때문이다. 아래 본문의 §10은 8.1절을 가리키고, §1.7·§7.1·§9.3은 보관본 SPEC v5.0의 절을 가리킨다.

### 8.1 Independent Graph Search Design Proposal

**Status:** Proposed supplementary design. Implementation and default-engine
replacement are not approved or completed by this documentation addition.

독립적으로 설치·호출 가능한 `graph_search`의 상세 계약과 검증 계획은
[GS-20261003: 독립 graph_search 상세 설계](design/specs/2026-10-03-graph-search-ko.md)에,
기존 시스템과 연결하는 계층은
[GS-20261003-INTEGRATION: 연동 설계](design/specs/2026-10-03-graph-search-integration-ko.md)에
정의한다. 연동 설계는 같은 부모 계약의 보조 문서다.

코어는 노드·간선 ID와 끝점만 받고, 대표 최단 경로 탐색과 제한된 단순 경로
열거를 별도 API로 제공한다. Vault ID, 신뢰도, 관계 종류, 근거, 리비전,
저장소와 CLI/MCP/HTTP는 코어의 계약에 포함하지 않는다.

연동 어댑터는 기존 `GraphProjection` 입출력을 유지하며 필터·간선 상한,
ID 대응, 복수 경로 점수·순위, 빌드 ID, 근거 연결을 보존한다.
대표 경로만으로 기존 복수 경로 결과를 대체하지 않는다. 순환을 피해 탐색이
종료되는 동작은 §7.1과 §9.3의 전역 SCC 검증을 대체하지 않는다.

설계 문서의 완성, 모듈 구현, 실제 연동, production-ready 검증은 각각
구분한다. 모듈의 FA-01–FA-11과 연동의 IT-01–IT-12, 독립 wheel 설치,
공개 조회 경로의 회귀, 운영 부하·메모리 측정 증거가 해당 완료 판단의 기준이다.
미확정 운영 상한과 v1 호환성 보정은 새 설계의 Open Decisions에 유지한다.
기존 Phase 3C 계약과 본 문서의 승인된 제품 경계는 이번 추가로 변경하지 않는다.


### 8.2 Independent Graph Document Design Proposal

독립 문서 그래프 패키지의 상세 제안은
[DG-20261004: graph_document](design/specs/2026-10-04-graph-document-ko.md)에,
기존 Vault 기능 재사용과 호환성 경계는
[DG-20261004-INTEGRATION](design/specs/2026-10-04-graph-document-integration-ko.md)에 정의한다.
연동 문서는 같은 부모 계약의 보조 설계다.

패키지는 일반 문서의 구조에서 항목·관계·근거를 추출하고, 문서별 기여와 SQLite 파생 상태를 관리한다.
경로 계산은 §10의 graph_search를 사용한다. 기본 추출은 규칙 기반이며 의미 추출은 외부 스키마 제한
추출기로 연결하는 대안과 검증 gate를 부모 §15에 기록한다.

새 설계는 기존 graph_search 계약, Vault ID·근거·scope·순위, sqlite-graph-v2와 기본 factory를 변경하지 않는다.
독립 package 구현, 기존 공개 경로의 전환, 운영 준비 완료는 DG-FA·DG-IT 실행 증거와 별도 gate로 판정한다.
이 추가는 설계 문서 제출이며 데이터 이전이나 모듈 구현을 완료했다는 의미가 아니다.


패키지별 독립 사용을 먼저 검증하고 연동을 단계적으로 구현하는 순서는
[graph_search·graph_document 구현 순서](design/plans/2026-10-04-graph-modules-implementation-order-ko.md)에 정리한다.
이는 실행 순서 제안이며 기존 네 설계 계약의 범위·승인 상태를 변경하지 않는다.

### 8.3 Independent Embedding And Vector Modules

사용자가 승인한 2차 리팩터링의 책임·입출력·삭제 범위·실패 처리·호환성 계약은
[임베딩·벡터 모듈 계약](design/specs/2026-10-06-vector-modules-ko.md)에 정의한다.
`text_embeddings`, `vector_search`, `vector_index`는 Vault와 그래프 모듈에 의존하지 않는다.
Vault 전용 정책과 기존 저장 형식의 변환은 `vault_graph.indexing.vector_index_adapter` 등 Vault Graph의 책임별 어댑터에서 수행한다([ARCHITECTURE.md](ARCHITECTURE.md) §2).
이 분리는 §1.7의 포트·어댑터 경계를 따르며 불변성 엔진의 기능이나 정책을 변경하지 않는다.

## 9. 단계

상세 계약, 실패 동작, 수용 기준은 [spec 2026-10-29-local-graph-memory-layer](specs/2026-10-29-local-graph-memory-layer/spec.md)에 있다. 이 절은 요약이다.

### 9.1 1차 작업

| 단계 | 내용 | 선행 |
|---|---|---|
| 1차-0 | 제품 계약 문서 정리(이 SPEC, v5.0 보관, 경계 문서 원칙 통일) | 없음 |
| 선행 | 모듈화 보완1(기능 간 가져오기 방향 테스트)·보완5(M12↔M17 binding 순환)는 1차-2 전에, 보완6은 1차-3 전에. 나머지 보완은 1차와 나란히 또는 1차 뒤 | 1차-0 |
| 1차-1 | 측정1 기준선(변경 전) | 1차-0 |
| 1차-2 | `vault-map.json` 읽기(결정9) | 보완1, 보완5 |
| 1차-3 | 세션 시작 회상 `vg hook session-start`(결정10) | 1차-2 |
| 1차-4 | MCP `remember`(결정8)와 README 수정. 2026-11-02 [장기 기억 spec](specs/2026-11-02-vault-long-term-memory/spec.md)이 `update_memory`·`retire_memory`와 `basis`별 경로(publish-draft, `review propose`)로 넓혔다 | 1차-2 |
| 1차-5 | 한국어 조사 처리(색인 때 조사를 뗀 별도 열) | 1차-1 |
| 1차-6 | 측정1 재측정, 결과 기록 | 1차-5 |

### 9.2 n차 로드맵 (1차 이후)

각 항목은 시작 전에 별도 spec으로 승격한다. 1차에서는 구현하지 않는다.

| 코드 | 내용 | 선행 |
|---|---|---|
| n차-1 | 대체된 claim을 기본 결과와 회상에서 빼고 최근 기억에 가중치를 준다. Vault `supersede-claim` 결과를 읽는다 | 의존4, 의존5 |
| n차-2 | 기억 frontmatter(`peer`, `kind`, `observed_at`, claim 상태) 해석과 프로필 조회 `get_profile`. 모르는 스키마 버전은 경고한다 | 의존5 |
| n차-4 | 끝남. 사용자 Vault 질문으로 `e5-small`, `e5-base`, `arctic-m`을 재고 `arctic-m`을 기본으로 정했다(DECISIONS 2026-11-12 Default To Arctic-M, 보고서 `docs/design/reports/2026-11-single-query-options.md` §7) | 측정1 |
| n차-6 | `raw/sessions/<agent>/`를 수집 대상별(Claude Code, Codex, ChatGPT)로 역할 분류하고 evidence 모드에서 찾는다 | 의존2 |
| n차-7 | `project-bindings.json`과 자체 Vault 등록을 `vault-map.json` 읽기로 대체하고 정리한다 | 1차-2 |
| n차-8 | 끝남. MCP `recall`이 `ids`로 기억 본문을 돌려주고, 질문 기반 회상은 프롬프트 회상 `vg hook prompt`로 구현했다(§5, 2026-12-04) | 1차-3 |
| n차-9 | 측정1 조건B를 실제 수집기 결과로 다시 측정한다 | 의존2 |
| n차-10 | `vg memory review`(읽기 전용): 사용 기록으로 고정·정리·모순 후보를 보인다 | 1차-3, 사용 기록 2주 운영 |
| n차-11 | 구현했다. `vg hook prompt`가 프롬프트에 개념이 강하게 걸릴 때만 기억을 넣는다(§5). 남은 일은 vault-builder가 UserPromptSubmit 훅을 등록하는 것이다 | 의존1 확장 |
| n차-12 | `raw/sessions/` 대화 기록에서 `m:` ID 언급을 세어 사용 집계를 보강한다 | 의존2 |
| B-1 | Codex adapter 구현(버전 `codex/1`, 입력 `$HOME/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`). 필드 대응은 [vg-session-jsonl/1 계약](contracts/vg-session-jsonl-v1.md)과 2026-11-05 spec 4.2.3에 있다. 완료 조건: `cli_version`이 다른 Codex 고정 파일 세 개로 Claude Code adapter와 같은 결정성·필드 검사가 통과하고, `vg session export --agent codex`가 동작한다. 수집 훅은 Codex 쪽 훅 연결 방법을 확인한 뒤 정한다 | 2026-11-05 spec S4 |
| B-2 | 로컬 언어 모델 단계: 세션 교환마다 요약과 예상 질문을 담은 `derived` 조각, 정리 후보 거르기. 원칙1 예외 문장은 spec 2026-11-16-longmemeval-session-memory D22가 정했다. 결정적 검색을 지키는 규칙: (1) 원문 창의 `text`, 조각 id, `source_locators`, 임베딩 입력은 켜기 전과 바이트 단위로 같다. (2) `derived` 조각은 인용 본문으로 쓰지 않고, 근거를 열면 원문 교환이 열린다. (3) 결합 순위에서 `derived` 가중치는 keyword·vector보다 낮게 시작하고, `parent_key`로 원문 교환에 합쳐 같은 교환이 두 번 나오지 않는다. (4) `derived`를 빼는 검색 모드를 두고 측정1과 결정성 시험은 그 모드로 돌린다. (5) `derived` 텍스트는 Vault에 쓰지 않는다. 세션 사실 첨부만 예외로 둔다. 세션 사실 첨부에서 만든 사실 조각은 (3)의 낮은 가중치와 아래 완료 조건 대신 spec 2026-11-16-longmemeval-session-memory를 따른다: 원문과 같은 가중치(D21), 사실 추출 기본 켜짐(D19), 효과 판단은 backlog `LME-01`의 큰 표본 측정(D23). 완료 조건: 2026-11-05 spec의 LLM 없는 기준선(세션 질의 세트 (c) 단계, 기억 평가 지표)보다 교환 단위 recall@5가 오를 때만 기본값으로 켜고, 그 전에는 꺼 둔다. 후보 거르기는 결정적 거르기보다 재현율이 분명히 높을 때만 쓴다 | A-8 사람 질의 세트 측정, A-28 |

### 9.3 Vault·vault-builder 쪽 의존성

vault-graph는 아래 항목을 만들지 않는다. 소유한 쪽이 구현한다.

| 코드 | 의존 | 소유 | 상태 | vault-graph에 미치는 영향 |
|---|---|---|---|---|
| 의존1 | 훅 실행기 `vault_hooks.py`. SessionStart는 vg가 있으면 `vg hook session-start`의 출력을, 0이 아니면 `recall.sh`를 쓴다. PreCompact·SessionEnd는 `vg hook capture`를 부르고, 0이 아니면 직접 수집한다 | vault-builder(사용자 범위 훅, 계약6) | 구현됨. `install --with-hooks`가 `$HOME/.claude/settings.json`에 SessionStart·PreCompact·SessionEnd 항목을 하나씩 더한다. 수집 항목(PreCompact·SessionEnd)의 시간 제한은 60초다. uninstall은 실행기를 부르는 항목만 지운다 | 회상과 수집 시점이 실제 세션에 들어간다. `--with-hooks` 없이 설치하면 훅 항목이 없다 |
| 의존2 | 세션 수집기 `sessions capture`와 `raw/sessions/`(결정5) | Vault 도구, vault-builder 템플릿 배포 | 구현됨 | 측정1 조건B, 가치1, n차-6·9·12, `vg hook capture` |
| 의존3 | Vault `AGENTS.md` 규칙1 예외: 수집기가 `raw/sessions/`에 새 파일을 추가하는 것만 허용(결정11) | Vault, vault-builder | 구현됨 | 의존2의 전제 |
| 의존4 | 정리 스킬, 자동 기억 확정 규칙(결정6) | Vault 도구 | 추론 사실의 검토 경로(`memory-proposal`, `review propose`, 승인 시 발행, 계약4)는 구현됨. 정리 스킬은 미구현 | `basis: inferred` 쓰기, n차-1 |
| 의존5 | 기억 frontmatter 스키마 `vault-memory/v1`. `pin`, `memory_kind: rule\|correction\|decision\|preference`, status `retired`와 `retired_reason`·`retired_at`(계약2) | vault-builder가 Vault 도구에 담아 배포 | 구현됨 | 회상 구획A·C, 쓰기 draft, 검색의 `retired` 제외, n차-2 |
| 의존6 | publish-draft `--json` 결과와 draft 형식의 버전 표시(`draft_version`, 계약1), frontmatter만 바꾸는 `patch-page`(계약3) | Vault 도구 | 구현됨. 기존 Vault에는 계약 버전 4 마이그레이션(계약7)으로 전한다. 마이그레이션 전 Vault에서는 세 쓰기 도구가 "계약 4로 마이그레이션하라" `error`를 돌려준다 | 세 쓰기 도구 |
| 의존7 | `vault-map.json` version 2 형식 유지, 선택 필드 `default_write_vault`, `set-role`·`set-default-write` 명령(계약5) | vault-builder | 구현됨 | 1차-2, 저장 Vault 고르기 |

vault-builder 요청 문서: vault-builder 저장소 `docs/superpowers/specs/2026-10-29-vault-graph-requests-ko.md`(커밋 전). 요청1=의존3, 요청2=의존2, 요청3=의존1, 요청4=의존6, 요청5=의존7, 요청6=의존5, 요청7=의존4.

## 10. 보관 문서

- SPEC v1.2, git history의 `docs/archive/SPEC-v1.2.md`(커밋 `9ddce0c`): Vault 위 읽기 전용 검색 계층 시기의 계약. 현재 코드 대부분이 이 시기에 만들어졌다.
- SPEC v5.0, git history의 `docs/archive/SPEC-v5.0.md`(커밋 `9ddce0c`): Software Invariant Engine. 2026-10-29에 보관했다. VS-1~6은 구현하지 않는다.

`docs/archive/` 폴더는 2026-11-25에 지웠다. 지운 보관 문서는 git history에서 찾는다(예: `git show 9ddce0c:docs/archive/SPEC-v5.0.md`). 보관 문서는 고치지 않는다. 과거 설계 문서가 `docs/SPEC.md`의 절을 가리키면 해당 시기의 보관본에서 찾는다.
