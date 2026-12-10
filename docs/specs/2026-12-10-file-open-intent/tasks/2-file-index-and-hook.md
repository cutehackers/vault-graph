# 2. 파일 색인의 경로표와 파일 hook의 항목 건네기

## id

2

## title

파일 색인의 경로표와 파일 hook의 항목 건네기

## goal

at이 걸린 파일을 열면 hook이 그 항목을 세션당 한 번 건네게 하고, import 뒤 색인이 오래된 것으로 보이게 한다. at에서 온 연결만 다루고, 관찰한 연결은 작업 3이 같은 경로표에 더한다.

## units

D1, D2, D3, D4, D5, A1, A2

## design relations

M1 (bake spec show로 읽는다: bake spec show 2026-12-10-file-open-intent M1)
M3 (bake spec show로 읽는다: bake spec show 2026-12-10-file-open-intent M3)

## files

- engine/crates/vg-verify/src/file_index.rs
- engine/crates/vg-cli/src/hooks.rs
- engine/crates/vg-cli/tests/hooks.rs

## blockers

1

## checks

- engine/crates/vg-cli/tests/hooks.rs

## done-when

- [ ] 색인 형식 번호가 2이고, 색인에 "저장소 상대 경로 → Intent 항목들" 경로표가 있다.
- [ ] 색인 지문에 intent 폴더의 .ttl 파일과 .vg/cache/intent-links가 이름 순서로 들어간다.
- [ ] .vg/cache/intent-links를 읽는 쪽과 그 형식을 이 작업이 정한다(줄마다 "항목 ID와 저장소 상대 경로"를 탭으로 나눔, 파일 색인 모듈의 문서 주석에 적음). 파일이 없어도 오류가 아니다. 쓰는 쪽은 작업 3이 만든다.
- [ ] hook 경로를 D2대로 바꾼다(상대 경로는 cwd에 붙임, 실제 경로로 바꿈, 파일이 없으면 부모 폴더만, 프로젝트 루트를 뗌). at 값은 쉼표로 나누고 #와 : 뒤를 떼고 앞의 ./를 뗀다.
- [ ] 다른 항목이 vg:supersedes로 대체한 항목은 경로표에 넣지 않는다.
- [ ] 블록 종류로 거르지 않고, 불변 조건, 설계 결정, 설계 관계 순서로 건넨다. 다섯 개와 1200자에서 자르고, 사실이 없고 항목만 있어도 건넨다.
- [ ] 건넬 항목 ID를 이은 키로 mark_once를 쓴다. 표시는 원본을 읽기 전에 하고, 사실의 키와 겹치지 않는다.
- [ ] 색인이 없거나 오래되었거나 깨졌으면 원본에서 같은 답을 만들고 색인을 다시 쓴다. 프로젝트 밖 경로에는 아무것도 건네지 않는다.
- [ ] A1 시험(절대 경로, symlink를 지난 경로, 상대 경로로 열면 건네지고 같은 세션에서 다시 열면 없음)이 통과한다.
- [ ] A2 시험(연결이 없는 파일과 대체된 항목은 출력 없음)이 통과한다.
- [ ] cargo xtask ci가 통과한다.
