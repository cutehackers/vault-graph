# 2. 경로표의 Trace 길

## id

2

## title

경로표에 Trace 길을 더한다

## goal

파일 hook의 경로표가 Trace 연결의 파일을 셋째 길로 가지고 칸에 근거 줄을 담는다. 그래서 hook이 Trace만 있는 파일에서도 항목을 찾을 수 있다.

## units

D8

## files

- engine/crates/vg-verify/src/intent_places.rs
- engine/crates/vg-verify/tests/intent_places.rs

## blockers

1 (웨이브 W2)

## checks

- engine/crates/vg-verify/tests/intent_places.rs

## done-when

- [ ] 약속된 자리에 드는 Trace 연결의 파일이 종류와 상관없이 경로표에 들어가고, 칸에 근거 줄이 담긴다. 한 항목이 한 파일에 연결을 여럿 가지면 자리 글 순서로 첫 줄만 담는다.
- [ ] 대체된 항목은 표에 들어가지 않는다. 깨진 Trace 파일은 건너뛰고 stderr에 한 줄을 남긴다.
- [ ] 형식 번호가 2이고 fingerprint에 Trace 파일들이 들어간다. 형식 번호 1인 옛 cache는 버려지고, Trace 파일을 바꾸면 표가 다시 만들어진다.
- [ ] 기존 경로표 시험이 그대로 통과한다.
