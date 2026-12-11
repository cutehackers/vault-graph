# 2. vg-build 정리 판단 읽기와 쓰기

## id
2

## title
vg-build에 정리 판단 read_settled_links와 쓰기를 만든다

## goal
판단 기록에서 undo로 지워지지 않은 정리 판단을 구현 세부 쌍과 대기 쌍 두 묶음으로 읽고, 정리 판단 줄을 쓸 수 있다. 사람의 답이 commit되어 다시 묻지 않게 하는 것이 의도다.

## units
D9, F9, O2, A7

## files
- engine/crates/vg-build/src/new_links.rs
- engine/crates/vg-build/src/lib.rs
- engine/crates/vg-build/tests/new_links.rs

## blockers
없음

## checks
- engine/crates/vg-build/tests/new_links.rs

## done-when
- [ ] new_link_detail, new_link_to_spec 줄이 action, target "<from> -> <to>", details(파일, 근거 줄) 모양으로 쓰인다
- [ ] 같은 쌍의 판단은 늦은 것이 이기고 undo 줄이 지운 판단은 없는 것이다
- [ ] 구현 세부 다음 스펙에 추가는 대기, 반대 순서는 구현 세부다
- [ ] 쓴 사람이 terminal, conversation, viewer 셋 중 하나로 남는다
