# 2. 앵커를 만드는 `fact_anchors` 모듈과 `run_git`의 표준 입력을 더한다

## id
2

## title
앵커를 만드는 `fact_anchors` 모듈과 `run_git`의 표준 입력을 더한다

## goal
교환 메타 `files=`, 교환 문장, part `cwd`, 디스크의 git 저장소에서 계약 형식의 저장소 id, 파일, commit 앵커를 결정적으로 만든다. 뒤의 코드 색인(4a)도 `repo_id`를 같이 쓸 수 있다. spec §2 Intent(앵커는 LLM이 아니라 part와 디스크에서 만든다)를 이룬다.

## units
D3, D4, D5, D6, D9, I2, I3, F4, F5, F6, F7, F8, F9, F10, F11, F15, A2, A3, A4, A5, A10

## files
- src/vault_graph/interface/composition/adapters/fact_anchors.py
- src/vault_graph/operation/scope/git_command.py
- tests/test_fact_anchors.py

## blockers
없음

## checks
- tests/test_fact_anchors.py (A2, A3, A4, A5, 그리고 A10의 git 실패와 폴더별 한 번 묻기)

## done-when
- [ ] `run_git`이 `stdin`을 받고, 기존 호출 동작은 바뀌지 않았다.
- [ ] `exchange_anchors`, `repo_id`, `commit_candidates`, `GitProbe`, `FactAnchors`가 있다. 파일은 디스크에 일반 파일로 있어야 하고 root 기준 POSIX 경로를 만든다. 계약 형식에 안 맞는 항목은 그 항목만 빠진다.
- [ ] 저장소 id는 `origin`의 `host/owner/name`이고, remote 꼴과 관계없이 같다. 없거나 맞지 않으면 git root 폴더 이름을 쓰고, 그것도 안 맞으면 그 저장소의 앵커를 만들지 않는다.
- [ ] SSH 호스트 별명은 `ssh -G`의 `hostname`으로 풀고, 호스트당 한 번만 묻는다. 못 풀면 적힌 호스트를 쓰고 `https://`는 풀지 않는다. `hostname` 줄을 읽는 함수를 따로 시험했다.
- [ ] commit은 `git cat-file --batch-check` 한 번으로 저장소마다 확인한다. 확인된 전체 SHA만 담고 파일 저장소가 `cwd` 저장소보다 먼저 온다. 파일은 32개, commit은 16개에서 멈추고 중복은 없다.
- [ ] git 명령은 5초 제한이다. git이 없거나 실패하거나 시간이 넘으면 그 폴더나 저장소의 앵커만 빠지고 예외를 내지 않는다. 같은 폴더의 git root는 job 하나 동안 한 번만 묻는다.
- [ ] `tests/test_fact_anchors.py`가 A2~A5와 A10의 해당 부분을 담고 통과한다.
