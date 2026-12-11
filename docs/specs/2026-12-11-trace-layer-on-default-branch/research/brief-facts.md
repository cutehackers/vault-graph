# brief가 확인한 사실

brief의 [확인] 항목을 commit 213d93f에서 다시 읽어 맞췄다.

### X1. 검사 결과는 이미 commit 칸을 가지지만 찍지 않는다
- source: engine/crates/vg-verify/src/intent_check.rs:38-47@213d93f, engine/ARCHITECTURE.md:200@213d93f

`IntentFinding`은 판정, 스펙 ID, 블록 ID, 자리, 파일, 근거 글, commit을 가진다. 출력 줄에는 commit이 나오지 않는다.

### X2. Intent 검사는 파일 읽기를 함수로 받는다
- source: engine/crates/vg-cli/src/intent.rs:186-231@213d93f, engine/crates/vg-cli/src/gitflow.rs:320-328@213d93f

`check_intent_section`은 `|path| std::fs::read(dir.join(path))`를 넘긴다. 이 함수만 바꾸면 다른 commit의 파일을 읽힐 수 있다. 새 연결 검사는 이미 비교 기준 commit을 `git show`로 읽는다.

### X3. 4단계 코드가 기본 브랜치 찾기와 first-parent 순회와 이어 읽기를 이미 한다
- source: engine/crates/vg-cli/src/links.rs:12-18@213d93f, engine/crates/vg-cli/src/links.rs:216-262@213d93f, engine/crates/vg-cli/src/links.rs:335-384@213d93f

기본 브랜치는 origin/HEAD, origin/main, origin/master, main, master 순서로 찾는다. 마지막으로 읽은 commit은 `cache/intent-links`에 둔다. 그 commit이 새 tip의 조상이 아니면 처음부터 다시 읽는다.

### X4. solo 모드는 .vg 전체를 git에서 빼고, team 모드는 ontology 아래 원본을 commit한다
- source: engine/docs/decisions/0066-solo-mode-and-team-mode.md:3-9@213d93f

`git ls-files .vg/ontology`가 아무것도 찍지 않으면 solo 모드다. 결정 0066은 team 모드에서 한 사람만의 기억(`.vg/mine/`)을 지금 만들지 않기로 했다.

### X5. SHACL 검사기는 모양 글과 데이터 글을 받아 위반 목록을 돌려준다
- source: engine/crates/vg-verify/src/checker.rs:17-68@213d93f, engine/ARCHITECTURE.md:20-27@213d93f

`RuleChecker::find_violations(shapes_ttl, data_ttl)`의 기본 구현 `ShaclChecker`는 rudof를 쓴다. 계층 규칙상 vg-verify는 파일을 쓰지 않는다. 쓰기는 vg-store, 명령은 vg-cli가 맡는다.

### X6. Intent layer 파일은 결정적인 Turtle이고 블록마다 표시 줄로 감싼다
- source: engine/ARCHITECTURE.md:83@213d93f, engine/ARCHITECTURE.md:117@213d93f, engine/ARCHITECTURE.md:173@213d93f

항목 IRI는 `urn:vg:intent:<spec-id>-<block-id>`이다. 같은 입력이면 바이트가 같고 타임스탬프가 없다. 엔진이 쓴 블록은 `# vg:begin`과 `# vg:end` 사이에 있다. `ontology/.gitattributes`는 `*.ttl merge=union`이다.

### X7. verify 결과 줄에는 줄 번호가 없다
- source: engine/ARCHITECTURE.md:190@213d93f, engine/crates/vg-cli/src/intent.rs:125-133@213d93f

형식은 `<status>\t<spec-id>:<block-id>\t<file>\t<evidence>`이다. 사람은 2026-12-10에 줄 번호를 빼기로 골랐다.

### X8. 엔진 코드는 주석이 없고, 바뀌면 결정 기록과 ARCHITECTURE를 함께 고친다
- source: engine/ARCHITECTURE.md:353-373@213d93f, AGENTS.md

이름은 동사로 시작하고, 라이브러리 crate는 thiserror를 쓴다. `cargo xtask ci`가 주석과 이름을 검사한다.
