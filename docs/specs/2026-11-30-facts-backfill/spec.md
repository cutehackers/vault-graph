# 연결된 모든 Vault의 세션 사실을 새벽에 v2로 다시 만들기

<!-- bake: index -->
| ID | title | status | relations | covered by | area | hash | tasks |
|---|---|---|---|---|---|---|---|
| I1 | backfill은 claude를 부르지 않는다 |  | basis D4, D11 | A2, A13 | global | 72129c33 | 6-backfill-extract-loop.md |
| I2 | Vault에는 Vault 명령으로만 쓰고, v2 첨부는 건드리지 않는다 |  | basis D6, X12, X27 | A4 | global | 4d3d0072 | 6-backfill-extract-loop.md |
| I3 | backfill은 `/1` 입력을 보내지 않는다 |  | basis D5 | A3 | 사실 입력 | 897d5771 | 6-backfill-extract-loop.md |
| I4 | backfill은 자기가 띄운 llama-server만 끈다 |  | basis D11 | A8, A13 | llama-server | a6533521 | 2-llama-server-process.md |
| I5 | backfill과 hook 작업기는 동시에 추출하지 않는다 |  | basis D7, X19 | A5 | 사실 추출 | 8727f34f | 7-backfill-run-orchestration.md |
| I6 | 테스트는 실제 LaunchAgents, `launchctl`, llama-server를 건드리지 않는다 |  | basis X44 | A9 | global | b3aba01c | 1-backfill-schedule.md |
| D1 | 명령은 `vg facts backfill run\|on\|off\|status`이고 숨은 `scheduled`가 launchd 진입점이다 | decided | basis X1, X44; depends D9 | A10, A12 | 명령 | c1558627 | 8-backfill-commands.md |
| D2 | 대상은 `vault-map.json`의 모든 Vault에서 첨부가 없거나 v1인 v2 part다 | decided | basis X6, X15, X16, X17, X18, X38, X39 | A1, A12 | global | 02976b50 | 5-backfill-targets.md |
| D3 | Vault는 이름순으로, Vault 안에서는 첨부 없는 part를 먼저, 그다음 v1 part를 경로순으로 돈다 | decided | depends D2, D6 | A1, A12 | 대상 | 013f54a3 | 5-backfill-targets.md |
| D4 | 추출은 작업기와 같은 경로를 쓰고, 추출기는 `facts.json`의 llama-server 설정이다 | decided | basis X5, X8, X10, X52, X57 | A2, A12 | 사실 추출 | 6459ebcd | 4-fact-worker-part-extract.md |
| D5 | `/2`만 보내고, Vault가 `/2`를 `bad_input`으로 거부하면 그 Vault를 이번 실행에서 멈춘다 | decided | basis X11, X34; depends D4, D8 | A3, A12 | 사실 입력 | 2ff54b76 | 6-backfill-extract-loop.md |
| D6 | v1 part는 `--replace-v1`을 붙여 보내고, 그 Vault 도구가 이 옵션을 모르면 v1 part만 건너뛴다 | decided | basis X12, X21, X23, X26; depends D5 | A4, A12, A13 | Vault 명령 | 8da42570 | 6-backfill-extract-loop.md |
| D7 | 실행 내내 facts 작업기 락을 잡고, 잡혀 있으면 5초 간격으로 30분까지 기다린다 | decided | basis X19, X45, X48 | A5, A12 | 사실 추출 | a60a1fb4 | 7-backfill-run-orchestration.md |
| D8 | 다시 해도 결과가 같은 part는 상태 파일에 적고 다음 실행에서 뺀다 | decided | basis X5, X6; depends D2 | A6, A12 | 대상 | ac9be7d2 | 6-backfill-extract-loop.md |
| D9 | 예약은 dream과 같은 launchd LaunchAgent이고, 시간대와 서버 옵션은 `configs/backfill.json`에 둔다 | decided | basis X40, X41, X47, X52; depends D12 | A9, A12 | 예약 | e2e41c96 | 1-backfill-schedule.md |
| D10 | 예약 실행은 시간대 밖에서 시작하면 그냥 끝나고, 마감 16분 전부터는 새 호출을 시작하지 않는다 | decided | basis X9, X12, X58, 2026-11-24-dream-schedule-time:D5, 2026-11-27-concept-dictionary-facts:D15; depends D9 | A7, A12, A13 | 예약 | cff6847a | 7-backfill-run-orchestration.md |
| D11 | llama-server가 응답하지 않으면 backfill이 띄우고, 끝나면 자기가 띄운 서버만 끈다 | decided | basis X52, X53, X55, X56; depends D4, D9, D12 | A8, A12, A13 | llama-server | b4693596 | 7-backfill-run-orchestration.md |
| D12 | 기본 서버 옵션은 `--ctx-size 131072`이다 | decided | basis X52, X57, 2026-11-27-concept-dictionary-facts:D15 | A8, A12, A13 | llama-server | bc3a28fd | 2-llama-server-process.md |
| D13 | 예약 실행이 끝날 때 남은 대상이 없으면 plist를 먼저 지우고 마지막에 자기 작업을 내린다 | decided | basis X40, X44; depends D5, D6, D8, D9 | A9, A12 | 예약 | e629c0a5 | 1-backfill-schedule.md |
| D14 | part마다 한 줄을 바로 내고, 실행마다 기록 한 줄을 남기며, 실패가 있으면 1로 끝난다 | decided | basis X18; depends D1, D8 | A10, A12 | 명령 | d7cb7fcd | 8-backfill-commands.md |
| D15 | 계약 v2 문서에 `--replace-v1` 예외와 `replaced` 결과를 적는다 | decided | basis X26, X27; depends D6 | A11 | 계약 | d7ad40ae | 3-attach-facts-replace-v1.md |
| D16 | 릴리즈 없이 `feat/jh/facts-backfill` branch에 commit만 하고, PR은 사용자가 말할 때 연다 | decided |  | A14 | global | b438ea82 | 9-verify-backfill.md |
| D17 | backfill은 `vg facts on/off`와 상관없이 돈다 | decided | basis X57, 2026-11-27-concept-dictionary-facts:D11; depends D4 | A2, A12 | 명령 | 36f52d8d | 6-backfill-extract-loop.md |
| F1 | 설치된 Vault 도구가 `/2`를 `bad_input`으로 거부한다 |  | basis D5, I3 | A3 |  | 858f1f96 | 6-backfill-extract-loop.md |
| F2 | Vault 도구 도움말에 `--replace-v1`이 없거나 도움말을 읽지 못한다 |  | basis D6 | A4 |  | 06d4f3f7 | 6-backfill-extract-loop.md |
| F3 | 첨부를 찾은 뒤 보내기 전에 첨부가 생기거나 바뀌었다 |  | basis D6, I2 | A4 |  | f8be2c3a | 6-backfill-extract-loop.md |
| F4 | llama-server가 `server_ready_s` 안에 200을 내지 않거나 바이너리, 모델 파일이 없다 |  | basis D11, I1 | A8 |  | a40abc2c | 2-llama-server-process.md |
| F5 | 실행 중 llama-server가 멈추거나 응답하지 않는다 |  | basis D11, I1, I4 | A8 |  | 1a06ea6e | 7-backfill-run-orchestration.md |
| F6 | 마감 16분 전이 되었는데 part가 반쯤 추출되었다 |  | basis D10 | A7 |  | d99b3a63 | 7-backfill-run-orchestration.md |
| F7 | Mac이 02:00에 잠들어 있다가 시간대 밖에 깨어난다 |  | basis D10 | A7 |  | bf8aa4e4 | 7-backfill-run-orchestration.md |
| F8 | facts 작업기 락이 30분 넘게 잡혀 있다 |  | basis D7 | A5 |  | 0acd148f | 7-backfill-run-orchestration.md |
| F9 | part에서 사실이 하나도 나오지 않거나, part를 읽을 수 없거나, Vault가 `/2`를 다른 이유로 거부한다 |  | basis D8, D5 | A3, A6 |  | 45e80a73 | 6-backfill-extract-loop.md |
| F10 | `vault-map.json`의 Vault root가 없거나 `raw/sessions/`가 없다 |  | basis D2 | A1 |  | e7170cf0 | 5-backfill-targets.md |
| F11 | 예약 설치가 실패하거나 macOS가 아니다 |  | basis D9 | A9 |  | 8b8eba2d | 1-backfill-schedule.md |
| F12 | 다 끝난 예약 실행이 자기 작업을 내린다 |  | basis D13 | A9 |  | e8961a89 | 1-backfill-schedule.md |
| F13 | 시작할 때 이미 다른 모델의 llama-server가 응답한다 |  | basis D11, D4 | A8 |  | 5ec08f97 | 2-llama-server-process.md |
| R1 | vault-builder의 실제 `--replace-v1` 모양이 계획과 다를 수 있다 |  | basis D6, D15 |  |  | b1c79476 |  |
| R2 | 128k 문맥의 27B 모델과 임베딩 모델이 36 GiB 메모리에 같이 들지 않을 수 있다 |  | basis D12, X57 |  |  | 2a501d96 |  |
| R3 | 4~5일 밤 안에 끝나지 않을 수 있다 |  | basis D9, D10, X38 |  |  | 55bd308f |  |
| R4 | 덮개를 닫거나 배터리로 돌 때 새벽 작업이 돌지 않을 수 있다 |  | basis D10, X58 |  |  | a1b86ede |  |
| R5 | launchd가 bootout할 때 돌고 있는 작업을 어떻게 끝내는지 확인하지 않았다 |  | basis D13 |  |  | 130394a2 |  |
| R6 | sgp-981-app 말고는 개념 사전이 얇아 개념 태그가 대부분 새 말로 영영 남는다 |  | basis D2, D4, 2026-11-27-concept-dictionary-facts:D7 |  |  | 03f2e01f |  |
| R7 | 01:00 dream이 02:00을 넘겨 돌면 같은 시간에 claude 판단과 로컬 추출이 겹친다 |  | basis D9, X42, X45, X46 |  |  | 280be60e |  |
| A1 | 대상은 첨부 없는 part와 v1 part이고 정해진 순서로 나온다 |  | covers D2, D3, F10 |  |  | 20ec3434 | 5-backfill-targets.md |
| A2 | 추출은 llama-server 설정으로 작업기 캐시를 쓰고 claude를 부르지 않는다 |  | covers D4, D17, I1 |  |  | f6b0e272 | 6-backfill-extract-loop.md |
| A3 | `/2` 거부에도 `/1`을 보내지 않고 그 Vault만 멈춘다 |  | covers D5, I3, F1, F9 |  |  | 4ec60bf7 | 6-backfill-extract-loop.md |
| A4 | v1 part만 `--replace-v1`로 나가고, 옵션을 모르는 Vault는 v1 part만 건너뛴다 |  | covers D6, I2, F2, F3 |  |  | 84d79b67 | 6-backfill-extract-loop.md |
| A5 | 작업기 락을 잡고 실행하고, 잡혀 있으면 기다린 뒤 `locked`로 끝난다 |  | covers D7, I5, F8 |  |  | 36fffcf5 | 7-backfill-run-orchestration.md |
| A6 | 상태 파일에 적힌 part는 sha가 같으면 빠지고 바뀌거나 `--retry-skipped`면 다시 돈다 |  | covers D8, F9 |  |  | a0dd5a4c | 6-backfill-extract-loop.md |
| A7 | 예약 실행은 시간대 밖이면 아무것도 하지 않고, 마감 16분 전부터 새 호출을 하지 않는다 |  | covers D10, F6, F7 |  |  | 5728a951 | 7-backfill-run-orchestration.md |
| A8 | 서버가 없으면 띄우고 끝나면 자기가 띄운 것만 끈다 |  | covers D11, D12, I4, F4, F5, F13 |  |  | aab29a79 | 7-backfill-run-orchestration.md |
| A9 | 예약을 설치·제거하고, 다 끝나면 plist를 지운 뒤 bootout한다 |  | covers D9, D13, I6, F11, F12 |  |  | 1fbb1a8e | 1-backfill-schedule.md |
| A10 | 명령은 part마다 한 줄, 요약, 실행 기록을 내고 `--dry-run`은 아무것도 바꾸지 않는다 |  | covers D1, D14 |  |  | 6a1a4c41 | 8-backfill-commands.md |
| A11 | 계약 v2 문서가 `--replace-v1` 예외를 설명한다 |  | covers D15 |  |  | e70d2450 | 3-attach-facts-replace-v1.md |
| A12 | 저장소 전체 검증이 통과한다 |  | covers D1, D2, D3, D4, D5, D6, D7, D8, D9, D10, D11, D12, D13, D14, D17 |  |  | 47a61639 | 9-verify-backfill.md |
| A13 | 실제 Vault 하나에서 서버를 꺼 둔 채 짧은 시간대로 한 번 돈다 |  | covers D6, D10, D11, D12, I1, I4 |  |  | 81b50be2 | 9-verify-backfill.md |
| A14 | 릴리즈, PR, 새 branch가 없고 AGENTS.md가 그대로다 |  | covers D16 |  |  | b7f7b38f | 9-verify-backfill.md |
| X1 | `vg facts`에는 `on`, `off`, `status`, `worker`만 있고 일괄 재추출 명령은 없다 |  |  |  |  | 16ec81cb |  |
| X2 | 사실 job은 capture hook이 `written` 캡처 하나마다 하나 만든다 |  |  |  |  | 65f86bec |  |
| X3 | job 파일은 `<graph-home>/facts/queue/<나노초>-<랜덤>.json`이고 `vault`, `vault_root`, `part`만 담는다 |  |  |  |  | 017bc45d |  |
| X4 | worker는 큐를 생성순으로 비우고, 도중에 들어온 job도 집어 간다 |  |  |  |  | cb281b0f |  |
| X5 | job 흐름은 part 읽기, 추출기 고르기, 캐시와 추출, 새 말 세기, `attach-facts` 순이고 사실이 없으면 첨부를 쓰지 않는다 |  |  |  |  | fcb807b0 |  |
| X6 | worker는 `vault-session/v2`이고 `session_id`가 있는 part만 받는다 |  |  |  |  | a37eac85 |  |
| X8 | `auto`는 job마다 llama-server `/health`를 보고 200이 아니면 claude를 쓴다 |  |  |  |  | 10465067 |  |
| X9 | llama-server가 도중에 멈추면 `auto`는 남은 job을 claude로 돌리고, 고정 `llama-server`는 남은 job을 30분 뒤 재시도로 남긴다 |  |  |  |  | d1bcd33e |  |
| X10 | 캐시는 교환마다 (추출기, 모델, 판 3, 교환 sha256, 후보 sha256)로 저장하고, 실패한 job도 앞선 호출 결과를 남긴다 |  |  |  |  | 669be9ad |  |
| X11 | worker는 `/2`를 먼저 보내고, Vault가 `bad_input` 등으로 거절하면 `/1`로 다시 보낸다 |  |  |  |  | 8d92c984 |  |
| X12 | `run_attach_facts`는 Vault의 `tools/wiki/cli.py sessions attach-facts`를 60초 제한으로 부르고 교체 인자가 없다 |  |  |  |  | 414efbe2 |  |
| X14 | worker는 추출 전에 `.facts.md`가 있는지 보지 않고, 끝까지 추출한 뒤 `exists`를 성공으로 받는다 |  |  |  |  | 266b0a4f |  |
| X15 | part는 `raw/sessions/` 아래 `.md`이고, 첨부는 `<part에서 .md를 뺀 이름>.facts.md`다 |  |  |  |  | 440e2218 |  |
| X16 | 첨부 판은 frontmatter `schema`로 구분하고, part마다 첨부 판을 묻는 함수는 없다 |  |  |  |  | 3e48e246 |  |
| X17 | Vault 목록은 Graph Home `configs/vaults.yaml`과 `vault-map.json` 두 곳에 있고 명령마다 쓰는 곳이 다르다 |  |  |  |  | e2c061a9 |  |
| X18 | 모든 Vault를 도는 기존 명령은 `vg session migrate`다 |  |  |  |  | 18271809 |  |
| X19 | worker는 `logs/facts-worker.lock` 비차단 flock으로 하나만 돌고, 이어 하기는 남은 job 파일과 캐시로 된다 |  |  |  |  | 15f3a76b |  |
| X40 | vault-graph에는 시각으로 도는 작업이 dream LaunchAgent 하나뿐이다 |  |  |  |  | 9cde8415 |  |
| X41 | `configs/dream.json`의 `run_at`이 실행 시각이고 기본값은 01:00이다 |  |  |  |  | 8e1b15a1 |  |
| X42 | 이 컴퓨터에서 dream은 켜져 있고 01:00에 돈다 |  |  |  |  | 9cb4c8ce |  |
| X44 | `vg dream on\|off\|at HH:MM`이 작업을 설치·제거·재설치한다 |  |  |  |  | f0cfaad7 |  |
| X45 | 예약 dream은 프로젝트를 하나씩 돌고 worker 락을 프로젝트마다 최대 30분 기다린다 |  |  |  |  | c5b27ee6 |  |
| X46 | 마지막 예약 dream은 2026-11-30 01:03 KST에 돌았고 모든 프로젝트를 건너뛰었다 |  |  |  |  | 810f722b |  |
| X47 | plist는 설치한 Python과 PATH, HOME 등 환경을 복사해 둔다 |  |  |  |  | 6a48e0ab |  |
| X48 | `start_fact_worker`는 hook이 부르는 분리 프로세스 시작기이고 스케줄러가 아니다 |  |  |  |  | a72c6f2a |  |
| X49 | dream worker도 hook에서 같은 방식으로 뜨고 예약 실행과 락을 같이 쓴다 |  |  |  |  | bc0fd70a |  |
| X51 | 저장소에 cron, `caffeinate`, `pmset` 코드는 없다 |  |  |  |  | f4b1cee7 |  |
| X52 | llama-server 기본 주소는 `http://127.0.0.1:8080`, 기본 모델은 `$HOME/llm/models/Qwen3.5-27B-Q4_K_M.gguf`다 |  |  |  |  | 44cac971 |  |
| X53 | llama-server는 `GET <endpoint>/health`가 200일 때만 응답하는 것으로 본다 |  |  |  |  | 340fbb3e |  |
| X54 | `auto`는 llama-server가 응답할 때만 고르고, concept pilot은 claude로 넘어가지 않고 멈춘다 |  |  |  |  | b477443d |  |
| X55 | llama-server를 띄우는 코드도, launchd 작업도 없다 |  |  |  |  | 8c457b87 |  |
| X56 | 2026-11-30 16:30 KST에 llama-server는 돌고 있지 않았다 |  |  |  |  | 8b6d0654 |  |
| X57 | 사실 추출은 꺼져 있고 추출기는 `claude`다. 메모리는 36 GiB다 |  |  |  |  | 5ac6cd96 |  |
| X58 | 시스템 절전은 0이고 예약된 깨우기는 없다 |  |  |  |  | ecfe340f |  |
| X59 | bake LaunchAgent는 15분 간격(`StartInterval 900`)과 `WatchPaths`를 쓴다 |  |  |  |  | 0b9d340a |  |
| X20 | vault-builder origin/main은 v5.1.0 뒤로 commit 9개가 있고, 그 안에 attach-facts v2가 있다 |  |  |  |  | 1360826a |  |
| X21 | `sessions attach-facts`는 `--session`, `--facts`, `--json`만 받는다 |  |  |  |  | 0ee393cb |  |
| X23 | 첨부가 이미 있으면 attach-facts는 입력을 읽기 전에 `exists`로 끝나고 파일을 바꾸지 않는다 |  |  |  |  | e3d824e8 |  |
| X24 | 쓰기도 덮어쓰지 않는 하드 링크 방식이다 |  |  |  |  | db331762 |  |
| X26 | 종료 코드는 `written`·`exists` 0, `rejected` 1, 사용법 오류 2다 |  |  |  |  | c5801382 |  |
| X27 | 계약 v1과 v2는 첨부를 한 번 쓰면 바꾸지 않는 파일로 정한다 |  |  |  |  | 6f91155e |  |
| X29 | 색인은 v1 첨부와 v2 첨부를 둘 다 읽는다 |  |  |  |  | 82c86aa5 |  |
| X30 | `sessions git-check`는 커밋된 `.facts.md`가 처음 blob과 달라지면 실패한다 |  |  |  |  | fd722bba |  |
| X33 | 연결된 Vault는 6개다 |  |  |  |  | f126b339 |  |
| X34 | 여섯 Vault 모두 vault-builder 5.1.0이 설치돼 있고 v2 입력을 받지 못한다 |  |  |  |  | bc0cbff6 |  |
| X36 | 확인한 다섯 Vault 폴더는 Git 저장소가 아니다 |  |  |  |  | 928989b8 |  |
| X37 | personal Vault에는 `raw/sessions/`가 없다 |  |  |  |  | e9b7c354 |  |
| X38 | 다섯 Vault에 v2 part 315개가 있고, 95개는 v1 첨부가 있고 220개는 첨부가 없다 |  |  |  |  | 8526616b |  |
| X39 | 다섯 Vault에 `vault-session/v1` 세션 파일이 89개 있고 attach-facts는 이를 거부한다 |  |  |  |  | 7d47703b |  |
<!-- bake: index end -->

