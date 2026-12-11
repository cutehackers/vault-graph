# 새 연결(Divergence)은 지금 어떻게 나오는가

213d93f의 코드와 문서를 읽고 적었다.

### X1. find_new_links는 바뀐 개념 파일의 새 화살표 중 승인된 M 블록 쌍에 없는 개념 쌍을 쌍마다 한 번 낸다
- source: engine/crates/vg-verify/src/new_links.rs:32-54@213d93f, engine/crates/vg-verify/src/new_links.rs:81-133@213d93f

`list_spec_pairs`는 대체되지 않은 M 블록의 from과 to를 `order_pair`로 정렬해 모은다. 그래서 방향을 따지지 않는다. 바뀐 파일마다 기준 commit의 화살표와 지금 화살표를 그 파일의 개념 기준으로 비교한다. 지금만 있는 개념 쌍이 승인된 쌍에 없으면 `NewLink {from, to, file, evidence}`가 된다. `(from, to)` 열쇠로 처음 것 하나만 남긴다. 같은 개념 안의 화살표는 뺀다.

### X2. vg verify는 Divergence를 네 칸 줄로 찍고 실패 수에 넣지 않는다
- source: engine/crates/vg-cli/src/gitflow.rs:334-417@213d93f, engine/ARCHITECTURE.md:190-199@213d93f

한 줄은 `Divergence\tconcepts:<from> -> <to>\t<file>\t<evidence>`다. 번호와 틀 표시는 없다. 기준 commit을 못 찾으면 `New links not checked: <까닭>` 한 줄이다. 실패 수는 Intent 확인의 `section.failed`만 더한다.

### X3. vg verify는 아무 파일도 쓰지 않는다
- source: engine/ARCHITECTURE.md:187@213d93f, engine/crates/vg-cli/src/gitflow.rs:427-446@213d93f

ARCHITECTURE의 "Spec promises in the code" 절이 "writes nothing"이라고 적는다. `verify`는 점검, 요약, Intent 절을 찍기만 한다. 앞 스펙 2026-12-10-spec-verification-ripgrep이 이것을 불변 조건으로 둔다.

### X4. vg-cli에는 이미 links라는 이름이 스펙 항목과 파일의 연결에 쓰인다
- source: engine/crates/vg-cli/src/main.rs:7@213d93f, engine/crates/vg-cli/src/links.rs:10@213d93f, engine/ARCHITECTURE.md:182@213d93f

`mod links`와 `cache/intent-links`는 Intent 항목과 파일을 잇는 git 기록이다. 새 명령을 `vg links`로 지으면 한 이름이 두 개념을 가리킨다.

### X5. 개념 지도의 한 줄은 이름과 경로 패턴이고, 파일은 처음 맞는 줄의 개념이다
- source: engine/crates/vg-store/src/concepts.rs:6-38@213d93f, engine/crates/vg-store/src/concepts.rs:56-79@213d93f

새 연결의 두 끝은 이 개념 이름이다. 코드 이름이나 용어가 아니다. 이름을 바꾸면 그 이름을 쓰던 M 블록도 지도와 맞지 않게 된다.

### X6. 0070은 확인을 reflexion model의 비교로 정했다
- source: engine/docs/decisions/0070-relations-are-checked-on-a-graph-of-resolved-imports.md:7-11@213d93f

스펙과 코드 둘 다에 있으면 Convergence, 스펙에만 있으면 Absence, 코드에 새로 있으면 Divergence다. 새 연결은 파일마다 기준 그림과 지금 그림을 비교한다.
