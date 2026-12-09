# 작업 8. ARCHITECTURE.md와 결정 0065·0066 추가

## id

8

## title

ARCHITECTURE.md와 결정 0065·0066 추가

## goal

문서가 새 동작을 같은 변경에서 설명한다.

## units

D20, A18

## files

- engine/ARCHITECTURE.md
- engine/docs/decisions/0065-file-hook-reads-a-path-index.md
- engine/docs/decisions/0066-solo-mode-and-team-mode.md
- engine/docs/decisions/README.md

## blockers

3, 7

## checks

- 수동: engine/ARCHITECTURE.md의 Files 절, hooks 표, 측정 절과 engine/docs/decisions/README.md를 읽는다 (A18)

## done-when

- [ ] Files 절에 cache/file-index와 공유 상태별 .gitignore가 있다.
- [ ] hooks 표의 pre-tool 줄과 측정 절을 고쳤다.
- [ ] 0065, 0066 파일과 README 표 두 줄이 있다.
