# 새벽 실행, llama-server, 절전

2026-11-30에 src/vault_graph/, docs/TODO.md, `$HOME/.vault-graph/configs/`, LaunchAgents를 읽고 `launchctl list`, `pmset -g`, `pgrep`, `curl`을 돌려 확인했다.

### X40. vault-graph에는 시각으로 도는 작업이 dream LaunchAgent 하나뿐이다
- source: src/vault_graph/interface/composition/adapters/dream_schedule.py:1-15, 103-106, 117-138

`LaunchdDreamSchedule`은 Graph Home마다 `$HOME/Library/LaunchAgents/io.vault-graph.dream.<해시 8자>.plist`를 쓰고 `launchctl bootstrap gui/<uid>`로 올린다. plist는 `dream scheduled --graph-home <home>`을 `StartCalendarInterval {Hour, Minute}`, `ProcessType: Background`로 실행하고 로그는 `logs/dream-schedule.log`다. macOS가 아니면 `unsupported`를 돌려준다.

### X41. `configs/dream.json`의 `run_at`이 실행 시각이고 기본값은 01:00이다
- source: src/vault_graph/operation/scope/dream_settings.py:1-19, 34-58, 167-175

필드는 `version`, `enabled`, `model`, `pending_cap`, `proposals_per_run`, `interval_hours`, `bundle_limit`, `due_exchanges`, `run_at`이다. `run_at`은 현지 시각 "HH:MM"이다. 파일이 없거나 깨지면 꺼짐으로 읽는다.

### X42. 이 컴퓨터에서 dream은 켜져 있고 01:00에 돈다
- source: `cat $HOME/.vault-graph/configs/dream.json`, `plutil -p $HOME/Library/LaunchAgents/io.vault-graph.dream.5667cfd9.plist`, `launchctl list | grep vault-graph`

plist의 Python은 uv tool 설치본(`$HOME/.local/share/uv/tools/vault-graph/bin/python`)이다. `launchctl list`에 상태 0으로 나온다.

### X44. `vg dream on|off|at HH:MM`이 작업을 설치·제거·재설치한다
- source: src/vault_graph/interface/cli/dream_commands.py:14-19, 68-118, 325-346

설치에 실패해도 설정은 남고 명령은 1로 끝난다. 숨은 명령 `scheduled`가 launchd 진입점이다. 테스트는 `_schedule_for`를 바꿔 끼워 `launchctl`을 부르지 않는다.

### X45. 예약 dream은 프로젝트를 하나씩 돌고 worker 락을 프로젝트마다 최대 30분 기다린다
- source: src/vault_graph/interface/composition/adapters/dream_scheduled_run.py:1-19, 40-77

`logs/dream-worker.lock`을 5초 간격으로 최대 30분 기다리고, 못 잡으면 `locked`로 적고 다음으로 넘어간다. 한 프로젝트 오류가 나머지를 멈추지 않는다. 판단은 `claude -p`로 한다.

### X46. 마지막 예약 dream은 2026-11-30 01:03 KST에 돌았고 모든 프로젝트를 건너뛰었다
- source: `$HOME/.vault-graph/logs/dream-runs.jsonl`, `$HOME/.vault-graph/logs/dream-schedule.log`

이유는 `nothing_to_judge`와 `pending_cap`이었다. 01:00 작업이 실제로 돈다는 기록이다.

### X47. plist는 설치한 Python과 PATH, HOME 등 환경을 복사해 둔다
- source: src/vault_graph/interface/composition/adapters/dream_schedule.py:6-10, 35, 144-165, 230-272

launchd 작업은 로그인 셸 환경을 받지 않으므로 `EnvironmentVariables`에 넣는다. plist의 Python이 없어지거나 시각이 다르면 `state()`가 `stale`로 보고한다.

### X48. `start_fact_worker`는 hook이 부르는 분리 프로세스 시작기이고 스케줄러가 아니다
- source: src/vault_graph/interface/composition/adapters/fact_worker.py:1-7, 140, 322-363, src/vault_graph/interface/cli/hook_commands.py:510-526

