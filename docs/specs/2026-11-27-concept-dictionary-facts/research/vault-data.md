# Vault의 제목·별칭과 검토 대기열

2026-11-27에 `$HOME/vaults/sgp-981-app`, `$HOME/vaults/vault-graph`, vault-builder main(73ed3a7)을 읽어 확인했다.

### X11. 개념 페이지는 템플릿이 넣은 세 개뿐이고 별칭이 있는 페이지는 모두 결정 페이지다
- source: $HOME/vaults/sgp-981-app/wiki/concepts/, $HOME/vaults/vault-graph/wiki/concepts/

sgp-981-app은 wiki 50쪽(결정 27, 지도 7, 시스템 4, 개념 3, 원천 3, 작업 흐름 2), vault-graph는 24쪽(결정 8, 지도 7, 개념 3, 작업 흐름 2)이다. 개념 세 쪽(`compiled-knowledge`, `llm-maintained-wiki`, `source-of-truth`)은 두 Vault에 똑같이 있고 별칭이 없다. 별칭이 있는 페이지는 sgp-981-app 20쪽, vault-graph 1쪽이고 모두 결정 페이지다.

### X12. 제목은 거의 영어이고 별칭은 한국어 질문 말투와 영어 식별자가 섞여 있다
- source: $HOME/vaults/sgp-981-app/wiki/decisions/, $HOME/vaults/vault-graph/wiki/decisions/

제목 중 한국어가 든 것은 Vault마다 하나다. 별칭 예: "카카오 회원 연결 실패", "worktree pub get", "PR 110", "FgIntroPage", "다국어 검색 근본 원인".

### X13. Vault 개념 페이지는 공통 필수 칸만 있고 `aliases`는 목록인지만 검사한다
- source: $HOME/workspace/vault-builder/tools/wiki/lib/schema.py, $HOME/workspace/vault-builder/tools/wiki/lib/lint.py, $HOME/workspace/vault-builder/tools/wiki/lib/merge.py

필수 칸은 title, type, status, created, updated, owner, summary, source_count, tags, related, confidence, quality다. `aliases`는 선택이고 목록이어야 한다. 겹침 검사는 없고, 두 페이지가 별칭을 공유하면 merge 후보가 된다.

### X14. 검토 대기열로 개념 페이지를 새로 제안하거나 별칭을 더할 수 있다
- source: $HOME/workspace/vault-builder/tools/wiki/lib/review.py, $HOME/workspace/vault-builder/tools/wiki/cli.py

`review propose --draft`가 `upsert-page`(새 `wiki/concepts/x.md`) 또는 `patch-page`(frontmatter `aliases` 교체) draft를 받는다. `aliases`는 통째로 바뀌므로 draft에 기존 별칭을 함께 넣어야 한다. 수락 때 대상 파일 해시가 바뀌었으면 `target-changed`로 거절한다. 여러 페이지를 한 제안에 담을 수 있는지는 확인하지 못했다.

### X15. 지금 사실 파일은 모두 v1이고 개념 줄이 없다
- source: $HOME/vaults/sgp-981-app/raw/sessions/claude-code/, $HOME/vaults/vault-graph/raw/sessions/claude-code/

sgp-981-app 42개, vault-graph 17개, 모두 `vault-session-facts/v1`이다. 2026-11-27 기준 다섯 Vault에서 최근 사흘 동안 사실 파일 38개가 새로 생겼다. 설치된 vg는 v0.8.1이고 설정은 추출기 `claude`다.

### X20. arctic-m으로 교환 하나를 임베딩하는 데 약 83ms, 최대 메모리 약 1.1GB가 든다
- source: 2026-11-27 측정, scratchpad 스크립트(`FastEmbedTextEmbeddings`, `cpu_mem_arena=False`, `local_files_only=True`), sgp-981-app에서 가장 큰 part

개념 이름 300개를 문서로 임베딩하는 데 모델 적재 포함 1.3초, part 앞부분을 2000자씩 자른 40조각을 query로 임베딩하는 데 3.3초(조각당 83ms)가 걸렸다. 프로세스 최대 RSS는 약 1.1GB다. e5-small은 이 컴퓨터에 받아 둔 모델이 없어 재지 못했다.

### X16. `review propose`는 페이지 하나짜리 draft만 받고 `memory-proposal` 항목을 만든다
- source: $HOME/workspace/vault-builder/tools/wiki/lib/memory_proposal.py:104-153, 187-188, $HOME/workspace/vault-builder/tools/wiki/lib/draft.py:49-50, 203-226, src/vault_graph/interface/cli/review_commands.py:269-303
- basis: X14

2026-11-27에 vault-builder main 73ed3a7을 읽었다. `propose`는 `apply_draft(dry_run=True)`로 draft를 검사하는데, 이 함수는 `upsert-page`나 `patch-page` 한 장만 받는다. `batch-upsert-pages`는 받지 않는다. 그래서 X14에서 확인하지 못한 "한 제안에 여러 페이지"는 안 된다. 만든 항목의 `type`은 늘 `memory-proposal`이고 id는 `<오늘 날짜>-memory-<draft sha256 앞 8자>`다. 같은 날 같은 draft를 다시 내면 "already exists"로 거절한다. `vg review`는 `type: memory-proposal`인 항목을 모두 읽으므로, 개념 페이지 제안도 코드를 바꾸지 않고 목록에 나오고 수락된다.

### X17. Vault는 `type: concept`을 받고 색인 페이지에 `## Concepts` 칸이 있다
- source: $HOME/workspace/vault-builder/tools/wiki/lib/schema.py:9-49, $HOME/workspace/vault-builder/tools/wiki/lib/lint.py:28-39, $HOME/vaults/sgp-981-app/wiki/index.md:48-52

`ALLOWED_TYPES`에 `concept`이 있고, 상태 값은 `seed`, `active`, `stable`, `contested`, `deprecated`, `retired`다. 템플릿 개념 세 쪽은 vault-builder 린트가 색인에 꼭 있어야 하는 링크로 정해 둔 운영 페이지다. sgp-981-app 색인의 `## Concepts` 칸에는 이 세 쪽만 있다.