## 1. Problem

연결된 다섯 Vault에 `vault-session/v2` part가 315개 있다. 그중 95개는 v1 사실 첨부를 갖고 220개는 첨부가 없다. v2 첨부는 하나도 없다(research X38). personal Vault에는 `raw/sessions/`가 없다(research X37). v1 첨부에는 종류, 개념, 앵커가 없어서 색인은 이를 칸 없는 사실로 읽는다(research X29).

지금 이 part들을 v2로 채울 길이 없다.

- `vg facts`에는 일괄 재추출 명령이 없다(research X1). 사실 job은 capture hook이 캡처 하나마다 만들고, 추출이 꺼져 있던 동안 캡처한 part는 큐에 들어가지 않았다(research X2).
- `attach-facts`는 첨부가 이미 있으면 입력을 읽기 전에 `exists`로 끝난다. 교체 인자도 없다(research X21, X23, X24). 계약 v1과 v2도 첨부를 한 번 쓰면 바꾸지 않는 파일로 정한다(research X27). 그래서 v1 첨부를 v2로 바꿀 수 없다.
- 설치된 Vault 도구는 모두 vault-builder 5.1.0이라 `/2` 입력을 거부한다(research X34). 작업기는 거부를 받으면 `/1`로 다시 보내므로(research X11), 지금 job을 넣으면 첨부 없는 part에 v1 첨부가 영영 남는다.
- 작업기의 `auto`는 llama-server가 없으면 claude로 넘어간다(research X8, X9). llama-server를 띄우는 코드는 없고(research X55), 지금 꺼져 있다(research X56).
- 시각으로 도는 작업은 01:00 dream 하나뿐이고, 시간대 안에서만 돌며 다음 밤에 잇는 장치는 없다(research X40, X51).

