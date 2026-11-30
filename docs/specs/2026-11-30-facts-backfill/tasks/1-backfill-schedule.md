# 1. backfill 설정과 launchd 예약, 다 끝났을 때 plist 지우기

## id
1

## title
backfill 설정과 launchd 예약, 다 끝났을 때 plist 지우기

## goal
`configs/backfill.json`의 시간대와 서버 옵션을 읽고 LaunchAgent를 설치·제거할 수 있다. 다 끝난 실행은 plist를 먼저 지우고 마지막에 bootout한다. spec §2 Intent의 "매일 밤 시간대 예약"과 "예약을 스스로 지움"을 맡는다.

## units
D9, D13, I6, F11, F12, A9

## files
- src/vault_graph/operation/scope/backfill_settings.py
- src/vault_graph/interface/composition/adapters/fact_backfill_schedule.py
- src/vault_graph/interface/composition/adapters/dream_schedule.py
- tests/test_backfill_settings.py
- tests/test_fact_backfill_schedule.py

## blockers
없음

## checks
- tests/test_backfill_settings.py
- tests/test_fact_backfill_schedule.py
- tests/test_dream_schedule.py
- tests/test_cli_dream_schedule.py

## done-when
- [ ] `backfill.json`이 없으면 기본값이다. 키는 version, start, stop, server_binary, server_args, server_ready_s다. 같은 start와 stop, 모르는 키는 거부한다. stop이 start보다 이르면 다음 날로 본다.
- [ ] `LaunchdBackfillSchedule`이 `io.vault-graph.facts-backfill.<해시 8자>.plist`를 쓴다. `StartCalendarInterval {Hour, Minute}`, `scheduled --graph-home <home>`, ProcessType Background, 설치 시점의 Python과 환경, 로그 `logs/facts-backfill.log`를 담고 bootstrap한다.
- [ ] bootstrap이 실패하면 설정은 남고 종료 1이다. macOS가 아니면 `unsupported`다.
- [ ] 끝내기 함수는 남은 대상이 0이거나 막힌 part만 남았을 때 실행 기록 콜백, plist 삭제, bootout 순으로 부른다. 남은 대상이 있으면 지우지 않는다. bootout이 실패해도 plist는 이미 없다.
- [ ] 테스트는 가짜 `launchctl`과 임시 LaunchAgents 폴더만 쓴다.
- [ ] `dream_schedule.py`에서는 공용 부분만 꺼내고 `tests/test_dream_schedule.py`, `tests/test_cli_dream_schedule.py`는 바뀌지 않은 채 통과한다.
