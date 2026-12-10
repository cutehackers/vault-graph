# 12. bake verify가 vg verify를 부른다 (bake 저장소)

## id

12

## title

bake verify가 vg verify를 부른다 (bake 저장소)

## goal

검증 단계가 테스트 명령 다음에 vg verify를 부르고 실패하면 검증을 실패로 기록한다.

## units

D17, F13, A11

## design relations

M9 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M9)

## files

- $HOME/workspace/bake/lib/node/commands/delivery.ts
- $HOME/workspace/bake/test/verify-vg.spec.ts

## blockers

8

## checks

- 수동: bake 저장소에서 Absence가 있는 작업 트리로 bake verify를 돌려 검증이 실패하고 첫 실패 줄이 나오는지 본다. vg를 PATH에서 빼거나 intent 파일을 지우고 다시 돌려 한 줄을 찍고 테스트 결과만으로 끝나는지 본다
- 수동: $HOME/workspace/bake에서 npm run check (test/verify-vg.spec.ts)

## done-when

- [ ] delivery.ts의 verify 함수가 프로젝트 테스트 명령 다음에 vg verify를 부른다.
- [ ] vg verify가 1로 끝나면 검증이 실패하고 첫 실패 줄을 보여 준다.
- [ ] vg나 intent 파일이 없거나 시간이 넘으면 한 줄을 찍고 넘어간다. handoff 게이트는 그대로다.
- [ ] 가짜 vg 스크립트로 세 경우를 시험한 test/verify-vg.spec.ts가 있다.
- [ ] npm run check가 통과한다.