시범은 20 part에 91분이었다(brief). 315 part면 약 24시간이다. 근거 줄은 `research/`에 있다.

## 2. Intent

사용자는 2026-11-30에 "3b 먼저, 릴리즈 1번"을 골랐다. backfill을 먼저 만들고 두 저장소를 한 번씩만 릴리즈한다. 설치 뒤 backfill이 추출이 꺼져 있던 동안의 part를 채운다(TODO 후속3). 사용자가 정한 것:

- "v2로 다시 만듦": v1 첨부가 있는 part도 v2로 다시 추출한다.
- "모든 vault를 하는데 일단 새벽시간에 작업하도록 한다.": 연결된 모든 Vault를 llama-server로 새벽에 처리한다.
- "v1만 교체 허용": vault-builder `attach-facts`가 기존 첨부가 v1이고 입력이 `/2`일 때만 바꾸는 옵션을 받는다. vault-builder 변경은 다른 session에서 한다.
- "매일 밤 시간대 예약": 02:00에 시작해 07:00 전에 멈추고, 다음 밤에 잇고, 다 끝나면 예약을 스스로 지운다.
- "backfill이 켜고 끔": llama-server를 backfill이 켜고 끄며, claude로 넘어가지 않는다. claude는 로그인 할당량을 쓴다(TODO 결정필요2).

[가정] backfill은 `vg facts on/off`와 상관없이 돈다. 시범(`vg concepts pilot`)도 그렇게 돌았다.

