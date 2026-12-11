# 4. 파일 hook의 근거 줄

## id

4

## title

파일 hook이 항목과 함께 근거 줄을 건넨다

## goal

파일을 열면 hook이 스펙 항목 뒤에 근거 줄을 붙이고, 줄이 지금 파일에 없으면 그렇다고 알린다. 4단계의 한도는 그대로다.

## units

D9, I5, F7, A9

## files

- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/tests/hooks.rs

## blockers

2 (웨이브 W3)

## checks

- engine/crates/vg-cli/tests/hooks.rs
- engine/crates/vg-verify/tests/intent_places.rs

## done-when

- [ ] at도 관찰한 연결도 없고 Trace 연결만 있는 파일을 Read하면 항목과 근거 줄(120자까지)이 additionalContext에 나온다. 대체된 항목은 나오지 않는다.
- [ ] 건넬 항목이 세션당 한 번 거르기를 지난 뒤에만 열린 파일을 한 번 읽고, 줄이 없으면 `recorded line is no longer in this file`을 붙인다. 연결이 없는 파일과 이미 건넨 파일에서는 읽기가 0번이다.
- [ ] 아직 없는 파일, 1 MB를 넘는 파일, 읽기 실패에는 그 표시가 붙지 않고 항목과 근거 줄만 나온다.
- [ ] 항목 5개, 1200자, 세션당 한 번이 그대로이고 줄이 없을 때만 받지 않은 commit과 옮겨 간 줄을 확인해 그 경우에는 표시를 붙이지 않으며 실패해도 exit 0이다. 깨진 Trace 파일은 건너뛴다.
- [ ] hook을 돌린 뒤 Trace 폴더의 파일 목록과 내용이 같다는 단언이 시험에 있다.
