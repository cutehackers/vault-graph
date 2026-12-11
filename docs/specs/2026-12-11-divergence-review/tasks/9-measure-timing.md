# 9. 실제 세션 시간 측정

## id
9

## title
다섯 줄 목록 정리 시간과 Stop hook 계산 시간을 재어 적는다

## goal
설계문서 6단계의 1분 한도와 Stop hook 계산 시간을 재어 engine/docs/verification.md에 적는다.

## units
A16, A17

## files
- engine/docs/verification.md

## blockers
3, 4, 5, 6

## checks
- 수동: 새 연결 다섯 개가 있는 실제 Claude 세션에서 Stop hook 목록을 받고 한 문장으로 답해 목록이 보인 때부터 정리 결과 줄까지 걸린 시간을 재고, 이 저장소에서 개념 파일 다섯 개를 바꾼 뒤 Stop hook을 지문 없이 한 번, 지문이 같은 상태로 한 번 돌려 시간을 잰다

## done-when
- [ ] 다섯 줄 목록 정리 시간이 verification.md에 있고 1분 안인지 표시했다
- [ ] 처음 계산 시간과 건너뛴 시간이 verification.md에 있다
- [ ] 처음 계산이 1초를 넘으면 그 값과 함께 알렸다
