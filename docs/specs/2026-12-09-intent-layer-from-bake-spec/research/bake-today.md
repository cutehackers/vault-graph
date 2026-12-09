# bake 스펙이 지금 가진 것

모든 참조는 bake 저장소($HOME/workspace/bake) 기준이고 main commit 953eb2a에서 읽었다. 읽기만 했다.

### X12. bake는 블록을 ID, 종류, 제목, 필드, 본문, 파일, 줄로 읽는다
- source: lib/specblocks.ts:8-31 @953eb2a

`Block`은 spec, id, kind, title, file, line, end, fields, text, section을 가진다. kind는 D, I, A, F, R, X, O, M 여덟 가지다. fields는 이름과 값과 줄 번호의 목록이다. text는 제목 줄부터 끝 줄까지의 원문이다.

### X13. 코드 위치(at)는 M 블록에만 있다
- source: lib/specblocks.ts:101-127 @953eb2a

필드 순서표에서 at은 M의 from, rel, to, at에만 있다. I와 D에는 at이 없다. rel은 소문자로 시작하는 lowerCamel 영어여야 한다(`hasRefund`). from과 to는 파일 경로가 아닌 개념 이름이어야 한다. at은 `path`, `path#Symbol`, `path:줄-줄@sha`를 쉼표로 잇는다. M 블록은 다른 블록이 참조하지 않는다.

### X14. bake CLI에는 블록을 JSON으로 내보내는 명령이 없다
- source: lib/node/commands/spec.ts:256-287 @953eb2a

`bake spec`의 하위 명령은 new, skeleton, mark, list, show, text, check, impact, index, evidence다. 출력은 모두 사람이 읽는 글이다.

### X15. 스펙 승인은 bake spec mark가 bake 쪽 status.jsonl에 한 줄 붙이는 일이다
- source: lib/node/commands/spec.ts:256-272, lib/approval.ts:19-20 @953eb2a

스펙 게이트에서 사람이 Approve를 고르면 bake는 `bake spec mark <spec-id> approved`를 돌린다. 이 명령은 bake의 specs 폴더 아래 `<spec-id>/status.jsonl`에 시각과 상태를 붙인다. vg 저장소의 파일은 건드리지 않는다.

### X16. 블록 ID는 스펙 안에서만 유일하고, 다른 스펙 블록은 spec id를 붙여 부른다
- source: lib/specblocks.ts:175-204 @953eb2a

참조는 `<ID>` 또는 `<spec-id>:<ID>` 꼴이다. 맨 ID는 그 참조가 있는 스펙 안에서 푼다. 그래서 두 스펙이 같은 결정 블록 ID(예: 첫 결정 블록)를 가질 수 있다.

### X17. 블록 hash는 evidence 줄을 뺀 본문의 FNV-1a 32비트다
- source: lib/specblocks.ts:152-171 @953eb2a

`blockHash`는 evidence 필드 줄을 빼고 블록 원문을 이어 FNV-1a 32비트 16진 8자로 만든다. 스펙 색인 표의 hash 열이 이 값이다.

### X18. bake는 스펙을 저장소 안이나 사용자 폴더에 둘 수 있다
- source: lib/approval.ts:31-32 @953eb2a

어댑터 승인 질문 "Spec location"에 User를 고르면 `--specs user`, Project를 고르면 `--specs project`가 된다. User면 스펙 파일이 저장소 밖에 있다. 이 저장소의 스펙은 docs/specs/ 아래에 있어서 Project 쪽이다.

### X19. 승인된 스펙은 고치지 않고, 새 작업은 새 스펙이 replaces로 잇는다
- source: agents/bake-specifier.md:77-79 @953eb2a

bake 스펙 작성 규칙은 승인된 스펙에 새로 일하려면 새 스펙을 만들고, 옛 블록에 basis로 기대거나 replaces로 대체하라고 한다. 승인된 스펙은 그대로 둔다. 다만 승인 전에 스펙 게이트를 여러 번 돌면 같은 스펙이 고쳐진다.

### X20. 스펙 게이트 승인은 hook이 bake spec mark를 60초 안에 돌려 기록한다
- source: lib/node/approvals.ts:14-30, lib/approval.ts:19-20, hooks/hooks.json @953eb2a

사람이 AskUserQuestion의 `Spec gate` 질문에 Approve로 답하면, PostToolUse의 stage-detect hook이 `recordApprovals`를 부른다. 이 함수는 `node bin/bake.ts spec mark <spec-id> approved`를 60초 제한으로 돌린다. 실패하면 모델에게 "직접 돌리라"는 줄을 넘긴다. 스킬은 그 줄이 나올 때만 사람이 `bake spec mark`를 직접 돌리게 한다(skills/bake/SKILL.md:218-221).

### X21. bake의 run 도우미는 프로그램이 없으면 127, 시간이 넘으면 124를 낸다
- source: lib/node/git.ts:12-24 @953eb2a

`run`은 `spawnSync`로 명령을 돌리고 예외를 던지지 않는다. 표준 입력을 `input`으로 넘길 수 있다. 제한 시간 기본값은 60초다.

### X22. bake는 동작을 바꾸면 SPEC과 테스트부터 고치고, lib/*.ts는 순수 함수로 둔다
- source: CLAUDE.md:12-13, 23-28, 38, 45 @953eb2a

새 결정은 docs/SPEC.md §5에 번호를 붙여 더한다. 고친 동작에는 테스트를 먼저 붙인다. lib/*.ts는 node 내장 모듈을 쓰지 않는 순수 함수이고, 파일과 프로세스는 lib/node/에서 다룬다. core 코드에는 프로젝트 이름을 쓰지 않고, 프로젝트별 값은 adapter에만 둔다. adapter 필드는 SPEC §4.9 표에서만 정의한다. bake 코드는 Claude Code 설정 파일을 쓰지 않는다.

### X23. bake의 검증 명령은 npm run check이고, 단위 테스트는 node --test다
- source: package.json:7-13 @953eb2a

`npm test`는 `node --test 'test/**/*.spec.ts'`를 돌린다. `npm run check`는 typecheck, test, `claude plugin test .`, `bake check-core`, `bake check-arch`를 차례로 돌린다. vg 저장소의 `cargo xtask ci`는 이것을 돌리지 않는다.

### X24. 스펙 게이트 요약에 들어갈 것은 SKILL.md 3단계가 정한다
- source: skills/bake/SKILL.md:213-221 @953eb2a

게이트는 요약, check 경고 줄, 틀릴 수 있는 점, 열린 결정을 보인다. 이 목록에 한 항목을 더하면 게이트 요약에 들어간다.

### X25. bake 프롬프트 층은 64KB 예산에 거의 찼다
- source: docs/SPEC.md:716 @953eb2a, 2026-12-09에 skills/*/SKILL.md와 agents/*.md 10개 파일의 UTF-8 바이트를 더해 잼

bake 결정 134는 이 파일들의 합계 예산을 65,536바이트로 둔다. 2026-12-09 합계는 64,152바이트다. 남은 자리는 약 1,380바이트다.

### X26. bake 블록의 text는 원문 줄이고, 스펙 전체를 글로 바꾸는 함수가 있다
- source: lib/specblocks.ts:25-26, lib/spechtml.ts:102, lib/node/commands/spec.ts:159-163 @953eb2a

`Block.text`는 제목 줄부터 끝 줄까지 원문(HTML 스펙이면 태그 포함)이다. `htmlToText`는 HTML 스펙 전체를 마크다운 꼴 글로 바꾸고 `bake spec text`가 쓴다. 블록 하나만 넣었을 때 같은 결과가 나오는지는 확인하지 않았다.
