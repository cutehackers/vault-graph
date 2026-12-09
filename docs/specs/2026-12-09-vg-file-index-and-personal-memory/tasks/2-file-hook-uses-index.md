# 작업 2. tell_about_the_file에 색인 우선 경로 적용

## id

2

## title

tell_about_the_file에 색인 우선 경로 적용

## goal

이미 건넨 묶음이면 온톨로지를 읽지 않고 끝낸다. 색인에 문제가 있어도 hook의 답은 지금과 같다.

## units

I2, I3, D4, D6, F1, F2, F4, A3, A4

## files

- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/tests/hooks.rs

## blockers

1

## checks

- engine/crates/vg-cli/tests/hooks.rs

## done-when

- [ ] 색인 없음, 원본 변경, 색인 절단, 형식 번호 변경의 네 경우에 출력이 전체 읽기와 같고 색인이 다시 만들어진다. 잠금이 잡혀 있어도 답은 같다 (A3).
- [ ] session-start hook도 Vault를 읽은 뒤 색인을 다시 쓴다.
- [ ] 이미 건넨 묶음이면 원본을 읽지 않고 오류 없이 끝나고, 빈 묶음만 걸리면 표시 파일을 만들지 않는다 (A4).
