# 3. vg-verify의 Trace 모양 검사

## id

3

## title

vg-verify의 Trace 모양 검사

## goal

Trace 파일 전체를 RuleChecker로 모양 검사할 수 있고, vg-verify는 파일을 쓰지 않는다.

## units

D16, I1, I6, A1

## files

- engine/crates/vg-verify/src/trace_shape.rs
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/tests/trace_shape.rs

## blockers

1 (웨이브 W2)

## checks

- engine/crates/vg-verify/tests/trace_shape.rs

## done-when

- [ ] 항목, 파일, 근거 줄, commit을 하나씩 뺀 연결은 각각 위반이다.
- [ ] 근거 줄이 둘이거나 빈 글이거나 commit이 40자리 소문자 16진수가 아니면 위반이다.
- [ ] 넷이 하나씩 맞는 연결은 통과한다.
- [ ] 새 코드는 파일을 쓰지 않는다.