[가정] 사실이 하나도 안 나온 part는 기록해서 밤마다 다시 추출하지 않는다.

릴리즈는 이 변경에 들지 않는다. PR은 사용자가 말할 때만 연다.

## 3. Non-goals

- vault-builder `--replace-v1` 구현, 두 저장소 릴리즈, 설치된 Vault 갱신(후속5).
- v1 세션 파일 89개(후속8)와 v2 첨부 다시 만들기.
- hook 작업기의 동작 바꾸기(`auto`, `/1` 재전송은 그대로).
- llama-server 상시 실행, 모델 내려받기, 절전 설정 바꾸기.
- AGENTS.md 고치기.

## 4. Design

한 번의 실행은 다섯 단계다.

1. 시작 검사: 시간대(D10), facts 작업기 락(D7).
2. 대상 찾기: 첨부가 없거나 v1인 v2 part, 상태 파일에 적힌 part는 뺀다(D2, D3, D8).
3. 서버 준비: 대상이 있을 때만 llama-server를 확인하고 없으면 띄운다(D11, D12).
4. part마다 작업기와 같은 경로로 추출하고(D4), `/2`로, v1 part는 `--replace-v1`을 붙여 보낸다(D5, D6). 마감이 가까우면 멈춘다(D10).
5. 정리: 띄운 서버를 끄고, 기록을 남기고, 다 끝났으면 예약을 지운다(D13, D14).

명령은 `vg facts backfill run|on|off|status`와 숨은 `scheduled`다(D1, D9).

바꾸거나 새로 만드는 곳:

- 새 어댑터(`interface/composition/adapters/`): `fact_backfill.py`(대상, 실행 루프, 상태 파일, 진입점 `run_fact_backfill(graph_home, settings, *, vault, dry_run, deadline, attach, server) -> BackfillRun`), `llama_server_process.py`(확인, 띄우기, 끄기), `fact_backfill_schedule.py`(`LaunchdBackfillSchedule`, dream의 plist·`launchctl` 코드를 같이 쓴다).
- 새 설정 `operation/scope/backfill_settings.py`: `configs/backfill.json`.
- `fact_worker.py`: part 하나를 추출하는 함수를 꺼내고 묶음 호출 전에 멈출지 묻는 인자를 받는다. 작업기 동작은 그대로다.
- `vault_attach_facts_cli.py`: `replace_v1` 인자, `replaced` 결과, `--replace-v1` 지원 확인 함수.
- `interface/cli/facts_commands.py`, `docs/contracts/vault-session-facts-v2.md`(D15).

Graph Home에 새로 생기는 파일은 `facts/backfill-state.json`, `logs/facts-backfill-runs.jsonl`, `logs/facts-backfill.log`, `logs/llama-server.log`와 설정 파일이다.

### I1. backfill은 claude를 부르지 않는다
- by: 사람 (2026-11-30 "backfill이 켜고 끔", "Never fall back to claude")
- area: global
- basis: D4, D11

추출기는 언제나 `llama-server`다. 서버가 없거나 도중에 멈추면 실행을 멈추고, 다른 추출기로 넘어가지 않는다.

### I2. Vault에는 Vault 명령으로만 쓰고, v2 첨부는 건드리지 않는다
- by: 사람 (2026-11-30 "v1만 교체 허용"), 가정 (AGENTS.md 규칙, research X12)
- area: global
- basis: D6, X12, X27

backfill은 Vault 파일을 직접 쓰거나 지우지 않는다. `.facts.md`를 바꾸는 길은 `sessions attach-facts` 하나다. `--replace-v1`은 옆 첨부가 v1인 part에만 붙인다. v2 첨부가 있는 part는 대상에서 빠진다.

### I3. backfill은 `/1` 입력을 보내지 않는다
- by: 사람 (2026-11-30 "v2로 다시 만듦")
- area: 사실 입력
- basis: D5

v1 첨부는 한 번 쓰면 다시 v2로 바꿀 수 없다. `/2`가 거부되면 그 part를 남겨 두고 다음 기회를 기다린다.

### I4. backfill은 자기가 띄운 llama-server만 끈다
- by: 사람 (2026-11-30 "stops only the server it started")
- area: llama-server
- basis: D11

시작할 때 이미 응답하던 서버는 끄지 않는다. 끌 때는 자기가 띄운 프로세스 id에만 신호를 보낸다.

### I5. backfill과 hook 작업기는 동시에 추출하지 않는다
- by: 가정 (brief 가정3)
- area: 사실 추출
- basis: D7, X19

backfill은 실행 내내 `logs/facts-worker.lock`을 잡는다. 같은 캐시와 새 말 목록을 두 프로세스가 같이 쓰지 않는다.

### I6. 테스트는 실제 LaunchAgents, `launchctl`, llama-server를 건드리지 않는다
- by: 가정 (dream 예약 spec과 같은 규칙, research X44)
- area: global
- basis: X44

예약, 서버 프로세스, 시계, Vault 명령은 모두 바꿔 끼울 수 있게 만든다.

## 5. Decisions

D2, D6, D9, D11, D16은 2026-11-30 사용자 답에서 나와 `decided`다. 나머지는 그 답을 풀어 쓴 가정이다.

### D1. 명령은 `vg facts backfill run|on|off|status`이고 숨은 `scheduled`가 launchd 진입점이다
- by: 가정 (dream 명령과 같은 모양, research X44)
- status: decided
- area: 명령
- basis: X1, X44
- depends: D9

`run`은 지금 바로 한 번 돌고 시간대를 보지 않는다. `--vault NAME`, `--dry-run`, `--retry-skipped`를 받는다. `on [--at HH:MM] [--until HH:MM]`은 시간대를 `backfill.json`에 저장하고 예약을 설치한다. `off`는 예약을 지운다. `status`는 예약 상태, 시간대, Vault별 남은 part 수, 상태 파일에 적힌 수, 마지막 실행을 보인다. `scheduled`는 시간대 검사와 예약 지우기만 `run`과 다르다.

### D2. 대상은 `vault-map.json`의 모든 Vault에서 첨부가 없거나 v1인 v2 part다
- by: 사람 (2026-11-30 "모든 vault를 하는데", "v2로 다시 만듦")
- status: decided
- area: global
- basis: X6, X15, X16, X17, X18, X38, X39

Vault 목록은 `vg session migrate`처럼 `vault-map.json`을 쓴다. 카탈로그는 root 하나가 없으면 전체가 실패하기 때문이다(X17). Vault마다 `raw/sessions/` 아래 `.md` 중 `.facts.md`가 아닌 파일을 재귀로 보고, frontmatter가 `schema: vault-session/v2`이고 `session_id`가 있는 part만 받는다. 옆 `<이름>.facts.md`가 없으면 `none`, `schema: vault-session-facts/v1`이면 `v1`, `v2`면 대상이 아니다. 다른 schema이거나 읽을 수 없는 첨부는 건너뛰고 한 줄로 알린다. v1 세션 파일은 대상이 아니다(X39).

### D3. Vault는 이름순으로, Vault 안에서는 첨부 없는 part를 먼저, 그다음 v1 part를 경로순으로 돈다
- by: 가정 (첨부 없는 part는 교체 옵션 없이도 채울 수 있다)
- status: decided
- area: 대상
- depends: D2, D6

첨부 없는 part는 사실이 하나도 없으므로 먼저 채우는 쪽이 얻는 것이 크고, `--replace-v1`이 없어도 된다. 체크포인트는 두지 않는다. 끝난 part는 v2 첨부가 생겨 다음 대상 찾기에서 빠진다.

### D4. 추출은 작업기와 같은 경로를 쓰고, 추출기는 `facts.json`의 llama-server 설정이다
- by: 사람 (2026-11-30 "with the model from facts.json"), 가정 (brief 가정3)
- status: decided
- area: 사실 추출
- basis: X5, X8, X10, X52, X57

part 하나는 작업기의 part 읽기, 개념 후보, 캐시, 24,000자 묶음 추출을 그대로 지난다. 그래서 캐시가 작업기와 같고, 중간에 멈춘 part는 다음 밤에 남은 교환만 추출한다(X10). 추출기 설정은 `facts.json`의 추출기가 `llama-server`나 `auto`면 그 `endpoint`와 `model`이고, `claude`면 기본 llama-server 설정(`http://127.0.0.1:8080`, Qwen3.5-27B)이다. 지금 이 컴퓨터의 `facts.json`은 `claude`라서 기본값을 쓴다(X57). `auto` 선택은 하지 않는다. 첨부의 `extractor`는 `llama-server`, `model`은 이 설정의 모델 경로다.

