# 7. bake spec export와 intent 명령, 승인 뒤 import (bake)

## id

7

## title

bake spec export와 intent 명령, 승인 뒤 import (bake)

## goal

승인하면 Intent layer가 저절로 생긴다. vg가 없거나 실패해도 bake의 게이트와 승인은 그대로 돈다.

## units

D20, D21, D22, D25, D26, I7, F10, F11, F12, F13, A14, A15, A19

## design relations

M8 (bake spec show로 읽는다: bake spec show 2026-12-09-intent-layer-from-bake-spec M8)

## files

- $HOME/workspace/bake/lib/node/commands/spec.ts
- $HOME/workspace/bake/test/spec-intent.spec.ts
- $HOME/workspace/bake/test/fixtures/fake-vg/vg

## blockers

5

## checks

- 수동: $HOME/workspace/bake에서 npm run check (test/spec-intent.spec.ts)

## done-when

- [ ] bake spec export가 JSON을 찍고 저장소 밖 스펙이면 이유를 찍고 1로 끝난다.
- [ ] bake spec intent check|import가 같은 JSON을 표준 입력으로 vg intent <동작> -에 넘기고 vg의 줄을 그대로 보인다.
- [ ] vg가 127이면 vg not found, 124이면 vg timed out, 그 밖의 코드이면 첫 줄 뒤에 (Intent layer skipped)를 붙여 찍고 0으로 끝난다.
- [ ] mark approved는 상태 줄을 먼저 쓴 뒤 import를 부르고, import가 실패해도 0으로 끝나며 실패 줄을 찍는다.
- [ ] implemented 같은 다른 상태에는 vg를 부르지 않는다.
- [ ] 저장소 밖 스펙이면 vg를 부르지 않고 spec outside the repository: Intent layer skipped를 찍고 0으로 끝난다.
- [ ] adapter 설정 칸을 더하지 않는다.
- [ ] spec.ts의 도움말 글을 새 명령에 맞춘다.
- [ ] npm run check가 통과한다.
