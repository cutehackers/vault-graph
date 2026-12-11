# bake 사실 ($HOME/workspace/bake, 작업 폴더의 파일로 읽음)

### X10. bake spec에는 승인된 스펙에 블록을 더하는 하위 명령이 없다
- source: $HOME/workspace/bake/lib/node/commands/spec.ts:166-181, $HOME/workspace/bake/lib/node/commands/spec.ts:241-256, $HOME/workspace/bake/lib/node/commands/spec.ts:313-348

하위 명령은 new, skeleton, mark, list, show, text, check, impact, index, evidence, export, intent다. index와 evidence만 스펙 파일을 쓴다. `intentToVg`는 스펙을 SpecExport JSON으로 만들어 `vg intent import -`에 넘기고, vg가 없거나 늦으면 건너뛴다는 한 줄만 찍는다.

### X11. 승인된 스펙을 고치지 못하게 하는 것은 지시문 한 줄과 편집 도구에 대한 경고뿐이다
- source: $HOME/workspace/bake/agents/bake-specifier.md:77-79, $HOME/workspace/bake/lib/mixedflow.ts:49-70, $HOME/workspace/bake/lib/node/stagefile.ts:323-326, $HOME/workspace/bake/docs/SPEC.md:652

specifier 지시문은 "the approved spec stays as it is"라고 쓴다. 코드는 slice 뒤에 메인 세션이 스펙 경로를 편집하면 다음 implement 호출에 경고 하나를 한 번 낼 뿐이다. bake SPEC의 결정 표 652행이 이 판정을 적는다. 막지 않는다.

### X12. M 블록의 필드는 from, rel, to, at뿐이고, 다른 필드는 check 오류다
- source: $HOME/workspace/bake/lib/specblocks.ts:101-113, $HOME/workspace/bake/lib/specblocks.ts:600-617

`FIELD_ORDER.M`에 `by`가 없다. 목록에 없는 필드는 "모르는 필드" 오류다.

### X13. 작업 기록의 마지막 spec 줄이 그 작업의 스펙이다
- source: $HOME/workspace/bake/lib/record/fold.ts:40, $HOME/workspace/bake/lib/record/fold.ts:148-149, $HOME/workspace/bake/lib/node/commands/spec.ts:52-58, $HOME/workspace/bake/lib/node/commands/task.ts:68-72

`bake spec new --task <id>`가 작업 기록에 spec 줄을 더하고, 읽을 때 마지막 줄이 `specId`가 된다. `requireOpenTask`는 끝난 작업을 거절한다. `BAKE_TASK_ID`는 무인 실행에서만 정해진다(task.ts:679).

### X14. 스펙 상태는 status.jsonl에 있고 그 파일은 spec mark만 쓰며, bake 자료는 저장소 밖에 둔다
- source: $HOME/workspace/bake/lib/node/commands/spec.ts:312-328, $HOME/workspace/bake/lib/spec.ts:4-38, $HOME/workspace/bake/CLAUDE.md:12-13, $HOME/workspace/bake/CLAUDE.md:21, $HOME/workspace/bake/CLAUDE.md:57

상태는 draft, approved, implemented, abandoned다. 실행 기록과 상태는 `$BAKE_HOME`에만 쓰고, 파일마다 쓰는 쪽은 하나다. 동작을 바꾸면 SPEC §5에 D 번호를 먼저 더하고 테스트를 먼저 붙인다.

### X15. bake verify는 깨끗한 작업 트리에서 vg verify를 돌리고 그 결과를 실패에 넣는다
- source: $HOME/workspace/bake/lib/node/commands/delivery.ts:81-116, $HOME/workspace/bake/lib/node/commands/delivery.ts:233-256

intent 파일이 있으면 `vg verify`를 부르고 exit 1을 실패로 센다. 기록에는 commit과 dirty 여부가 남고, handoff는 dirty인 검증을 받지 않는다. 이 코드는 아직 merge되지 않은 branch feat/vg-verify-in-bake-verify의 작업 폴더에서 읽었다.
