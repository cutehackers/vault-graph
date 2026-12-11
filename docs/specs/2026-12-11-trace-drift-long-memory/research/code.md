# 8단계에 쓸 vg 코드가 지금 가진 것

모든 참조는 이 저장소 commit 213d93f에서 읽었다. 읽기만 했고 아무것도 돌리지 않았다.

### X9. vg verify는 작업 폴더 파일을 읽고, Intent 절 끝에 요약 줄 하나를 찍고, 실패 수만 exit code에 넣는다
- source: engine/crates/vg-cli/src/gitflow.rs:383-417@213d93f, engine/crates/vg-cli/src/gitflow.rs:427-446@213d93f, engine/crates/vg-cli/src/intent.rs:186-232@213d93f

검사는 `std::fs::read(dir.join(path))`로 파일을 읽는다. 절은 `## Intent layer`로 시작해 `Intent layer: <n> failed, <m> unchecked`로 끝난다. intent 파일이 없으면 절이 없다. `Divergence`와 `Unchecked`는 exit code에 들지 않는다.

### X10. 검사는 대체된 항목을 건너뛰고, 항목의 자리마다 결과 하나를 낸다
- source: engine/crates/vg-verify/src/intent_check.rs:269-298@213d93f, engine/crates/vg-verify/src/relation_check.rs:240-242@213d93f, engine/crates/vg-verify/src/relation_check.rs:304-312@213d93f, engine/crates/vg-verify/src/invariant_check.rs:252-258@213d93f

결과의 자리 글은 세 가지다. 코드 위치는 `at` 값 그대로다. 설계 관계는 `<from> <rel> <to>`다. 불변 조건은 `<블록 ID> <제목>`이다. `supersedes`로 대체된 항목과 intent 파일에 없는 항목에는 결과가 없다.

### X11. 설계 관계와 불변 조건의 결과 파일은 자리 글에 들어 있지 않다
- source: engine/crates/vg-verify/src/relation_check.rs:166-186@213d93f, engine/crates/vg-verify/src/invariant_check.rs:741-746@213d93f

설계 관계의 결과 파일은 화살표를 처음 찾은 `from` 쪽 파일이다. 불변 조건의 결과 파일은 이름이 맞는 시험이 처음 나온 파일이다. import나 시험을 다른 파일로 옮기면 자리 글은 같고 파일만 달라진다. 코드 위치(`at`)는 자리 글에 경로가 들어 있어 그렇지 않다.

### X12. 정의 줄의 근거 글은 lines()의 한 줄에 str::trim을 쓴 것이다
- source: engine/crates/vg-verify/src/intent_check.rs:244-250@213d93f, engine/crates/vg-verify/src/intent_check.rs:97-106@213d93f

파일은 `String::from_utf8_lossy`로 글이 된다. 주석이나 문자열 안인지는 줄 글에 남지 않는다.

### X13. 파일 hook의 경로표는 at과 관찰한 연결 두 길로 만들고, 대체된 항목을 뺀다
- source: engine/crates/vg-verify/src/intent_places.rs:13-22@213d93f, engine/crates/vg-verify/src/intent_places.rs:77-126@213d93f, engine/crates/vg-cli/src/hooks.rs:318-349@213d93f

`cache/intent-places`의 형식 번호는 1이다. fingerprint는 intent 파일들, `cache/intent-links`, 기본 브랜치 ref 파일의 크기와 수정 시각이다. 표의 한 칸은 항목의 IRI, 스펙, 블록, 종류, 제목이다. 관찰한 연결은 `I`와 `D`만 받는다.

### X14. 파일 hook은 항목을 5개, 1200자, 세션당 한 번까지 건네고, 열린 파일의 내용은 읽지 않는다
- source: engine/crates/vg-cli/src/hooks.rs:601-627@213d93f, engine/crates/vg-cli/src/hooks.rs:712-751@213d93f

`tell_the_intent`는 `mark_once`로 이미 건넨 항목을 거른 뒤 글을 만든다. 글은 영어다. 지금 hook은 경로만 보고 파일을 열지 않는다.

### X15. 결정 0043은 근거 문장이 사라진 사실을 doctor와 verify에서 경고로 알리고 지우지 않는다
- source: engine/docs/decisions/0043-fact-lifetime.md:10@213d93f, engine/docs/decisions/0043-fact-lifetime.md:20@213d93f, engine/crates/vg-cli/src/graph.rs:331-333@213d93f

경고 글은 건수와 앞의 몇 개와 "The facts stay"다. verify를 실패시키는 안은 버렸다. 문장을 고쳐 쓰기만 해도 CI가 깨지기 때문이다.

### X16. cargo xtask measure는 파일 열기를 세 경우로 재고 중앙값 10 ms, 최악 300 ms를 넘으면 실패한다
- source: engine/xtask/src/main.rs:82-84@213d93f, engine/xtask/src/main.rs:206-242@213d93f, engine/xtask/src/main.rs:266-347@213d93f

측정 저장소는 항목 10,000개와 관찰한 연결 5,000개를 가진다. 세 경우는 "nothing named", "first told", "already told"다.

### X17. vg doctor는 Intent 검사를 돌리지 않는다
- source: engine/crates/vg-cli/src/setup.rs:1127-1146@213d93f, engine/crates/vg-cli/src/setup.rs:705-741@213d93f

`run_doctor`는 `check_ontology`와 hook, MCP, 모델 확인만 한다. 코드 reader를 올리지 않는다. 결과는 `report.warn`과 `report.fail`로 센다.

### X18. verify의 결과 글과 hook이 건네는 글은 영어다
- source: engine/crates/vg-cli/src/intent.rs:90-91@213d93f, engine/crates/vg-cli/src/hooks.rs:728-730@213d93f, engine/crates/vg-verify/src/intent_check.rs:23-30@213d93f

상태 이름은 `Convergence`, `Absence`, `Broken intent`처럼 영어다. 결과 줄은 탭으로 나눈 네 칸이다.

### X19. 결정 0068의 한계 절은 8단계를 "연결이 파일을 잃으면 경고한다"고 적었다
- source: engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md:26@213d93f

같은 줄이 7단계도 가리킨다. 7단계 스펙은 그 앞부분을 결정 0071로 돌린다고 했다.

### X20. 결정 기록의 마지막 번호는 0070이다
- source: engine/docs/decisions/ 폴더 목록@213d93f

7단계 스펙이 0071을 쓴다고 했다.

### X21. concept map에서 파일은 처음 맞는 줄의 개념에 속한다
- source: engine/crates/vg-store/src/concepts.rs:29@213d93f, engine/ARCHITECTURE.md:189@213d93f

`ConceptMap::find_concept(path)`가 경로 하나의 개념을 돌려준다. 프로젝트 파일 목록 없이도 쓸 수 있다.
