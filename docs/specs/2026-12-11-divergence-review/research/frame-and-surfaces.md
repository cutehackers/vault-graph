# 틀과 보여 주는 자리

213d93f의 코드와 bake 저장소를 읽고 적었다.

### X13. M 블록의 틀 확인은 이름을 접어서 용어 이름이나 별칭과 같은지만 보고, 없으면 unchecked다
- source: engine/crates/vg-verify/src/intent.rs:136-189@213d93f

`find_term`은 `fold_text`로 대소문자와 `-`, `_`, 공백을 접어 같은 이름을 찾는다. 용어가 없으면 "no term is named", 종류가 없으면 "has no kind"다. 함수는 모듈 밖에 열려 있지 않다.

### X14. 틀 대조는 관계 이름이 같은 정의만 보고, 이름 없는 화살표에 쓸 종류 쌍 대조는 없다
- source: engine/crates/vg-store/src/ontology.rs:79-93@213d93f, engine/crates/vg-store/src/ontology.rs:170-205@213d93f

`check_against_frame`은 두 용어의 종류를 찾고, 같은 이름의 관계 정의 중 종류 쌍이 맞는지 본다. 코드 화살표에는 관계 이름이 없다. 그래서 "두 종류 사이에 어떤 관계 정의든 있는가"는 새로 짜야 한다. 재료인 `kinds`와 `relation_definitions`는 이미 메모리에 있다.

### X15. 틀은 사람이 쓰지 않고 추론되며 문턱은 조정되지 않았다
- source: engine/ARCHITECTURE.md:146-152@213d93f

종류는 묶음에서 제안되고, 관계 정의는 같은 종류 쌍에 같은 관계가 여러 번 나오면 제안된다.

### X16. vg diff 요약은 규칙, 사실, 두 답, 용어 수만 담고, vg verify는 점검이 통과하면 같은 요약을 찍는다
- source: engine/crates/vg-cli/src/gitflow.rs:108-223@213d93f, engine/crates/vg-cli/src/gitflow.rs:436-442@213d93f

요약은 Markdown이다. Intent layer나 새 연결은 들어 있지 않다.

### X17. 뷰어 위 탭은 그래프, 용어, 사실, 틀 넷이고, 보정 기록은 옆 칸의 절이다
- source: engine/crates/vg-cli/viewer/page.html:22-24@213d93f, engine/crates/vg-cli/viewer/page.html:33-44@213d93f, engine/crates/vg-cli/src/viewer.rs:113-194@213d93f

뷰어 자료는 `describe_graph(store)`가 만든 JSON 하나다. git 폴더나 새 연결은 받지 않는다. 브리프의 "보정 기록 탭"은 탭이 아니다.

### X18. bake에는 승인된 스펙을 고치는 명령이 없고, 엔진과 bake는 서로의 폴더를 쓰지 않는다
- source: bake 저장소 lib/node/commands/spec.ts:337-344 (commit 확인 못 함), engine/docs/decisions/0067-intent-layer-from-a-bake-spec.md:9@213d93f, engine/docs/decisions/0067-intent-layer-from-a-bake-spec.md:16@213d93f

bake spec의 하위 명령은 new, skeleton, mark, list, export, intent다. 0067은 승인된 스펙을 bake에서 고치지 않는다고 적는다. 그래서 스펙에 관계를 더하는 일은 새 스펙 한 판이다.

### X19. 대화 도구는 넷이고, vg_review의 동작 중 approve_batch가 번호 목록을 받는다
- source: engine/crates/vg-cli/src/mcp.rs:115@213d93f, engine/ARCHITECTURE.md:308-317@213d93f

vg_review는 "모델이 제안하고 사람이 아직 정하지 않은 것"을 다룬다.