### D5. `/2`만 보내고, Vault가 `/2`를 `bad_input`으로 거부하면 그 Vault를 이번 실행에서 멈춘다
- by: 사람 (2026-11-30 "v2로 다시 만듦"), 가정 (작업기의 `/1` 재전송을 backfill에서는 쓰지 않는다)
- status: decided
- area: 사실 입력
- basis: X11, X34
- depends: D4, D8

작업기는 `/2` 거부를 `/1`로 다시 보내지만(X11), backfill이 그렇게 하면 첨부 없는 part에 바꿀 수 없는 v1 첨부가 생긴다. 그래서 `bad_input` 거부를 받으면 그 part를 남기고 그 Vault의 남은 part를 이번 실행에서 건너뛴다. 이 Vault는 `blocked: input/2`로 보고한다. 추출 결과는 캐시에 남아 다음 실행에서 다시 추출하지 않는다. 지금 설치된 5.1.0은 모두 이 경우다(X34). `bad_concept` 같은 다른 `/2` 거부는 그 part만 상태 파일에 `rejected`로 적는다(D8).

### D6. v1 part는 `--replace-v1`을 붙여 보내고, 그 Vault 도구가 이 옵션을 모르면 v1 part만 건너뛴다
- by: 사람 (2026-11-30 "v1만 교체 허용"), 가정 (brief 가정1, 가정2)
- status: decided
- area: Vault 명령
- basis: X12, X21, X23, X26
- depends: D5

`run_attach_facts(..., replace_v1=False)`는 `replace_v1`이 참일 때만 `--replace-v1`을 붙인다. 결과에 `replaced`(종료 0)를 더한다. 계획된 vault-builder 모양: 첨부가 v1이면 `replaced`, v2면 `exists`, 없으면 `written`, `/1` 입력과 함께면 `rejected`(`bad_input`). backfill은 Vault의 첫 v1 part 전에 `cli.py sessions attach-facts --help`를 한 번 돌려 `--replace-v1`이 있는지 본다. 없으면 그 Vault의 v1 part를 이번 실행에서 건너뛰고 `blocked: replace-v1`로 보고한다. 모르는 옵션은 사용법 오류(종료 2)라 `writer_missing`으로 읽혀(X12) 도구가 없는 Vault와 구별되지 않고, 추출 전에 확인하면 추출 시간도 아낀다. 첨부 없는 part에는 옵션을 붙이지 않는다.

### D7. 실행 내내 facts 작업기 락을 잡고, 잡혀 있으면 5초 간격으로 30분까지 기다린다
- by: 가정 (brief 가정3, dream 예약 실행과 같은 대기)
- status: decided
- area: 사실 추출
- basis: X19, X45, X48

backfill은 시작할 때 `logs/facts-worker.lock`을 비차단으로 잡아 보고, 실패하면 5초마다 다시 해 30분까지 기다린다. 못 잡으면 `locked`로 기록하고 아무것도 하지 않고 끝낸다. 예약 실행이면 다음 밤에 다시 돈다. 락을 잡은 동안 hook은 작업기를 띄우지 않고 job은 큐에 남는다(X48). 그 job은 다음 캡처 때 작업기가 처리한다. 대기 시간도 시간대에 들어가므로 마감 검사는 락을 잡은 뒤 다시 한다.

### D8. 다시 해도 결과가 같은 part는 상태 파일에 적고 다음 실행에서 뺀다
- by: 가정 (brief 가정4)
- status: decided
- area: 대상
- basis: X5, X6
- depends: D2

`<graph-home>/facts/backfill-state.json`에 Vault root별로 part 상대 경로, 결과(`no_facts`, `unreadable`, `rejected`와 Vault 이유), part의 `source_sha256`, 시각을 적는다. 대상 찾기는 경로와 sha가 같은 part를 뺀다. part 파일이 바뀌어 sha가 다르면 다시 대상이 된다. 사실이 없으면 첨부가 생기지 않아(X5) 이 기록이 없으면 그 part는 밤마다 다시 추출된다. 서버 실패, 시간 초과, 마감 같은 일시적 실패는 적지 않는다. 적힌 part를 다시 돌리려면 `run --retry-skipped`를 쓴다. 파일이 깨졌으면 빈 기록으로 보고 경고 한 줄을 낸 뒤 새로 쓴다.

### D9. 예약은 dream과 같은 launchd LaunchAgent이고, 시간대와 서버 옵션은 `configs/backfill.json`에 둔다
- by: 사람 (2026-11-30 "매일 밤 시간대 예약"), 가정 (설정 파일을 따로 둔다)
- status: decided
- area: 예약
- basis: X40, X41, X47, X52
- depends: D12

`LaunchdBackfillSchedule`은 `$HOME/Library/LaunchAgents/io.vault-graph.facts-backfill.<해시 8자>.plist`를 쓰고, `vg facts backfill scheduled --graph-home <home>`을 `StartCalendarInterval {Hour, Minute}`, `ProcessType: Background`로 돌린다. Python과 환경은 dream처럼 설치 순간 것을 적는다(X47). 출력은 `logs/facts-backfill.log`다. `backfill.json` 키는 `version`, `start`(기본 "02:00"), `stop`(기본 "07:00"), `server_binary`(기본 `/opt/homebrew/bin/llama-server`), `server_args`(D12), `server_ready_s`(기본 600)다. `facts.json`에 키를 더하면 옛 설치본이 그 파일을 깨진 것으로 읽고 추출을 끈다. `start`와 `stop`은 현지 시각 "HH:MM"이고 `stop`이 `start`보다 이르면 다음 날로 본다. 같으면 거부한다.

### D10. 예약 실행은 시간대 밖에서 시작하면 그냥 끝나고, 마감 16분 전부터는 새 호출을 시작하지 않는다
- by: 사람 (2026-11-30 "start 02:00, stop before 07:00", spec gate "06:44부터 멈춤")
- status: decided
- area: 예약
- basis: X9, X12, X58, 2026-11-24-dream-schedule-time:D5, 2026-11-27-concept-dictionary-facts:D15
- depends: D9

Mac이 잠든 동안 지난 시각은 깨어난 뒤 한 번 돈다(2026-11-24-dream-schedule-time:D5). 그래서 `scheduled`는 시작 시각이 `[start, stop)` 밖이면 `outside_window`를 기록하고 끝낸다. 마감은 실행 시작 때 정한 `stop` 시각이다. part를 시작하기 전과 추출 묶음 호출 전마다 지금이 `마감 - 16분` 이후인지 본다. 그렇다면 새 호출을 하지 않고 정리로 간다. llama 호출 제한이 900초이고 `attach-facts`가 60초라서(X9, X12) 진행 중인 호출이 끝나도 마감 전에 서버를 끌 수 있다. 끝난 묶음은 캐시에 남는다(2026-11-27-concept-dictionary-facts:D15). `run`은 마감이 없다.

### D11. llama-server가 응답하지 않으면 backfill이 띄우고, 끝나면 자기가 띄운 서버만 끈다
- by: 사람 (2026-11-30 "backfill이 켜고 끔")
- status: decided
- area: llama-server
- basis: X52, X53, X55, X56
- depends: D4, D9, D12

추출할 part가 하나라도 있을 때만 `GET <endpoint>/health`를 본다. 200이면 그 서버를 쓰고 끄지 않는다. 아니면 `server_binary -m <model> --host <host> --port <port> <server_args>`를 새 세션으로 띄운다. host와 port는 `endpoint`에서 읽고, 출력은 `logs/llama-server.log`에 덧붙인다. `server_ready_s` 안에서 5초마다 `/health`를 보며 적재 중의 503도 기다린다(X53). 프로세스가 먼저 끝나거나 시간이 넘으면 띄운 프로세스를 끄고 `server_not_ready`로 끝낸다. 실행 중 호출이 실패하고 `/health`도 200이 아니면 남은 part를 두고 `server_lost`로 끝낸다. 끌 때는 띄운 프로세스에 SIGTERM을 보내고 30초 뒤에도 살아 있으면 SIGKILL을 보낸다. 실행이 예외로 끝나도 끈다.

