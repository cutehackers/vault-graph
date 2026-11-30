# 8. `vg facts backfill run|on|off|status`와 숨은 `scheduled` 명령을 만든다

## id
8

## title
`vg facts backfill run|on|off|status`와 숨은 `scheduled` 명령을 만든다

## goal
사람이 명령으로 backfill을 돌리고 예약하고 상태를 볼 수 있다. 예약 실행이 끝나면 스스로 예약을 지운다. spec §2 Intent의 "일단 새벽시간에 작업"과 "다 끝나면 예약을 스스로 지움"을 사용자가 만지는 곳에서 맡는다.

## units
D1, D14, A10

## files
- src/vault_graph/interface/cli/facts_commands.py
- tests/test_cli_facts_backfill.py

## blockers
1, 7

## checks
- tests/test_cli_facts_backfill.py (A10)

## done-when
- [ ] `run`은 `--vault NAME`, `--dry-run`, `--retry-skipped`를 받는다. `on [--at HH:MM] [--until HH:MM]`, `off`, `status`, 숨은 `scheduled`가 있다. `scheduled`는 시간대 검사와 예약 지우기만 `run`과 다르다.
- [ ] part마다 `<vault> <part 상대 경로> <none|v1> <written|replaced|exists|no_facts|rejected|skipped|failed> [이유]` 한 줄을 바로 낸다. Vault마다 요약 한 줄과 끝에 전체 요약과 멈춘 이유를 낸다.
- [ ] `failed`나 서버 문제가 있으면 종료 1이고 `deadline`, `locked`, `outside_window`는 0이다.
- [ ] `logs/facts-backfill-runs.jsonl`에 실행마다 한 줄을 적는다. 시작·끝 시각, 멈춘 이유, 결과별 수, 남은 수, 막힌 Vault가 들어간다.
- [ ] `--dry-run`은 대상과 수만 내고 서버, 락, 캐시, 상태 파일, Vault를 건드리지 않는다.
- [ ] `status`는 예약 상태, 시간대, Vault별 남은 수, 상태 파일에 적힌 수, 막힌 Vault, 마지막 실행을 보인다.
- [ ] 예약 실행이 끝났을 때 남은 대상이 없으면 실행 기록, plist 삭제, bootout 순서로 끝낸다(task 1의 함수). 막힌 part 수는 `done` 기록에 적는다.
- [ ] 테스트는 가짜 예약, 서버, attach로 돌아 실제 LaunchAgents, `launchctl`, llama-server를 건드리지 않고 A10이 통과한다.
