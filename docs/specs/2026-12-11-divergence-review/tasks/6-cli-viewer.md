# 6. 뷰어 새 연결 탭

## id
6

## title
뷰어에 "새 연결" 탭을 더하고 vg review open에만 단추를 둔다

## goal
뷰어 자료에 정리 목록을 넣고 위 탭에 "새 연결"을 더한다. vg review open에서만 줄마다 스펙에 추가, 구현 세부, 되돌리기 단추를 둔다.

## units
D15, A11

## files
- engine/crates/vg-cli/src/viewer.rs
- engine/crates/vg-cli/viewer/page.html
- engine/crates/vg-cli/tests/viewer.rs

## blockers
3

## checks
- engine/crates/vg-cli/tests/viewer.rs

## done-when
- [ ] vg view의 자료 JSON에 정리 목록, 대기 줄, 숨긴 쌍이 있고 페이지에 "새 연결" 탭이 있다. vg view는 읽기만 한다
- [ ] vg review open에서 구현 세부 단추가 by viewer 판단 줄을 쓰고, 되돌리기가 undo 줄을 써서 다시 목록에 나온다
- [ ] 스펙에 추가를 누르면 초안 칸이 보인다
