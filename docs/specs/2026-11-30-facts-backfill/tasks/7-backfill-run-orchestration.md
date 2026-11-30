# 7. 락, 시간대와 마감, llama-server 수명을 묶는 `run_fact_backfill`을 만든다

## id
7

## title
락, 시간대와 마감, llama-server 수명을 묶는 `run_fact_backfill`을 만든다

## goal
backfill 한 번을 락, 서버 준비, 마감 검사, 정리까지 돌릴 수 있다. hook 작업기와 겹치지 않고 마감 전에 서버를 끈다. spec §2 Intent의 "새벽 시간대 작업"과 "backfill이 켜고 끔"을 이어 준다.

## units
D7, D10, D11, F5, F6, F7, F8, I5, A5, A7, A8

## files
- src/vault_graph/interface/composition/adapters/fact_backfill.py
- tests/test_fact_backfill.py
- tests/test_llama_server_process.py

## blockers
1, 2, 6

## checks
- tests/test_fact_backfill.py
- tests/test_llama_server_process.py

## done-when
- [ ] 진입점은 `run_fact_backfill(graph_home, settings, *, vault, dry_run, deadline, attach, server) -> BackfillRun`이고 시계, 락, 서버, attach는 주입한다.
- [ ] 실행 내내 `logs/facts-worker.lock`을 잡아 다른 비차단 flock이 실패한다. 잡혀 있으면 5초 간격으로 30분까지 기다리고, 못 잡으면 서버 없이 `locked`, 종료 0으로 끝낸다. 중간에 풀리면 그때부터 돌고 락을 잡은 뒤 마감을 다시 검사한다.
- [ ] `scheduled` 진입은 시작 시각이 `[start, stop)` 밖이면 서버와 락을 건드리지 않고 `outside_window`로 끝낸다. 23:00~05:00 설정의 00:30 시작은 시간대 안이다. `run`은 마감이 없다.
- [ ] part 시작 전과 묶음 호출 전마다 `마감 - 16분` 이후인지 본다. 이후면 새 호출 없이 정리로 가고 `deadline`, 종료 0이다. 반쯤 추출된 part는 첨부 없이 남고 끝난 묶음은 캐시에 있다.
- [ ] 대상이 있을 때만 서버를 확인하고 대상이 0이면 `/health`도 보지 않는다. `server_not_ready`는 종료 1이다.
- [ ] 호출이 실패하고 `/health`도 200이 아니면 `server_lost`로 끝낸다. 자기가 띄운 서버만 정리하고 claude는 부르지 않는다. 예외가 나도 띄운 서버는 꺼진다.
- [ ] 정리 단계에서 대상 찾기를 다시 해 남은 수를 센다. 상태 파일에 적힌 part와 막힌 part는 세지 않고, 이 값을 `BackfillRun`에 담아 task 1의 끝내기 함수가 쓸 수 있게 한다.
- [ ] `tests/test_llama_server_process.py`는 task 2가 만든 파일이다. 이 task는 A8에 필요한 시험만 더하고 task 2의 시험은 지우지 않는다.
- [ ] A5, A7, A8이 통과한다.
