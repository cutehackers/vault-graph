# 8. 스펙 게이트 요약에 vg 보고 줄 (bake)

## id

8

## title

스펙 게이트 요약에 vg 보고 줄 (bake)

## goal

사람이 스펙 게이트에서 vg 보고를 본다.

## units

D23, A16

## design relations

M9 (bake spec show로 읽는다: bake spec show 2026-12-09-intent-layer-from-bake-spec M9)

## files

- $HOME/workspace/bake/skills/bake/SKILL.md

## blockers

7

## checks

- 수동: bake의 skills/bake/SKILL.md 3단계를 읽고, bake retro prepare의 prompt_layer에서 over가 거짓인지 본다

## done-when

- [ ] 3단계 게이트 요약 목록에 bake spec intent <spec-id> check가 찍은 줄이 한 구절로 있다.
- [ ] 프롬프트 층 합계가 65,536바이트 아래다.
- [ ] npm run check가 통과한다.
