# 2. llama-server 확인, 띄우기, 끄기 어댑터

## id
2

## title
llama-server 확인, 띄우기, 끄기 어댑터

## goal
서버가 응답하지 않으면 backfill이 띄우고, 끝나면 자기가 띄운 프로세스만 끌 수 있다. spec §2 Intent의 "backfill이 켜고 끔"을 맡는다.

## units
D12, I4, F4, F13

## files
- src/vault_graph/interface/composition/adapters/llama_server_process.py
- tests/test_llama_server_process.py

## blockers
없음

## checks
- tests/test_llama_server_process.py (A8의 holder는 task 7이고 이 파일은 그쪽 checks에도 있다)

## done-when
- [ ] 처음부터 `/health`가 200이면 띄우지도 끄지도 않는다.
- [ ] 응답이 없으면 `server_binary -m <model> --host <host> --port <port> <server_args>`를 새 세션으로 띄우고 출력은 `logs/llama-server.log`에 덧붙인다. 기본 `server_args`는 `--ctx-size 131072`이고 host와 port는 endpoint에서 읽는다.
- [ ] 5초 간격으로 `/health`를 본다. 503은 기다리고 200에서 준비 완료로 본다.
- [ ] `server_ready_s` 초과, 바이너리나 모델 파일 없음, 프로세스 조기 종료 때는 띄운 프로세스를 끄고 `server_not_ready`와 이유를 돌려준다.
- [ ] 자기가 띄운 프로세스에만 SIGTERM을 보내고 30초 뒤에도 살아 있으면 SIGKILL을 보낸다.
- [ ] 시작할 때 이미 응답하던 서버는 다른 모델이어도 그대로 쓰고 끄지 않는다.
- [ ] 프로세스 시작기, `/health`, 시계, 신호는 바꿔 끼울 수 있고 테스트는 실제 llama-server를 건드리지 않는다.
