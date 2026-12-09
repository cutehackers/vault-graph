# 설치, git 무시 목록, 내 기억

모든 참조는 engine/ 기준이고 commit e8c3ff4에서 읽었다.

### X14. .vg/.gitignore는 개인 파일 일곱 줄을 init이 채운다
- source: engine/crates/vg-store/src/store.rs:29-37, 425-474 @e8c3ff4

`IGNORED`는 `sessions/`, `cache/`, `.lock`, `local.toml`, `ontology/log/`, `ontology/proposed/`, `ontology/held/`다. `init`은 `ensure_lines`로 없는 줄만 덧붙이고 있는 줄은 지우지 않는다. 그래서 지금 init은 `*` 줄을 지울 수 없다.

### X15. vg init과 vg setup이 모두 같은 init을 부른다
- source: engine/crates/vg-cli/src/main.rs:409, engine/crates/vg-cli/src/setup.rs:300-348 @e8c3ff4

`vg init`은 `commands::init`을, `vg setup`은 `set_up` 안에서 `store.init()`을 부른다. vg-store는 git을 모르므로 나만 쓰는 중인지는 vg-cli가 정해서 넘겨야 한다.

### X16. vg setup은 언제나 팀 파일 두 개에 쓴다
- source: engine/crates/vg-cli/src/setup.rs:300-348, 350-381 @e8c3ff4

`set_up`은 hook을 `.claude/settings.json`에, MCP 서버를 `.mcp.json`에 합쳐 쓴다. 지금 폴더가 프로젝트 하위 폴더면 `set_up_subfolder`가 그 폴더의 같은 두 파일에도 쓴다. `--codex`는 `.codex/`, `--cursor`는 `.cursor/` 파일에 쓴다. 끝에 "팀과 나누려면 .vg/, settings.json, .mcp.json을 commit하라"고 출력한다.

### X17. hook 항목은 명령 문자열로 vg 것인지 알아보고 바꾼다
- source: engine/crates/vg-cli/src/setup.rs:63-70, 117-156 @e8c3ff4

`is_vg_hook`은 명령에 `vg hook <종류>`가 단어로 있는지 본다. `merge_hooks`는 그런 항목이 있으면 명령만 바꾸고 없으면 덧붙인다. 같은 판별로 vg 항목만 골라 지울 수 있다.

### X18. vg doctor는 팀 파일 두 개만 보고 hook과 MCP를 판정한다
- source: engine/crates/vg-cli/src/setup.rs:721-761, 763-789, 791-816 @e8c3ff4

`check_hooks`는 `.claude/settings.json`만, `check_mcp`는 `.mcp.json`만 읽는다. 없으면 실패로 보고한다. `check_dialog_hooks`는 이미 `settings.local.json`과 사용자 settings까지 읽는다.

### X19. claude mcp 명령을 불러 등록을 바꾸는 선례가 있다
- source: engine/crates/vg-cli/src/install.rs:53-101 @e8c3ff4

`repoint_user_mcp`는 `claude mcp remove --scope user`와 `claude mcp add --scope user`를 차례로 부른다. 둘 중 하나라도 실패하면 사람이 칠 명령 두 줄을 출력하고 오류 없이 넘어간다.

### X20. personal 폴더는 하나뿐이고 HOME 아래에 있다
- source: engine/crates/vg-cli/src/project.rs:14-32, engine/crates/vg-store/src/store.rs:97-101, 209-212 @e8c3ff4

`find_personal_dir`은 `$VG_PERSONAL_DIR` 또는 `$HOME/.vg/ontology`를 고르고 폴더가 있을 때만 붙인다. `add_personal`은 그 하나를 덮어쓴다.
### X21. vg_state는 언제나 프로젝트 ontology에 쓴다
- source: engine/crates/vg-cli/src/mcp.rs:76-98, 325-372, engine/crates/vg-build/src/review.rs:424 @e8c3ff4

`StateParams`에는 범위를 고르는 매개변수가 없다. 발행되면 "`.vg/ontology`에 기록되었고 PR로 merge되면 동료에게 간다"고 말하라는 안내를 돌려준다.

### X22. judgments.jsonl은 ontology 폴더에 있고 commit된다
- source: engine/crates/vg-store/src/store.rs:666-668, engine/docs/decisions/0029-personal-files-and-union-merge.md

사람의 결정은 `ontology/judgments.jsonl`에 한 줄씩 붙는다. 결정 0029는 이 파일을 commit 대상으로 정했다.

### X23. 승인을 사용자의 말로 받는 선례가 있다
- source: engine/docs/decisions/0040-batch-review-by-the-users-words.md

`vg_review`의 `approve_batch`는 Claude가 넘긴 말이 사용자의 마지막 기록된 프롬프트에 있고 그 프롬프트가 목록을 보인 뒤에 왔을 때만 받는다. 터미널에서는 `vg review approve`가 같은 일을 한다.

### X24. git을 부르는 도우미가 vg-cli에 이미 있다
- source: engine/crates/vg-cli/src/gitflow.rs:12-23 @e8c3ff4

`run_git`은 `git -C <폴더>`를 실행하고 성공했을 때만 출력을 돌려준다. 실패하거나 git이 없으면 `None`이다.
