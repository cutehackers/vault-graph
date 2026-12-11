# 8. ARCHITECTURE, 결정 파일 0071, xtask ci

## id
8

## title
ARCHITECTURE와 결정 파일 0071을 코드에 맞추고 cargo xtask ci를 통과한다

## goal
문서가 코드와 맞고 프로젝트 검사가 통과한다.

## units
D19, A15

## files
- engine/ARCHITECTURE.md
- engine/docs/decisions/0071-new-links-are-settled-by-a-human-sentence.md

## blockers
3, 4, 5, 6

## checks
- 수동: engine에서 cargo xtask ci를 돌려 모두 통과하는지 보고, ARCHITECTURE의 파일 목록, hook 표, 명령 표, 대화 도구 표, 뷰어 절, 이름 표와 결정 파일 0071이 코드와 맞는지 읽는다

## done-when
- [ ] ARCHITECTURE의 파일 목록, Stop hook 줄, 명령 표, vg_review 줄, 뷰어 절, 이름 표에 새 연결과 정리 판단이 적혀 있다
- [ ] 결정 파일 0071이 생겼고 판단 줄 모양과 bake 스펙 수정 허용 범위(결정 0067과의 경계)를 적는다
- [ ] cargo xtask ci가 모두 통과한다
