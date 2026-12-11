# 6. measure에 Trace 연결 더하기

## id

6

## title

cargo xtask measure의 파일 열기 측정에 Trace 연결을 더한다

## goal

Trace 연결이 많은 저장소에서도 파일 열기가 한도 안인지 measure가 재고, 넘으면 실패한다.

## units

D14

## files

- engine/xtask/src/main.rs

## blockers

2, 4 (웨이브 W4). measure가 정말 이 파일에 있는지 먼저 확인하고, 다른 파일에 있으면 보고한다.

## checks

- 수동: engine에서 cargo xtask measure를 돌려 파일 열기 세 경우가 한도 안에서 통과하는지 본다. A12 판정과 값 기록은 7번 작업이 맡는다.

## done-when

- [ ] 측정 저장소에 Trace 연결 5,000개(파일마다 하나)가 더해진다.
- [ ] "first told"가 경로표의 Trace 길과 hook의 파일 읽기를 거치고, 건넨 글에 근거 줄이 있는지 확인한다.
- [ ] 한도는 중앙값 10 ms, 최악 300 ms 그대로이고 넘으면 measure가 실패한다.
