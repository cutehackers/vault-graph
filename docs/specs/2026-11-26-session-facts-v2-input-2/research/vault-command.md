# Vault 명령 `sessions attach-facts`가 받는 입력

2026-11-26에 설치된 Vault 도구, 계약 문서, `docs/TODO.md`를 읽어 확인했다.

### X7. 설치된 Vault는 `/1`만 알고 다른 입력 판은 `bad_input`으로 거부한다
- source: $HOME/vaults/sgp-981-app/tools/wiki/lib/session_capture.py:1440, 1612-1613

`FACTS_INPUT_SCHEMA`가 `vault-session-facts-input/1`이고, 입력 `schema`가 이 값이 아니면 `bad_input`으로 거부한다. 같은 함수가 키가 빠졌거나 형이 틀린 입력에도 `bad_input`을 낸다.

### X8. 첨부가 이미 있으면 검사 없이 `exists`를 돌려준다
- source: $HOME/vaults/sgp-981-app/tools/wiki/lib/session_capture.py:1484-1498

`attach_session_facts`는 첨부 파일이 있으면 입력을 읽기 전에 `exists`를 낸다. 그래서 한 part에 처음 쓴 첨부가 계속 남는다. 나중에 같은 part에 `/2`를 보내도 `/1` 첨부는 바뀌지 않는다.

### X9. vault-builder main 73ed3a7은 `/1`과 `/2`를 모두 받는다
- source: brief (2026-11-26-session-facts-v2-input-2), docs/contracts/vault-session-facts-v2.md §1

brief가 그렇게 적었고 계약도 같은 동작을 적었다. 이 작업 공간의 `$HOME/workspace/vault-builder` checkout은 `session_capture.py:1440`에 `/1`만 있어서 그 commit의 코드는 직접 읽지 못했다.

### X10. 계약 v2의 입력 규칙과 이유 코드
- source: docs/contracts/vault-session-facts-v2.md §1, §2, §4

`kind`는 다섯 값 중 하나이고 LLM이 채운다. `anchors.files`는 0~32개, `anchors.commits`는 0~16개이고 vault-graph가 결정적으로 채운다. 저장소 id는 1~128자, `/`로 나눈 조각마다 영문자나 숫자로 시작하고 영문자, 숫자, `.`, `_`, `-`만 쓴다. 권장 규칙은 `origin`의 `<host>/<owner>/<name>`을 소문자로, `.git` 없이 쓰고 remote가 없으면 git root 폴더 이름을 쓴다. 경로는 git root 기준 POSIX 상대 경로 1~300자이고 쉼표, `\`, 제어 문자, 앞뒤 공백, 빈 조각, `.`, `..`이 없다. commit은 그 교환의 저장소마다 `cat-file -e <sha>^{commit}`으로 확인한 것만 넣는다. 모르는 키는 `bad_input`, 값 오류는 `bad_kind`, `bad_concept`, `bad_anchor`, 가림 규칙에 걸리면 `secret`이다. 옛 Vault가 `/2`를 거부할 때 `/1`로 다시 보낼지는 vault-graph가 정한다.

### X11. vault-builder 릴리즈는 막혀 있고 backfill은 릴리즈 뒤에 한다
- source: docs/TODO.md:206-221, brief

후속5(vault-builder 릴리즈와 설치 Vault 갱신)는 사용자가 "릴리즈는 아직 하지 말아줘"라고 해서 기다린다. 후속3 backfill은 후속5 뒤에 한 번 돌리고, 사실 파일이 없거나 `source_sha256`이 바뀐 part만 큐에 넣는다.
