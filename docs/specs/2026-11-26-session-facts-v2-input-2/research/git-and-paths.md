# 교환의 파일 경로와 git 도구

2026-11-26에 a53039c 코드와 vault-graph Vault의 part 파일을 읽어 확인했다.

### X12. 교환 메타 `files=`는 URL 인코딩한 절대 경로를 쉼표로 잇는다
- source: src/vault_graph/indexing/ingestion/session_exchange_v2_chunker.py:661, $HOME/vaults/vault-graph/raw/sessions/claude-code/2026-11-25-68d8055e-74d1-4710-94b3-0899260342e1-part2.md:822

색인의 교환 조각기는 `files=` 값을 `,`로 나누고 항목마다 `unquote`한다. 실제 part에는 `$HOME/.bake/...`처럼 git 밖 파일과 `$HOME/workspace/vault-graph/.worktrees/<이름>/...`처럼 worktree 안 파일이 함께 있다. 값이 빈 `files=`도 많다.

### X13. part frontmatter에 세션의 작업 폴더 `cwd`가 있다
- source: $HOME/vaults/vault-graph/raw/sessions/claude-code/2026-11-25-68d8055e-74d1-4710-94b3-0899260342e1-part2.md:8

예시 part의 `cwd`는 worktree 폴더다. 이 worktree는 세션이 끝난 뒤 지워질 수 있다.

### X14. `normalize_remote`는 호스트 remote를 `host/path`로, 로컬 remote를 절대 경로로 바꾼다
- source: src/vault_graph/operation/integration/vault_map.py:333-364, 130-140

scp 꼴(`git@host:owner/name.git`)과 URL 꼴은 호스트를 소문자로 바꾸고 `.git`과 앞뒤 `/`를 뗀 `host/path`가 된다. URL의 포트와 사용자는 빠진다. 로컬 경로와 `file://`는 절대 경로가 된다. 경로 부분의 대소문자는 그대로다. 지금은 vault map이 두 remote가 같은 저장소인지 비교할 때만 쓴다. `origin_url(root)`가 `remote.origin.url`을 읽는다.

### X15. `run_git`은 git 명령 하나를 돌리고 실패하면 None을 돌려준다
- source: src/vault_graph/operation/scope/git_command.py:13-28

표준 출력을 앞뒤 공백 없이 돌려준다. git이 없거나 0이 아닌 코드로 끝나거나 시간이 넘으면 None이다. 표준 입력은 받지 않는다. 시간 제한은 부르는 쪽이 정하고 기본은 없다.

### X16. 이 저장소의 `origin` 호스트는 SSH 설정 별명이다
- source: brief (2026-11-26-session-facts-v2-input-2)

`origin`은 `git@me.github.com:cutehackers/vault-graph.git`이고 `me.github.com`은 SSH 설정에서 `HostName github.com`을 가리키는 별명이다. 그대로 읽으면 저장소 id가 `me.github.com/cutehackers/vault-graph`가 되어 계약 예시의 `github.com/cutehackers/vault-graph`와 다르다.

### X17. 작업기 쪽 adapter는 이미 vault map 모듈을 가져다 쓴다
- source: src/vault_graph/interface/composition/adapters/dream_scheduled_run.py:37, src/vault_graph/interface/composition/adapters/session_capture_runner.py:42

`interface/composition/adapters`에서 `operation.integration.vault_map`을 가져오는 곳이 이미 있으므로 `normalize_remote`, `origin_url`을 써도 모듈 경계를 새로 넘지 않는다.
