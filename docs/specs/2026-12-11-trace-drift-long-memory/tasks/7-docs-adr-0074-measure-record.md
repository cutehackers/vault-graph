# 7. 결정 기록 0074, ARCHITECTURE, backlog, 측정 기록, 수동 확인

## id

7

## title

결정 기록 0074, ARCHITECTURE, backlog, 측정 기록, 수동 확인

## goal

문서가 코드와 스펙에 맞고, 잰 시간과 수동 확인 결과가 적히고, 프로젝트 검사가 통과한다.

## units

D13, A12, A13, A14, R1, R2, R3, R4, R5, R6

## files

- engine/ARCHITECTURE.md
- engine/docs/decisions/0074-trace-drift-and-long-memory.md
- engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md
- engine/docs/decisions/README.md
- engine/docs/verification.md
- engine/docs/backlogs/0021-bake-specifier-calls-vg-trace-places.md
- engine/docs/backlogs/README.md

## blockers

3, 5, 6 (웨이브 W5). 쓰기 전에 7단계가 main에 들어왔는지 보고, 결정 0071이 있는지, 번호 0074가 비어 있는지, 7단계가 만든 이름과 모양이 이 스펙의 가정(R1)과 같은지 확인한다. 다르면 번호와 이름을 맞추고 보고한다. backlog 파일은 engine/docs/backlogs/TEMPLATE.md의 틀을 따르고 번호는 그때 비어 있는 다음 번호를 쓴다.

## checks

- 수동: A12. engine에서 cargo xtask measure를 돌려 Trace 연결 5,000개가 든 저장소에서 파일 열기 세 경우의 중앙값이 10 ms 이하, 최악이 300 ms 미만인지 보고 값을 engine/docs/verification.md에 적는다
- 수동: A13. engine에서 cargo xtask ci를 돌리고, 새 vg-verify 모듈이 모델 crate와 코드 reader와 파일 쓰기를 쓰지 않는지, ARCHITECTURE.md와 결정 기록 0074와 결정 0068 한계 절이 이 스펙과 맞는지 읽어 본다
- 수동: A14. 이 저장소에서 vg trace record 뒤에 기록된 정의 줄 하나를 고치고 vg verify를 돌려 그 연결이 Drift 줄로 나오는지, Trace 폴더의 shasum이 앞뒤로 같은지 본다

## done-when

- [ ] 0074가 영어로 쓰이고 R1~R6(7단계 의존, CI와 새 clone에서 안 보임, 줄 글만 봄, 낡은 Trace, 잰 적 없던 시간, 자리 목록 어긋남)과 D6의 사람 결정을 적고 decisions/README.md 목록에 올라 있다.
- [ ] ARCHITECTURE의 Intent layer(상태 넷과 Drift 규칙), Spec items on a file(셋째 길과 근거 줄), verify 출력, CLI commands(vg trace show, vg trace places, vg doctor), Hooks, measure 절이 고쳐지고 0068 한계 절이 0074를 가리킨다.
- [ ] backlog에 "bake specifier가 vg trace places를 부른다"가 TEMPLATE 틀로 적히고 backlogs/README.md 목록에 올라 있다.
- [ ] verification.md에 파일 열기 세 경우의 잰 값이 적혀 있고 한도 안이다.
- [ ] A14에서 Drift 줄이 나오고 Trace 폴더의 shasum이 앞뒤로 같다.
- [ ] cargo xtask ci가 통과한다.