### D12. 기본 서버 옵션은 `--ctx-size 131072`이다
- by: 사람 (2026-11-30 spec gate "128k")
- status: decided
- area: llama-server
- basis: X52, X57, 2026-11-27-concept-dictionary-facts:D15

`server_args` 기본값은 `["--ctx-size", "131072"]`이다. 시범에서 33만 토큰 part가 128k 문맥을 넘어 거절됐다는 기록이 있으니(2026-11-27-concept-dictionary-facts:D15) 그 서버는 128k로 떠 있었다. 묶음은 24,000자라서 한국어로도 문맥 안에 든다. 사용자는 `backfill.json`에서 옵션을 바꿀 수 있다. 모델 경로와 host, port는 backfill이 붙이므로 `server_args`에 넣지 않는다.

### D13. 예약 실행이 끝날 때 남은 대상이 없으면 plist를 먼저 지우고 마지막에 자기 작업을 내린다
- by: 사람 (2026-11-30 "remove the schedule itself when everything is done", spec gate "예약 지움")
- status: decided
- area: 예약
- basis: X40, X44
- depends: D5, D6, D8, D9

정리 단계에서 대상 찾기를 다시 해 남은 part를 센다. 상태 파일에 적힌 part와 Vault 도구 때문에 막힌 part(`blocked: input/2`, `blocked: replace-v1`)는 세지 않는다. 남은 것이 0이면 실행 기록에 `done`과 막힌 part 수를 적고, plist를 지운 뒤 `launchctl bootout`을 마지막으로 부른다. bootout은 돌고 있는 작업의 프로세스도 끝내므로, 지금 dream의 `remove()`처럼 bootout을 먼저 하면 plist가 남는다. 막힌 part는 `status`가 보이고, 사람은 Vault 도구를 갱신한 뒤 `on`을 다시 한다.

### D14. part마다 한 줄을 바로 내고, 실행마다 기록 한 줄을 남기며, 실패가 있으면 1로 끝난다
- by: 가정 (`vg session migrate`와 같은 출력)
- status: decided
- area: 명령
- basis: X18
- depends: D1, D8

한 줄은 `<vault> <part 상대 경로> <none|v1> <written|replaced|exists|no_facts|rejected|skipped|failed> [이유]`다. Vault마다 요약 한 줄, 끝에 전체 요약과 멈춘 이유(`done`, `deadline`, `server_not_ready`, `server_lost`, `locked`, `outside_window`)를 낸다. `logs/facts-backfill-runs.jsonl`에 시작·끝 시각, 멈춘 이유, 결과별 수, 남은 수, 막힌 Vault를 한 줄로 적는다. `--dry-run`은 대상과 수만 낸다. `failed`나 서버 문제가 있으면 종료 1이고, `deadline`, `locked`, `outside_window`는 0이다.

### D15. 계약 v2 문서에 `--replace-v1` 예외와 `replaced` 결과를 적는다
- by: 가정 (brief 가정1)
- status: decided
- area: 계약
- basis: X26, X27
- depends: D6

`docs/contracts/vault-session-facts-v2.md`에 첨부는 한 번 쓰면 바꾸지 않는다는 규칙의 예외 하나를 더한다. `--replace-v1`과 `/2` 입력이 함께 오고 기존 첨부가 v1일 때만 Vault가 첨부를 바꾸고 `replaced`(종료 0)를 낸다. v2 첨부는 여전히 `exists`이고, `/1` 입력과 함께 오면 `rejected`(`bad_input`)다. v1 계약 문서는 바꾸지 않는다. vault-builder 쪽 계약 문서는 그 저장소 session이 맡는다.

### D16. 릴리즈 없이 `feat/jh/facts-backfill` branch에 commit만 하고, PR은 사용자가 말할 때 연다
- by: 사람 (2026-11-30 "3b 먼저, 릴리즈 1번", brief "PR opens only when the user says")
- status: decided
- area: global

버전 태그, 배포, 새 branch는 만들지 않는다. AGENTS.md는 고치지 않는다. 두 저장소 릴리즈는 이 변경과 vault-builder `--replace-v1`이 모두 끝난 뒤 따로 정한다.

### D17. backfill은 `vg facts on/off`와 상관없이 돈다
- by: 가정 (brief 가정6)
- status: decided
- area: 명령
- basis: X57, 2026-11-27-concept-dictionary-facts:D11
- depends: D4

`facts.json`에서 읽는 것은 llama-server의 `endpoint`와 `model`뿐이고 `enabled`는 보지 않는다. 지금 추출은 꺼져 있고(X57), 사용자는 릴리즈를 설치한 뒤 `vg facts on`을 켤 계획이다. `vg concepts pilot`도 같은 방식으로 돌았다(2026-11-27-concept-dictionary-facts:D11). `facts.json`이 깨졌으면 기본 llama-server 설정을 쓴다.

## 6. Failure and boundary behavior

### F1. 설치된 Vault 도구가 `/2`를 `bad_input`으로 거부한다
- basis: D5, I3

지금 다섯 Vault가 모두 이렇다. 그 part는 그대로 두고 그 Vault의 남은 part를 건너뛴다. `/1`은 보내지 않는다. 추출 결과는 캐시에 있다. Vault를 갱신한 뒤 다음 실행에서 캐시를 읽어 바로 보낸다.

### F2. Vault 도구 도움말에 `--replace-v1`이 없거나 도움말을 읽지 못한다
- basis: D6

그 Vault의 v1 part는 추출하지 않고 `skipped blocked: replace-v1`로 낸다. 첨부 없는 part는 그대로 처리한다. 도움말 명령이 실패해도 같다.

### F3. 첨부를 찾은 뒤 보내기 전에 첨부가 생기거나 바뀌었다
- basis: D6, I2

락 때문에 작업기는 돌지 않지만 사람이 직접 Vault 명령을 부를 수 있다. 첨부가 v2가 되었으면 Vault가 `exists`를 내고 backfill은 끝난 part로 센다. 첨부 없는 part로 보낸 `/2`에 v1 첨부가 생겼으면 `exists`가 나오고, 그 part는 다음 실행에서 v1 대상으로 다시 잡힌다.

### F4. llama-server가 `server_ready_s` 안에 200을 내지 않거나 바이너리, 모델 파일이 없다
- basis: D11, I1

띄운 프로세스가 있으면 끄고 `server_not_ready`와 이유(파일 없음, 프로세스 종료 코드, 시간 초과)를 적고 1로 끝낸다. 포트를 다른 프로그램이 쓰고 있을 때도 여기로 온다. claude를 부르지 않는다. 예약은 남아 다음 밤에 다시 한다.

### F5. 실행 중 llama-server가 멈추거나 응답하지 않는다
- basis: D11, I1, I4

진행 중인 part는 첨부 없이 남는다. 끝난 묶음은 캐시에 있다. 자기가 띄운 서버였으면 프로세스를 정리하고, 남의 서버였으면 건드리지 않는다. `server_lost`로 끝낸다.

### F6. 마감 16분 전이 되었는데 part가 반쯤 추출되었다
- basis: D10

새 묶음 호출을 하지 않고 그 part를 첨부 없이 둔다. 다음 밤에 캐시에 없는 교환부터 다시 추출한다. `deadline`으로 끝낸다.

### F7. Mac이 02:00에 잠들어 있다가 시간대 밖에 깨어난다
- basis: D10

launchd가 깨어난 뒤 예약 작업을 한 번 돌린다. `scheduled`는 시간대 밖이므로 서버를 띄우지 않고 `outside_window`를 적고 끝낸다. 다음 밤 02:00에 다시 돈다.

### F8. facts 작업기 락이 30분 넘게 잡혀 있다
- basis: D7

`locked`를 적고 서버를 띄우지 않고 끝낸다. 큐는 건드리지 않는다.

### F9. part에서 사실이 하나도 나오지 않거나, part를 읽을 수 없거나, Vault가 `/2`를 다른 이유로 거부한다
- basis: D8, D5

