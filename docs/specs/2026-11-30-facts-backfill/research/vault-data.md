# attach-facts와 연결된 Vault의 사실 첨부 현황

2026-11-30에 vault-builder(origin/main 73ed3a7, 최신 태그 v5.1.0), vault-graph 계약 `docs/contracts/vault-session-facts-v1.md`·`-v2.md`, `$HOME/.vault-graph/configs/vaults.yaml`, 연결된 Vault의 `.vault-builder/manifest.json`과 `raw/sessions/`를 읽어 확인했다.

### X20. vault-builder origin/main은 v5.1.0 뒤로 commit 9개가 있고, 그 안에 attach-facts v2가 있다
- source: `git -C $HOME/workspace/vault-builder rev-list --count v5.1.0..origin/main` (9), `git -C $HOME/workspace/vault-builder show origin/main:tools/wiki/lib/session_capture.py` 1446행

origin/main은 `FACTS_INPUT_SCHEMA_V2 = "vault-session-facts-input/2"`를 갖는다. 로컬 main 체크아웃(691176a)은 origin보다 뒤라서 v2가 없다. 릴리즈된 v5.1.0은 입력 `/1`만 받는다.

### X21. `sessions attach-facts`는 `--session`, `--facts`, `--json`만 받는다
- source: $HOME/workspace/vault-builder/tools/wiki/cli.py:264-292, tools/wiki/lib/session_capture.py:1481-1538

교체(`--force`, `--replace`) 같은 인자는 v5.1.0에도 origin/main에도 없다. 설명문은 "Never overwrites: an existing attachment gives exists"다.

### X23. 첨부가 이미 있으면 attach-facts는 입력을 읽기 전에 `exists`로 끝나고 파일을 바꾸지 않는다
- source: $HOME/workspace/vault-builder/tools/wiki/lib/session_capture.py:1497-1498 (v5.1.0), origin/main 같은 파일 1518행

입력 schema가 `/2`여도, 기존 첨부가 v1이어도 같다. 종료 코드는 0이다. 그래서 지금 명령으로는 v1 첨부를 v2로 바꿀 수 없다.

### X24. 쓰기도 덮어쓰지 않는 하드 링크 방식이다
- source: $HOME/workspace/vault-builder/tools/wiki/lib/session_capture.py:611-616, 1536-1537

임시 파일에 쓴 뒤 대상 경로로 하드 링크를 걸고, 대상이 있으면 건드리지 않고 `exists`를 돌려준다.

### X26. 종료 코드는 `written`·`exists` 0, `rejected` 1, 사용법 오류 2다
- source: $HOME/workspace/vault-builder/tools/wiki/lib/session_capture.py:1458-1472, docs/contracts/vault-session-facts-v1.md:17-18

`--json` 출력 키는 `status`, `path`, `reason`, `facts`다.

### X27. 계약 v1과 v2는 첨부를 한 번 쓰면 바꾸지 않는 파일로 정한다
- source: docs/contracts/vault-session-facts-v1.md:45, 84, docs/contracts/vault-session-facts-v2.md:7, 17

v2는 불변성과 `exists` 우선 규칙을 v1에서 그대로 가져온다. v1 첨부를 v2로 바꾸는 절차는 계약에 없다.

### X29. 색인은 v1 첨부와 v2 첨부를 둘 다 읽는다
- source: docs/contracts/vault-session-facts-v2.md:116-119

v1 사실은 종류·개념·앵커가 없는 사실로 다룬다.

### X30. `sessions git-check`는 커밋된 `.facts.md`가 처음 blob과 달라지면 실패한다
- source: $HOME/workspace/vault-builder/tools/wiki/cli.py:257-263, docs/contracts/vault-session-facts-v1.md:85

Git 작업 트리 밖에서는 `skipped`다.

### X33. 연결된 Vault는 6개다
- source: $HOME/.vault-graph/configs/vaults.yaml:1-62

981park-flutter-app, bake, personal, vault-graph, sgp-981-app, vault-builder이고 모두 enabled다.

### X34. 여섯 Vault 모두 vault-builder 5.1.0이 설치돼 있고 v2 입력을 받지 못한다
- source: `<vault>/.vault-builder/manifest.json:2` (`builder_revision: 5.1.0`), `<vault>/tools/wiki/lib/session_capture.py:1439-1440`

지금 `/2`를 보내면 첨부가 없는 part는 `rejected`(`bad_input`), 있는 part는 `exists`다.

### X36. 확인한 다섯 Vault 폴더는 Git 저장소가 아니다
- source: `git -C $HOME/vaults/<vault> ls-files` (`fatal: not a git repository`)

그래서 `git-check`는 이 Vault들에서 `skipped`다. 실행해 보지는 않았다.

### X37. personal Vault에는 `raw/sessions/`가 없다
- source: `ls $HOME/vault/raw`

### X38. 다섯 Vault에 v2 part 315개가 있고, 95개는 v1 첨부가 있고 220개는 첨부가 없다
- source: 각 Vault에서 `find <vault>/raw/sessions -name '*.md' ! -name '*.facts.md'`로 `schema: vault-session/v2` part를 찾고 옆 `.facts.md`의 `schema:`를 셌다

| Vault | v2 part | v1 첨부 | 첨부 없음 |
|---|---|---|---|
| 981park-flutter-app | 48 | 18 | 30 |
| bake | 30 | 15 | 15 |
| vault-graph | 87 | 17 | 70 |
| sgp-981-app | 138 | 42 | 96 |
| vault-builder | 12 | 3 | 9 |
| 합계 | 315 | 95 | 220 |

v2 첨부는 없고, 짝 없는 첨부도 없다.

### X39. 다섯 Vault에 `vault-session/v1` 세션 파일이 89개 있고 attach-facts는 이를 거부한다
- source: $HOME/workspace/vault-builder/tools/wiki/lib/session_capture.py:1572-1573, docs/contracts/vault-session-facts-v1.md:15

v1 세션 파일에는 첨부를 붙일 수 없다(`session_missing`).
