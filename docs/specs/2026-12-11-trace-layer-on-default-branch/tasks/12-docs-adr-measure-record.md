# 12. 결정 기록 0071, ARCHITECTURE, 문서, 수동 확인

## id

12

## title

결정 기록 0071, ARCHITECTURE, 문서, 수동 확인

## goal

문서가 코드와 스펙에 맞고, 수동 확인과 시간 측정 결과가 적히고, 프로젝트 검사가 모두 통과한다.

## units

D15, I6, I7, R1, R2, R3, R4, R6, R7, A19, A20, A21

## files

- engine/ARCHITECTURE.md
- engine/docs/decisions/0071-trace-layer-on-the-configured-branch.md
- engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md
- engine/docs/decisions/README.md
- engine/docs/verification.md
- engine/docs/team.md

## blockers

9, 10, 11 (웨이브 W8)

## checks

- 수동: engine에서 cargo xtask ci를 돌리고, vg-verify와 Trace 기록기가 파일 쓰기와 vg-build를 쓰지 않는지, ARCHITECTURE.md와 결정 기록 0071이 이 스펙과 맞는지 읽어 본다
- 수동: first-parent commit이 1,000개쯤인 저장소에서 첫 vg trace record와 새 commit 하나 뒤 vg trace record의 시간을 재어 engine/docs/verification.md에 적는다
- 수동: 이 저장소에서 vg trace record를 돌린 뒤 vg verify를 돌려 Broken trace 줄이 0개인지 본다

## done-when

- [ ] 0071이 영어로 쓰이고 R1~R4, R6, R7(첫 기록 시간, 근거 줄의 한계, 보고서 없는 기록, solo 판정, 떨어진 프로세스)을 적고 decisions/README.md 목록에 올라 있다.
- [ ] ARCHITECTURE의 Files, Intent layer, Configuration, CLI commands, Hooks, cargo xtask measure 절에 Trace가 들어가고 0068 한계 절이 0071을 가리킨다.
- [ ] verification.md에 첫 기록과 이어 기록의 잰 시간이 적혀 있다(한도 없음). team.md에 Trace는 commit하지 않는다는 점이 적혀 있다.
- [ ] 이 저장소에서 vg verify의 Broken trace 줄이 0개이다.
- [ ] cargo xtask ci가 통과한다.
