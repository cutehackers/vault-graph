# 작업 9. 변경이 engine/ 안의 1·2단계뿐인지 확인하고 CI 통과

## id

9

## title

변경이 engine/ 안의 1·2단계뿐인지 확인하고 CI 통과

## goal

이번 변경이 요청 범위를 넘지 않았음을 확인한다.

## units

I9, A19

## files

- (없음: 파일을 쓰지 않는 확인 작업)

## blockers

8

## checks

- 수동: 변경 diff의 파일 목록을 보고 engine/에서 cargo xtask ci를 돌린다 (A19)

## done-when

- [ ] 바뀐 파일이 모두 engine/ 아래에 있다.
- [ ] 3~8단계 기능에 해당하는 코드가 없다.
- [ ] cargo xtask ci가 통과한다.
