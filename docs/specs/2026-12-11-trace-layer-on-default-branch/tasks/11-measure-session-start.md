# 11. measure에 session-start Trace 확인 시간

## id

11

## title

measure에 session-start Trace 확인 시간

## goal

cargo xtask measure가 session-start의 Trace 확인 시간을 재고 한도를 넘으면 실패한다.

## units

D21, R8, A27

## files

- engine/xtask/src/main.rs

## blockers

10 (웨이브 W7)

## checks

- 수동: cargo xtask measure를 돌려 session-start Trace 확인 시간(tip 그대로, tip 움직임)의 중앙값이 한도 안인지 본다

## done-when

- [ ] tip이 그대로일 때와 움직였을 때를 나누어 재고 둘 다 출력한다.
- [ ] 중앙값 50 ms를 넘으면 measure가 실패한다.
- [ ] 두 경우 모두 중앙값이 50 ms 이하다.