상태 파일에 결과와 `source_sha256`을 적고 다음 실행에서 뺀다. `--retry-skipped`나 part 변경으로만 다시 대상이 된다.

### F10. `vault-map.json`의 Vault root가 없거나 `raw/sessions/`가 없다
- basis: D2

root가 없으면 그 Vault를 `failed vault_missing`으로 한 줄 내고 다음 Vault로 간다. `raw/sessions/`가 없으면(personal Vault) 대상 0으로 센다.

### F11. 예약 설치가 실패하거나 macOS가 아니다
- basis: D9

dream과 같다. `on`은 시간대를 저장하고 `launchctl` 이유를 보이며 1로 끝난다. macOS가 아니면 `unsupported`를 보인다. `run`은 어디서나 돈다.

### F12. 다 끝난 예약 실행이 자기 작업을 내린다
- basis: D13

실행 기록을 쓰고 plist를 지운 뒤 bootout을 부른다. bootout이 이 프로세스를 끝내도 남는 일은 없다. bootout이 실패해도 plist가 없어 다음 로그인 뒤에는 작업이 올라오지 않고, 그 전의 밤에는 대상 0으로 서버 없이 끝나며 bootout을 다시 해 본다.

### F13. 시작할 때 이미 다른 모델의 llama-server가 응답한다
- basis: D11, D4

그 서버를 그대로 쓰고 끄지 않는다. 첨부의 `model`은 설정의 모델 경로로 적히므로 실제 모델과 다를 수 있다(작업기도 같다).

## 7. What could be wrong

### R1. vault-builder의 실제 `--replace-v1` 모양이 계획과 다를 수 있다
- basis: D6, D15

옵션 이름, `replaced` 결과 이름, 종료 코드, 도움말 문구는 brief의 계획일 뿐이고 vault-builder 코드는 아직 없다. 다르면 `run_attach_facts`가 그 결과를 `failed`로 읽거나 도움말 확인이 옵션을 못 찾는다. vault-builder 쪽 작업이 끝나면 맞춰 봐야 한다.

### R2. 128k 문맥의 27B 모델과 임베딩 모델이 36 GiB 메모리에 같이 들지 않을 수 있다
- basis: D12, X57

모델 파일만 16.7GB이고, 128k KV 캐시 크기와 arctic-m 약 1.1GB를 더한 최대 메모리는 재지 않았다. 시범 서버가 128k로 돌았다는 것도 거절 기록에서 추론했을 뿐이다(D12). 부족하면 서버가 뜨지 않거나 스왑으로 느려진다.

### R3. 4~5일 밤 안에 끝나지 않을 수 있다
- basis: D9, D10, X38

시범은 part당 약 4.5분이었다. 여유를 뺀 시간대 약 4시간 40분이면 밤마다 60 part 남짓, 315 part면 5~6일 밤이다. v1 part는 캐시 판이 바뀌어 모두 다시 추출하고, 서버 적재 시간도 밤마다 든다.

### R4. 덮개를 닫거나 배터리로 돌 때 새벽 작업이 돌지 않을 수 있다
- basis: D10, X58

이 컴퓨터는 AC 전원에서 절전 0이다. 덮개를 닫은 경우와 배터리 경우는 확인하지 않았다. backfill은 절전을 막지 않는다. 그런 밤에는 시간대 밖에 깨어나 아무 일도 하지 않고 끝난다.

### R5. launchd가 bootout할 때 돌고 있는 작업을 어떻게 끝내는지 확인하지 않았다
- basis: D13

bootout이 이 프로세스를 바로 끝낸다고 보고 순서를 정했다. bootout이 프로세스가 끝나길 기다리며 막히면 자기 자신을 기다리게 된다. 그러면 bootout을 분리 프로세스로 불러야 한다.

### R6. sgp-981-app 말고는 개념 사전이 얇아 개념 태그가 대부분 새 말로 영영 남는다
- basis: D2, D4, 2026-11-27-concept-dictionary-facts:D7

개념 페이지 검토는 sgp-981-app에서만 했다(TODO 후속3). 다른 네 Vault는 템플릿 개념 세 쪽뿐일 수 있다. 첨부는 바뀌지 않으므로 그 Vault의 사실에는 인증 전의 말이 남는다. 나중에 별칭으로 인증하면 이어지지만, 그 전까지 같은 생각이 여러 이름으로 흩어질 수 있다.

### R7. 01:00 dream이 02:00을 넘겨 돌면 같은 시간에 claude 판단과 로컬 추출이 겹친다
- basis: D9, X42, X45, X46

dream은 claude를 쓰고 llama-server를 쓰지 않으며 락도 다르다(brief 가정5). 마지막 기록은 모든 프로젝트를 건너뛰었지만(X46), 프로젝트마다 락을 30분까지 기다릴 수 있다(X45). 겹쳐도 서로 막지는 않지만 CPU와 메모리를 나눠 쓴다. 겹친 밤의 속도는 재지 않았다.

## 8. Acceptance criteria

### A1. 대상은 첨부 없는 part와 v1 part이고 정해진 순서로 나온다
- covers: D2, D3, F10
- check: tests/test_fact_backfill.py
- evidence: tests/test_fact_backfill.py test_targets_are_parts_without_or_with_v1_facts_in_order

임시 Vault 둘에 v2 part(첨부 없음, v1, v2, 모르는 schema 첨부), `session_id` 없는 part, v1 세션 파일, 하위 폴더 part를 둔다. 대상은 첨부 없음과 v1 part뿐이고 D3 순서다. 모르는 schema 첨부는 알림과 함께 빠진다. root 없는 Vault는 `vault_missing` 뒤 다음 Vault로 가고, `raw/sessions/` 없는 Vault는 0이다.

### A2. 추출은 llama-server 설정으로 작업기 캐시를 쓰고 claude를 부르지 않는다
- covers: D4, D17, I1
- check: tests/test_fact_backfill.py
- evidence: tests/test_fact_backfill.py test_extraction_uses_the_worker_cache_and_never_builds_claude

`facts.json`이 `claude`이고 꺼져 있어도 추출기가 받은 설정은 `llama-server`, 기본 endpoint, 기본 모델이다. `facts.json`이 `llama-server`면 그 endpoint와 모델이다. 같은 part를 두 번 돌리면 두 번째는 추출기를 부르지 않는다. claude 추출기를 만드는 함수를 예외를 내는 것으로 바꿔 끼워도 실행이 끝난다.

### A3. `/2` 거부에도 `/1`을 보내지 않고 그 Vault만 멈춘다
- covers: D5, I3, F1, F9
- check: tests/test_fact_backfill.py
- evidence: tests/test_fact_backfill.py test_bad_input_blocks_only_that_vault_and_never_sends_input_1

가짜 attach 실행기가 Vault 하나에서 `rejected bad_input`을 내면 그 Vault의 다음 part는 추출되지 않고 `/1` 입력은 한 번도 나가지 않는다. 다른 Vault는 계속 `written`이다. 다음 실행에서 같은 part는 추출기를 부르지 않고 보낸다. `bad_concept` 거부와 사실 없는 part는 상태 파일에 적힌다.

### A4. v1 part만 `--replace-v1`로 나가고, 옵션을 모르는 Vault는 v1 part만 건너뛴다
- covers: D6, I2, F2, F3
- check: tests/test_fact_backfill.py, tests/test_vault_attach_facts_cli.py
- evidence: tests/test_fact_backfill.py test_v1_parts_go_with_replace_v1_after_one_help_check

가짜 Vault `cli.py`로 돌린다. `replace_v1=True`면 명령 줄에 `--replace-v1`이 있고, `replaced`와 종료 0은 `replaced`, 다른 종료 코드는 `failed`다. 도움말에 옵션이 없는 Vault는 첨부 없는 part만 보내고 v1 part는 추출 없이 `blocked: replace-v1`이다. 첨부 없는 part에는 옵션이 붙지 않는다. `exists` 결과는 끝난 part로 센다. backfill이 Vault 폴더에 직접 만든 파일은 없다.

### A5. 작업기 락을 잡고 실행하고, 잡혀 있으면 기다린 뒤 `locked`로 끝난다
- covers: D7, I5, F8
- check: tests/test_fact_backfill.py
- evidence: tests/test_fact_backfill.py test_a_lock_held_past_30_minutes_ends_locked_without_a_server

