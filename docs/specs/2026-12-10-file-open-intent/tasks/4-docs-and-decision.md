# 4. 문서와 설계 결정 기록

## id

4

## title

문서와 설계 결정 기록

## goal

바뀐 동작을 engine/ARCHITECTURE.md에 반영하고 새 결정을 파일로 남긴다. 다음에 이 코드를 만지는 사람이 왜 이렇게 만들었는지 알 수 있다.

## units

없음

## files

- engine/ARCHITECTURE.md
- engine/docs/decisions/0068-file-open-intent.md
- engine/docs/decisions/README.md

## blockers

1, 2, 3

## checks

- 수동: engine/에서 cargo xtask ci 실행

## done-when

- [ ] ARCHITECTURE.md에 색인 형식 2와 경로표, 지문에 들어가는 파일, 작업 기록 칸, 관찰한 연결의 cache, 파일 hook의 새 출력이 적혀 있다.
- [ ] 결정 0068이 스펙 2026-12-10-file-open-intent의 결정을 요약하고 스펙 위치를 가리킨다.
- [ ] 결정 0068이 관찰 방식, 지문 규칙, 기본 브랜치 찾기를 다룬다.
- [ ] README 표에 0068 행이 있다.
- [ ] cargo xtask ci가 통과한다.