`logs/facts-worker.lock`을 대기 없이 잡고 `vg facts worker --lock-fd <fd>`를 `start_new_session=True`로 띄운다. 락이 잡혀 있으면 시작하지 않는다.

### X49. dream worker도 hook에서 같은 방식으로 뜨고 예약 실행과 락을 같이 쓴다
- source: src/vault_graph/interface/composition/adapters/dream_worker.py:65-66, 122, 833-871, src/vault_graph/interface/cli/hook_commands.py:543-555

### X51. 저장소에 cron, `caffeinate`, `pmset` 코드는 없다
- source: `grep -rnE "caffeinate|pmset|IOPMAssertion" .`, `grep -rniE "crontab|StartCalendarInterval" src/`

시각으로 시작하는 코드는 dream 예약 하나뿐이고, 실행 중 절전을 막는 코드는 없다.

### X52. llama-server 기본 주소는 `http://127.0.0.1:8080`, 기본 모델은 `$HOME/llm/models/Qwen3.5-27B-Q4_K_M.gguf`다
- source: src/vault_graph/operation/scope/facts_settings.py:29-36, 82-95

`configs/facts.json`의 키는 `version`, `enabled`, `extractor`(`auto`|`claude`|`llama-server`), `endpoint`, `model`이다.

### X53. llama-server는 `GET <endpoint>/health`가 200일 때만 응답하는 것으로 본다
- source: src/vault_graph/interface/composition/adapters/llama_health.py:1-42

모델을 올리는 동안의 503, 연결 거부, 타임아웃은 모두 응답 없음이다. 타임아웃은 worker 2.0초, `vg facts status` 1.0초, hook 0.3초다.

### X54. `auto`는 llama-server가 응답할 때만 고르고, concept pilot은 claude로 넘어가지 않고 멈춘다
- source: src/vault_graph/operation/scope/facts_settings.py:114-127, src/vault_graph/interface/cli/concept_commands.py:13-14, 120-121, 196-213, 304-311, src/vault_graph/interface/composition/adapters/llama_fact_extractor.py:30, 33-91

`--extractor llama-server` pilot은 서버가 응답하지 않으면 "Start llama-server and run again."을 내고 1로 끝난다. 요청 타임아웃은 900초다.

### X55. llama-server를 띄우는 코드도, launchd 작업도 없다
- source: `grep -rn "llama" src/`, `ls $HOME/Library/LaunchAgents/`, `launchctl list | grep -i llama`, `which llama-server`

바이너리는 `/opt/homebrew/bin/llama-server`에 있다. 결정필요2(docs/TODO.md)에는 "꺼져 있으면 켜고 로컬로 추출한다"와 part당 약 14초 측정이 있다.

### X56. 2026-11-30 16:30 KST에 llama-server는 돌고 있지 않았다
- source: `curl -s -m 2 http://127.0.0.1:8080/health` (rc 7), `pgrep -fl llama`

### X57. 사실 추출은 꺼져 있고 추출기는 `claude`다. 메모리는 36 GiB다
- source: `cat $HOME/.vault-graph/configs/facts.json`, `ls -la $HOME/llm/models/*.gguf`, `sysctl -n hw.memsize`

모델 파일은 Qwen3.5-27B-Q4_K_M 약 16.7GB, gemma-4-31B 약 18.3GB, Qwen3.5-9B 약 5.7GB 등이다.

### X58. 시스템 절전은 0이고 예약된 깨우기는 없다
- source: `pmset -g`, `pmset -g custom`, `pmset -g sched`

`sleep 0`, `standby 0`, `powernap 1`이고 AC 전원 프로필만 있다. 절전하지 않으므로 새벽 작업은 돈다. 노트북 덮개를 닫거나 배터리로 돌 때는 확인하지 않았다.

### X59. bake LaunchAgent는 15분 간격(`StartInterval 900`)과 `WatchPaths`를 쓴다
- source: `plutil -p $HOME/Library/LaunchAgents/com.bake.vault-graph.plist`

이 컴퓨터에서 `StartCalendarInterval`을 쓰는 plist는 dream 작업뿐이다.
