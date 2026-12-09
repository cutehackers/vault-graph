# 2. bake SPEC.md 결정 행과 두 저장소 변경 범위 (bake)

## id

2

## title

bake SPEC.md 결정 행과 두 저장소 변경 범위 (bake)

## goal

bake가 SPEC과 테스트를 먼저 고친다는 규칙대로, 이후 bake 작업이 따를 결정 행을 먼저 둔다.

## units

D15, D24, A17

## files

- $HOME/workspace/bake/docs/SPEC.md

## blockers

없음

## checks

- 수동: $HOME/workspace/bake에서 npm run check (docs/SPEC.md §5의 새 결정 행을 읽는다)

## done-when

- [ ] §5에 export, intent 명령, 승인 뒤 import, 저장소 밖 스펙, 설정 없이 호출하는 규칙을 적은 결정 행이 있다.
- [ ] vg 저장소와 bake 저장소를 함께 바꾸고 bake는 자기 npm run check로 따로 확인한다고 적혀 있다.
- [ ] bake 저장소에서 npm run check가 통과한다.
