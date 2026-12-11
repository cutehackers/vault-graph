# 번호 목록 검토와 판단 기록은 지금 어떻게 도는가

213d93f의 코드와 결정 파일을 읽고 적었다.

### X7. Stop hook은 기록 알림을 먼저 보고, 제안이 있을 때만 세션에 한 번 목록을 보인다
- source: engine/crates/vg-cli/src/hooks.rs:924-966@213d93f, engine/crates/vg-build/src/review.rs:358-364@213d93f, engine/crates/vg-store/src/store.rs:246-259@213d93f

`stop_hook_active`면 아무것도 하지 않는다. 그다음 `remind_to_record`가 먼저다. `list_pending_to_ask`는 제안이 없으면 빈 목록을 주고, 있으면 `sessions/<id>.asked` 표시 파일을 한 번만 만든다. 제안이 없으면 Stop hook은 아무것도 내지 않는다.

### X8. 보인 번호 목록은 cache/batch.json에 남고, 번호는 그 목록에만 적용된다
- source: engine/crates/vg-build/src/review.rs:226-356@213d93f

`show_batch`는 목록이 바뀌었을 때 보인 id와 시각을 적는다. `approve_batch`는 보인 목록이 없으면 거절하고, 0이거나 목록보다 큰 번호도 거절한다. 다 처리한 뒤 보인 목록을 비운다.

### X9. 대화의 일괄 승인은 목록을 보인 뒤의 최근 프롬프트에 그 말이 있을 때만 받는다
- source: engine/crates/vg-cli/src/mcp.rs:409-437@213d93f, engine/crates/vg-store/src/store.rs:1037-1049@213d93f, engine/docs/decisions/0040-batch-review-by-the-users-words.md:14-16@213d93f

`has_latest_prompt_saying`은 정규화한 말이 두 글자 이상이고 최근 프롬프트에 들어 있는지 본다. 거절 글은 터미널 명령 `vg review approve --all`을 알려 준다.

### X10. 판단은 judgments.jsonl에 한 줄씩 더해지고, 누가 했는지는 터미널, 대화, 뷰어 셋이다
- source: engine/crates/vg-model/src/state.rs:10-14@213d93f, engine/crates/vg-model/src/state.rs:137-145@213d93f, engine/crates/vg-store/src/store.rs:698-708@213d93f, engine/crates/vg-build/src/review.rs:31-49@213d93f

한 줄은 시각, 한 쪽, action, target, details다. 쓰기 함수 `write_judgment`는 vg-build에 있고, 읽기와 더하기는 vg-store에 있다.

### X11. undo 판단으로 앞 판단을 지우는 해석은 vg-build 안에만 있다
- source: engine/crates/vg-build/src/frame.rs:341-366@213d93f

`list_judgments_in_force`는 `pub(crate)`다. action `undo`의 details `undoes`, `undoes_at`과 target이 맞는 판단을 뺀다. vg-verify는 vg-build에 기댈 수 없다(engine/ARCHITECTURE.md:36@213d93f).

### X12. 판단 기록은 팀 모드에서 commit되고 union으로 합쳐지며, 솔로 모드에서는 .vg 전체가 git 밖이다
- source: engine/ARCHITECTURE.md:83@213d93f, engine/ARCHITECTURE.md:115-118@213d93f, engine/docs/decisions/0045-judgments-are-recorded.md:7-15@213d93f

0045는 "아니오"가 다음 build에도 남도록 판단 기록을 공유한다고 적는다. 팀원의 build도 같은 거절을 따른다.