실행 중에 `logs/facts-worker.lock`을 비차단으로 잡으면 실패한다. 테스트가 락을 먼저 잡고 가짜 시계로 30분을 넘기면 backfill은 서버를 띄우지 않고 `locked`, 종료 0으로 끝난다. 락이 중간에 풀리면 그때부터 돈다.

### A6. 상태 파일에 적힌 part는 sha가 같으면 빠지고 바뀌거나 `--retry-skipped`면 다시 돈다
- covers: D8, F9
- check: tests/test_fact_backfill.py
- evidence: tests/test_fact_backfill.py test_recorded_parts_leave_the_targets_until_changed_or_retried

사실이 없는 part와 읽을 수 없는 part를 돌린 뒤 두 번째 실행에서는 둘 다 대상이 아니다. part 한 줄을 바꾸면 그 part만 다시 대상이 된다. `--retry-skipped`면 둘 다 대상이다. 서버 실패와 마감으로 남은 part는 적히지 않는다. 깨진 상태 파일은 경고 한 줄과 함께 새로 쓰인다.

### A7. 예약 실행은 시간대 밖이면 아무것도 하지 않고, 마감 16분 전부터 새 호출을 하지 않는다
- covers: D10, F6, F7
- check: tests/test_fact_backfill.py
- evidence: tests/test_fact_backfill.py test_the_deadline_before_the_second_call_leaves_the_part_with_the_first_call_cached

가짜 시계로 `scheduled`를 09:00에 시작하면 서버도 락도 건드리지 않고 `outside_window`다. 02:00에 시작하고 두 번째 묶음 호출 직전에 06:44를 넘기면 그 호출은 없고, 그 part는 첨부 없이 남고, 첫 묶음은 캐시에 있다. 결과는 `deadline`, 종료 0이다. `stop`이 `start`보다 이른 설정(23:00~05:00)에서 00:30 시작은 시간대 안이다. `run`은 09:00에도 돈다.

### A8. 서버가 없으면 띄우고 끝나면 자기가 띄운 것만 끈다
- covers: D11, D12, I4, F4, F5, F13
- check: tests/test_llama_server_process.py, tests/test_fact_backfill.py
- evidence: tests/test_fact_backfill.py test_a_server_that_does_not_answer_is_started_and_only_it_is_stopped

가짜 프로세스 시작기와 가짜 `/health`로 돌린다. 처음부터 200이면 띄우지도 끄지도 않는다. 응답이 없으면 명령 줄이 `server_binary -m <model> --host 127.0.0.1 --port 8080 --ctx-size 131072`이고, 503 뒤 200에서 추출을 시작하고, 끝에 그 프로세스에만 SIGTERM을 보낸다. 30초 안에 안 끝나면 SIGKILL이다. 200이 `server_ready_s` 안에 안 오거나 바이너리가 없으면 `server_not_ready`, 종료 1이다. 실행 중 추출이 실패하고 `/health`도 실패하면 `server_lost`이고 claude는 불리지 않는다. 추출 중 예외가 나도 띄운 서버는 꺼진다. 대상이 0이면 `/health`도 보지 않는다.

### A9. 예약을 설치·제거하고, 다 끝나면 plist를 지운 뒤 bootout한다
- covers: D9, D13, I6, F11, F12
- check: tests/test_fact_backfill_schedule.py, tests/test_backfill_settings.py
- evidence: tests/test_fact_backfill_schedule.py test_a_finished_run_records_then_deletes_the_plist_then_boots_out

가짜 `launchctl`과 임시 LaunchAgents 폴더로 돌린다. `on --at 02:00 --until 07:00`은 `backfill.json`을 저장하고 `StartCalendarInterval {Hour: 2, Minute: 0}`과 `scheduled --graph-home` 인자를 담은 plist를 쓰고 bootstrap한다. bootstrap이 실패하면 설정은 남고 종료 1이다. macOS가 아니면 `unsupported`다. 남은 대상이 0이거나 막힌 part만 남은 `scheduled`는 실행 기록, plist 지우기, bootout 순으로 부른다. 남은 대상이 있으면 지우지 않는다. `backfill.json`이 없으면 기본값이고, 같은 `start`와 `stop`이나 모르는 키는 거부한다.

### A10. 명령은 part마다 한 줄, 요약, 실행 기록을 내고 `--dry-run`은 아무것도 바꾸지 않는다
- covers: D1, D14
- check: tests/test_cli_facts_backfill.py
- evidence: tests/test_cli_facts_backfill.py test_run_prints_a_line_per_part_and_summaries_and_records_the_run

`run`은 part마다 D14 모양의 한 줄과 요약을 내고, `failed`가 있으면 종료 1이다. `--vault`는 그 Vault만 돈다. `--dry-run`은 대상과 수만 내고 서버, 락, 캐시, 상태 파일, Vault를 건드리지 않는다. `status`는 예약 상태, 시간대, Vault별 남은 수, 막힌 Vault, 마지막 실행을 보인다. 실행마다 `facts-backfill-runs.jsonl`에 한 줄이 붙는다.

### A11. 계약 v2 문서가 `--replace-v1` 예외를 설명한다
- covers: D15
- check: 수동: `docs/contracts/vault-session-facts-v2.md`를 읽고 vault-builder의 `--replace-v1` 구현과 맞춰 본다
- evidence: 수동 확인 2026-11-30: vault-builder e23050e의 replace_v1 동작(v1만 교체, v2는 exists, /1은 bad_input, 원자적 교체)이 계약 v2 §1.1과 같다

문서에 v1 첨부만 바뀌는 조건, `replaced` 종료 0, v2 첨부의 `exists`, `/1`과 함께 온 옵션의 `bad_input`이 있다. v1 계약 문서는 바뀌지 않았다.

### A12. 저장소 전체 검증이 통과한다
- covers: D1, D2, D3, D4, D5, D6, D7, D8, D9, D10, D11, D12, D13, D14, D17
- check: 수동: 저장소의 전체 검증(lint, type check, 전체 테스트)을 실행한다
- evidence: bake verify f2040ae: pytest 4509 tests exit 0. uv run ruff check src tests: All checks passed. uv run mypy src: no issues in 294 files

lint, type check, 전체 테스트가 모두 통과한다. 기존 `tests/test_fact_worker.py`가 바뀌지 않고 통과해 작업기 동작이 그대로임을 보인다.

### A13. 실제 Vault 하나에서 서버를 꺼 둔 채 짧은 시간대로 한 번 돈다
- covers: D6, D10, D11, D12, I1, I4
- check: 수동: llama-server를 끈 채 `--replace-v1`이 있는 Vault 도구를 넣은 임시 Vault 복사본에 `run --vault`를 돌리고, 몇 분 뒤 시작·20분 뒤 마감으로 `on`을 걸어 지켜본다
- evidence: 수동 2026-11-30, Vault 복사본: run이 llama-server를 켜고 none part written(v2), e23050e 도구로 v1 part replaced, 끝난 뒤 서버 없음. 18:14-18:34 on 예약이 18:14에 돌아 written 1, remaining 0으로 plist를 지우고 내려감

backfill이 llama-server를 띄우고, 첨부 없는 part에 v2 첨부가 생기고, v1 part가 `replaced`가 된다. claude 프로세스는 생기지 않는다. 끝나면 llama-server 프로세스가 없다. 예약 실행은 마감 16분 전에 새 호출을 멈추고 마감 전에 서버를 끈다. 서버 최대 메모리와 part당 시간을 적어 메모리 위험과 밤 수 추정을 확인한다.

### A14. 릴리즈, PR, 새 branch가 없고 AGENTS.md가 그대로다
- covers: D16
- check: 수동: 작업이 끝난 뒤 새 버전 태그, 새 branch, 이 branch의 PR, AGENTS.md 변경이 없는지 본다
- evidence: 수동 2026-11-30: 새 태그 없음, PR 없음, git diff 886fadd HEAD -- AGENTS.md 비어 있음

새 태그, branch, PR이 없고 `git diff main -- AGENTS.md`가 비어 있다.

## 9. Open decisions

없음. 막힌 part만 남으면 예약을 지우는 것, 128k 문맥, 06:44부터 새 호출을 멈추는 것은 2026-11-30 spec gate에서 추천안으로 정했다.
