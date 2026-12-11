# 1. vg-verify 정리 목록 (list_new_link_review)

## id
1

## title
vg-verify에 정리 목록 list_new_link_review를 만든다

## goal
vg-verify가 새 연결, 온톨로지, 정한 쌍을 받아 틀 무리, 번호, 대기 줄, 숨긴 수, 지도에 없는 기록을 돌려준다. 파일을 읽지 않고 vg-build도 부르지 않는다. 목록의 순서와 모양을 모델 없이 정하는 것이 의도다.

## units
D2, D3, D8, D18, I2, F8, O1, O3, A2, A14

## files
- engine/crates/vg-verify/src/new_link_review.rs
- engine/crates/vg-verify/src/new_links.rs
- engine/crates/vg-verify/src/relation_check.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/tests/new_link_review.rs

## blockers
없음

## checks
- engine/crates/vg-verify/tests/new_link_review.rs

## done-when
- [ ] 목록이 틀에 없음, 틀 확인 못 함(까닭 포함), 틀에 있음 순이고 번호가 무리를 넘어 이어진다
- [ ] 이름이 대소문자와 밑줄만 달라도 용어에 맞고, 맞추는 함수는 M 블록 틀 확인과 같은 것이다
- [ ] 정한 쌍은 방향과 파일에 상관없이 숨고 숨긴 수만 센다. 승인된 M 블록이 덮은 쌍은 대기 줄을 내지 않는다
- [ ] 개념 지도에 없는 정리 판단 이름을 따로 돌려준다
- [ ] 같은 입력과 섞은 입력 순서에서 같은 목록이다. vg-verify Cargo.toml에 vg-build와 모델을 부르는 crate가 없다
