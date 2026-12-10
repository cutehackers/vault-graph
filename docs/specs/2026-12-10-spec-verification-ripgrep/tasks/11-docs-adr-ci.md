# 11. 문서, 결정 기록, 프로젝트 검사

## id

11

## title

문서, 결정 기록, 프로젝트 검사

## goal

문서에 새 확인을 적고 ast-grep 쓰임과 판 올림 조건을 결정 기록으로 남기고 프로젝트 검사를 모두 통과시킨다.

## units

A12, D27, D7, D10, D16, D21, R2, R6

## files

- engine/ARCHITECTURE.md
- engine/docs/decisions/0069-spec-checks-read-code-with-ast-grep.md
- engine/docs/decisions/README.md
- engine/docs/verification.md
- engine/docs/adopting.md

## blockers

4, 9, 10, 12

## checks

- 수동: engine에서 xtask ci를 돌려 주석, 이름, fmt, clippy, 테스트, 라이선스 검사가 모두 통과하는지 본다

## done-when

- [ ] ARCHITECTURE.md의 vg verify 줄과 Intent layer 절이 바뀐다.
- [ ] 0069가 outline의 쓰임과 tags 질의로 바꿀 조건, 판 올림을 PR 하나로 하는 조건을 적고 decisions/README.md 목록에 올라 있다.
- [ ] verification.md에 vg verify를 구현 뒤 검증 단계의 명령으로, CI를 선택지로 적고 12번 작업의 bake verify 수동 확인 결과를 적는다.
- [ ] adopting.md와 문서에 이미 vg verify를 CI에 둔 저장소가 새 실패를 볼 수 있음을 적는다.
- [ ] workspace에 ast-grep 세 crate가 =0.51.3으로 있고 AstGrep::new는 쓰이지 않는다.
- [ ] xtask ci가 통과한다.
