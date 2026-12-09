# 작업 3. 기억 1만 건 파일 열기 측정과 중앙값 판정

## id

3

## title

기억 1만 건 파일 열기 측정과 중앙값 판정

## goal

10ms 목표를 숫자로 확인할 수 있다.

## units

D7, A2

## files

- engine/xtask/src/main.rs

## blockers

2

## checks

- 수동: engine/에서 cargo xtask measure를 실행해 "걸린 것 없음", "처음 건넴", "이미 건넴" 세 경우의 중앙값이 10ms 이하이고 최악값이 300ms 미만인지 읽는다. 끝난 뒤 .vg/cache/file-index가 있고 git 추적 대상이 아닌지도 본다 (A2)

## done-when

- [ ] term과 사실을 합쳐 1만 개인 프로젝트로 세 경우를 30번씩 잰다.
- [ ] 중앙값 10ms 판정과 기존 최악값 300ms 한계가 함께 동작한다.
- [ ] 색인은 측정 전에 한 번 만들어 둔다.
- [ ] 측정 결과를 작업 보고에 적는다 (R3 확인).
