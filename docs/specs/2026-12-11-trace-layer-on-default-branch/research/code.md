# 7단계에 쓸 vg 코드가 지금 가진 것

모든 참조는 이 저장소 commit 213d93f에서 읽었다. 읽기만 했고 아무것도 돌리지 않았다.

### X9. Convergence의 근거 글은 언제나 코드 한 줄이지는 않다
- source: engine/crates/vg-verify/src/intent_check.rs:222-250@213d93f, engine/crates/vg-verify/src/invariant_check.rs:669-724@213d93f, engine/crates/vg-verify/src/invariant_check.rs:741-746@213d93f, engine/crates/vg-verify/src/code_graph.rs:31-43@213d93f

`at`이 파일만 가리키면 근거 글은 그 파일 경로다. 줄이 아니다. `at`이 `#Symbol`이면 근거 글은 정의 줄을 앞뒤 공백만 뗀 것이다. 불변 조건의 근거 글은 첫 시험 줄에 " 외 N개", " (보고서 통과)", 메모가 붙을 수 있다. 설계 관계의 근거 글은 import가 걸친 줄 가운데 대상 이름이 든 줄이다. 그런 줄이 없으면 첫 줄로 물러난다. 원래 줄 글은 검사 안에 있지만 `IntentFinding`에 따로 담기지 않는다.

### X10. concept map 줄의 결과는 스펙 ID와 블록 ID가 비어 있다
- source: engine/crates/vg-verify/src/relation_check.rs:80-88@213d93f, engine/crates/vg-cli/src/intent.rs:135-147@213d93f

concept map 한 줄의 결과는 `spec`과 `block`이 빈 글이다. 출력은 `concepts:<name>`으로 바꿔 찍는다. 이런 결과에는 Intent layer 항목이 없다.

### X11. 4단계는 연결 파일을 저장소에 두면 매 세션 바뀌고 브랜치끼리 충돌한다고 보고 cache에만 두었다
- source: engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md:11@213d93f, engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md:16@213d93f, engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md:26@213d93f

결정 0068은 "git 기록이 다시 만들 재료를 이미 다 가진다"를 이유로 들었다. 같은 결정의 한계 절은 "7단계가 이 연결에 근거 줄을 붙인다"고 적었다.

### X12. solo 모드에서는 intent 파일이 git 기록에 없다
- source: engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md:22@213d93f, engine/crates/vg-store/src/store.rs:463-484@213d93f

solo 모드의 `.vg/.gitignore`는 `*`로 시작한다. 그래서 `.vg/` 아래는 commit되지 않는다. 지난 commit의 intent 파일을 `git show`로 읽을 수 없다. team 모드에서는 읽을 수 있다.

### X13. intent 파일과 concept map은 글에서 바로 읽을 수 있다
- source: engine/crates/vg-cli/src/intent.rs:165-169@213d93f, engine/crates/vg-store/src/concepts.rs:82-90@213d93f, engine/crates/vg-cli/src/links.rs:291-297@213d93f

`read_intent_text(path, text)`와 `read_concept_text(text)`는 파일이 아닌 글을 받는다. 4단계는 이미 `git show <commit>:<path>`로 읽은 intent 글을 `read_intent_text`에 넣는다.

### X14. session-start hook은 4단계 연결을 갱신하고, 실패해도 세션을 막지 않는다
- source: engine/crates/vg-cli/src/hooks.rs:302-312@213d93f, engine/crates/vg-cli/src/links.rs:335-384@213d93f, engine/ARCHITECTURE.md:306@213d93f

`handle_session_start`는 `refresh_links`를 부른다. `refresh_links`는 git이나 기본 브랜치가 없으면 조용히 돌아간다. 쓰기에 실패하면 stderr에 한 줄을 남긴다. hook은 내부 오류에도 exit 0으로 끝난다.

### X15. 시험 보고서가 없으면 불변 조건의 Convergence는 "이름이 맞는 시험이 있다"는 뜻이다
- source: engine/crates/vg-verify/src/invariant_check.rs:741-746@213d93f, engine/crates/vg-verify/src/invariant_check.rs:680-724@213d93f

보고서가 없으면 시험 줄을 찾기만 해도 Convergence다. 보고서가 있으면 그 시험이 통과해야 Convergence다. 실패는 Invariant violation, 없음이나 건너뜀은 Absence가 된다.

### X16. team 모드의 무시 목록은 ontology 아래 log, proposed, held만 뺀다. 빠진 줄은 init과 setup이 더한다
- source: engine/crates/vg-store/src/store.rs:29-37@213d93f, engine/crates/vg-store/src/store.rs:463-484@213d93f, engine/crates/vg-store/src/store.rs:453@213d93f

`IGNORED` 목록에 없는 `ontology/` 아래 새 폴더는 team 모드에서 commit 대상이 된다. `write_ignore`는 목록의 줄 가운데 파일에 없는 줄만 뒤에 더한다. 사람이 적은 줄은 그대로 둔다.

### X17. `vg verify`는 지금 작업 폴더 파일을 읽고, 비교 기준 commit만 git에서 읽는다
- source: engine/crates/vg-cli/src/gitflow.rs:225-252@213d93f, engine/crates/vg-cli/src/gitflow.rs:320-328@213d93f, engine/crates/vg-cli/src/gitflow.rs:383-396@213d93f

프로젝트 파일 목록은 `git ls-files --cached --others`로 얻는다. 결과의 commit 칸에는 `HEAD`를 넣는다. 작업 폴더가 HEAD와 달라도 그렇다. 비교 기준 commit의 파일은 `git ls-tree`와 `git show <base>:./<path>`로 읽는다.
