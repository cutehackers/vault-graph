# vg verify의 불변 조건 검사와 설계 관계 검사

기준 commit은 76f5308이다.

### X6. 불변 조건 검사는 check 파일에서 I 번호로 시작하는 테스트 이름만 찾아, Absence 36개 가운데 30개가 헛 실패다
- source: engine/crates/vg-verify/src/invariant_check.rs:302-347, 764-772@76f5308 (`scan_tests`, `no test name in … starts with …`). brief X-f (리뷰 발견 3).

이 저장소의 테스트 150개는 `a<n>_`으로 시작한다. A 블록의 `evidence` 칸에는 `경로: 테스트이름, 테스트이름 (bake-verify.log: ok); 경로: …` 꼴로 테스트 이름이 적혀 있다. vg는 그 칸을 읽지 않는다.

### X7. evidence 칸은 bake가 handoff 때 쓰고, 구현 중에는 비어 있다
- source: brief X-g (`bake spec evidence`)

줄여 쓴 이름(`a2_… and a6_…`)도 있다. `수동:`으로 시작하는 값도 있다.

### X8. 설계 관계 73개의 판정은 Unchecked 69, Absence 3, Convergence 1이다
- source: brief X-h (리뷰 발견 2). 개념 지도 35줄을 넣고 `vg verify` 실행.

Unchecked 69개는 개념이 지도에 없거나 한 파일을 다른 개념이 가진 경우다. Absence 3개는 실제로는 지켜지는 관계다: 자기 자신과의 관계, 다른 파일을 거쳐 닿는 관계, 직접 import가 없는 관계. Convergence 1개의 근거는 `use crate::turtle::write_literal;`이다.

### X9. 관계 판정은 from 개념 파일에서 to 개념 파일로 가는 import가 있는가이고, 지도에서 파일 하나는 개념 하나에만 속한다
- source: engine/crates/vg-verify/src/relation_check.rs:31-46, 169-234, 272-309@76f5308 (`group_concept_files`, `judge`, `check_design_relations`)

지도에 없는 개념의 관계는 Unchecked이고 "add a line like …" 제안이 붙는다(같은 파일 110-120행). 스펙은 한 파일에 개념 여럿을 둔다. `intent_check.rs`에 넷이 있다.

### X10. M 블록의 at은 from 개념이 그 일을 하는 자리이고, 그 정의가 있는지는 따로 판정된다
- source: engine/crates/vg-verify/src/intent_check.rs:197-269@76f5308 (`judge_place`, `check_intent_items`). 예: docs/specs/2026-12-11-trace-drift-long-memory/spec.html:391-398.

예: "경로표는 Trace 연결의 파일을 셋째 길로 가진다"는 from=경로표, to=Trace 연결, at=`engine/crates/vg-verify/src/intent_places.rs#IntentPlaces`다.

### X11. FileFacts에는 definitions, links, code_names, tests가 있다
- source: engine/crates/vg-verify/src/code_facts/mod.rs:58-64@76f5308

`code_names`는 코드에 쓰인 이름과 그 줄이다. `links`는 import와 문자열 경로다. 지금 관계 판정은 `links`만 쓴다.

### X16. 리뷰가 진짜로 본 실패는 낡은 at 하나다
- source: brief X-p. `vg verify` 출력의 `gitflow.rs defines no read_base_file`.

### X19. 테스트 보고서를 받는 flag의 이름은 --test-report다
- source: engine/crates/vg-cli/src/main.rs:88-97@76f5308 (`Verify { base, test_report }`)

brief는 `vg verify --report`라고 적었다. 코드의 이름은 `--test-report`다.

### X21. read_base_file은 지금 new_links.rs에 있고, 스펙의 at은 gitflow.rs를 가리킨다
- source: engine/crates/vg-cli/src/new_links.rs:169@76f5308. docs/specs/2026-12-10-spec-verification-ripgrep/spec.html:504 (그 스펙의 M 블록 "새 연결 찾기는 기준 commit의 코드 그림과 지금 그림을 비교한다").
- basis: X16

함수는 `vg-cli` 안에서 파일만 옮겨졌다. 약속한 일은 코드에 있다. M 블록에는 대체 칸(`replaces`)이 없다.

### X22. vg-model과 vg-store의 intent 코드에는 evidence라는 이름이 없다
- source: `evidence`를 engine/crates/vg-model/src/intent.rs와 engine/crates/vg-store/src/intent.rs에서 Grep한 결과 0줄 (76f5308)

`IntentEntry`에는 `checks`, `covers`, 그리고 이름과 값의 목록 `fields`가 있다. `evidence` 값이 `fields`로 들어오는지는 확인하지 못했다.
