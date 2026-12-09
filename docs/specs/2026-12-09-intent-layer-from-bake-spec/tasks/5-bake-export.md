# 5. exportSpec 순수 함수 (bake)

## id

5

## title

exportSpec 순수 함수 (bake)

## goal

bake가 스펙 파일을 계약대로 JSON으로 바꾼다. 같은 스펙이면 바이트가 같다.

## units

D19, I8, A13

## design relations

M7 (bake spec show로 읽는다: bake spec show 2026-12-09-intent-layer-from-bake-spec M7)

## files

- $HOME/workspace/bake/lib/specexport.ts
- $HOME/workspace/bake/test/specexport.spec.ts
- $HOME/workspace/bake/test/fixtures/specexport/spec.html
- $HOME/workspace/bake/test/fixtures/specexport/expected.json

## blockers

1, 2

## checks

- 수동: $HOME/workspace/bake에서 npm run check (test/specexport.spec.ts)

## done-when

- [ ] lib/specexport.ts가 node 내장 모듈을 쓰지 않는 순수 함수다.
- [ ] 블록을 파일 순서로 내고 hash는 blockHash, line은 제목 줄이다.
- [ ] HTML 표기를 글자로 되돌린다.
- [ ] text는 제목 줄과 필드 줄을 뺀 본문을 htmlToText로 바꾼 글이고, 표와 그림과 옵션 상자가 든 블록 조각을 fixture로 확인한다.
- [ ] 여덟 종류와 at, replaces를 가진 fixture가 미리 적은 JSON과 바이트가 같고 두 번 찍어도 같다.
- [ ] 시각 칸이 없다.
- [ ] npm run check가 통과한다.
