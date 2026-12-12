# 스펙 항목이 파일에 닿는 길과 파일 hook

기준 commit은 76f5308이다. 리뷰 문서: https://claude.ai/artifact/VQo87kyARB7vDSkX91gKX4 (아래는 그 요약과 코드 확인이다).

### X1. 불변 조건과 결정이 파일에 닿는 길은 Implements 줄과 work 칸뿐이고, 이 저장소에는 둘 다 없다
- source: brief X-a (리뷰 발견 1). 복제본에서 `vg hook pre-tool` 실행. commit 655개에서 `Implements:` 0개. 스펙들의 `bake spec export` 결과에서 `work` 0개.

`trace.rs`를 열면 M 블록 제목과 함수 서명 줄만 온다. 그 파일의 불변 조건과 결정은 오지 않는다.

### X2. work의 연결은 기록 브랜치 역사에서, work 기록이 들어온 commit이 바꾼 파일에만 걸린다
- source: engine/crates/vg-cli/src/links.rs:346-371@76f5308 (`observe_work`, `step.change.present.contains(file)`)

작업 브랜치에서 구현하는 동안에는 `work`가 있어도 닿지 않는다. 스펙을 코드보다 나중에 넣은 경우에도 닿지 않는다.

### X3. bake task 파일의 units와 files로 불변 조건 43개 전부와 결정 164개가 파일을 얻는다
- source: brief X-c. scratchpad의 `work.py`를 이 저장소 스펙 9개의 `docs/specs/<id>/tasks/*.md`에 돌린 결과.

불변 조건은 43/43이다. 결정은 164/171이고, 빠진 7개는 task가 없는 스펙 하나의 것이다. 파일 하나에 가장 많이 걸린 수는 `vg-verify/src/lib.rs` 51개, `gitflow.rs` 42개, `hooks.rs` 27개다.

### X4. hook은 5개와 1200자까지 보내고, 알렸다고 표시한 뒤에 글을 자른다
- source: engine/crates/vg-cli/src/hooks.rs:22-24, 917-926, 963-966@76f5308 (`MAX_ITEMS`, `MAX_CHARS`, `tell_the_intent`, `mark_once`)

1200자에서 잘린 항목도 이미 표시되어 그 세션에서 다시 오지 않는다. 한 번 알린 항목은 고칠 때 다시 오지 않는다. 남은 항목이 있으면 `up to <n> more come at the next open of this file` 줄이 붙는다.

### X5. 경로표의 순서는 종류(I, D, M), 스펙 id 오름차순, 번호다
- source: engine/crates/vg-verify/src/intent_places.rs:49-62@76f5308 (`IntentShown::rank`)

오래된 스펙의 항목이 먼저 온다. 경로표 cache의 형식 번호는 3이다(같은 파일 15행 `INTENT_PLACES_FORMAT`).

### X17. 파일 hook은 Read와 고치는 도구 다섯을 같은 길로 다룬다
- source: engine/crates/vg-cli/src/hooks.rs:705-757@76f5308 (`FILE_TOOLS`, `tell_about_the_file`)

`FILE_TOOLS`는 Read, Edit, Write, MultiEdit, NotebookEdit, apply_patch다. 읽기와 고치기를 가르는 곳이 지금은 없다.

### X18. 관찰한 연결로는 I와 D만 경로표에 들어간다
- source: engine/crates/vg-verify/src/intent_places.rs:17, 167-177@76f5308 (`OBSERVED_KINDS`)

경로표의 길은 지금 셋이다: 항목의 `places`(`at`), 관찰한 연결(cache `intent-links`), 약속된 자리의 Trace 연결. `IntentPlaces::build`는 Intent layer를 받지만 `layer.work`는 읽지 않는다.
