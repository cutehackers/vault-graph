# bake 쪽

bake 저장소($HOME/workspace/bake) main commit a3bbec2의 작업 트리에서 읽었다. 읽기만 했다.

### X11. bake는 프로젝트 전체 테스트 명령 하나만 알고, check는 셸 명령이 아니다
- source: bake lib/node/commands/adapter.ts:22-44@a3bbec2, bake lib/specblocks.ts:130-137@a3bbec2

adapter는 package.json, pubspec.yaml, Cargo.toml, pyproject.toml, go.mod, Makefile을 보고 `cargo test` 같은 명령 하나를 고른다. 파일 하나만 돌리는 명령은 없다. 스펙 check 필드는 공백 없는 테스트 파일 경로와 선택으로 "수동:" 글만 받는다.

### X12. bake의 handoff 게이트는 검증 기록과 리뷰 Ready 기록을 보고, vg는 intent check와 import에서만 부른다
- source: bake lib/node/commands/delivery.ts:205-217@a3bbec2, bake lib/node/commands/spec.ts:241-256@a3bbec2

handoff는 adapter 검증 명령이 통과했는지, HEAD에 bake-reviewer Ready 기록이 있는지를 차례로 본다. 하나라도 없으면 push하지 않는다. bake가 vg를 부르는 곳은 `intentToVg` 하나다. vg가 없으면(127) "vg not found"를 찍고 넘어간다.
