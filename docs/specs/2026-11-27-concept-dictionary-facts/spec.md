# 개념 사전에서 고른 개념 태그를 사실에 붙이기

<!-- bake: index -->
| ID | title | status | relations | covered by | area | hash | tasks |
|---|---|---|---|---|---|---|---|
| I1 | 보내는 개념 태그는 모두 계약 §2 규칙을 지킨다 |  | basis D6, D7 | A6, A7 | 사실 입력 | 8dcf2c67 | 1-concept-dictionary.md, 3-extractor-concepts.md, 5-worker-concepts.md |
| I2 | 개념 사전은 Vault 페이지만으로 정해진다 |  | basis D1, D3, 2026-11-25-memory-intent-layers:I7 | A2 | global | 44c8bb41 | 1-concept-dictionary.md, 4-new-phrases.md |
| I3 | 개념 명령은 Vault에 검토 항목 말고는 쓰지 않는다 |  | basis D10, D11, X16 | A11, A14 | 개념 인증 | 83e021d9 | 6-concept-proposals.md, 7-concepts-commands.md |
| I4 | 후보 고르기에 LLM을 쓰지 않는다 |  | basis D4, 2026-11-25-memory-intent-layers:I3 | A3 | 개념 후보 | 6fdecf79 | 2-concept-candidates.md |
| I5 | 캐시 항목은 같은 후보 목록에서 나온 답일 때만 다시 쓴다 |  | basis D8, X3 | A8 | 사실 추출 | 04d6c67a | 5-worker-concepts.md |
| I6 | 사전과 임베딩 때문에 job이 실패하지 않는다 |  | basis D14, X5 | A4 | 사실 추출 | cb65e7d6 | 4-new-phrases.md, 5-worker-concepts.md |
| D1 | 인증된 개념은 `wiki/concepts/*.md` 페이지이고, `title`이 이름, `aliases`가 다른 이름이다 | decided | basis X13, X14, X17, 2026-11-25-memory-intent-layers:I7 | A1, A13 | global | 489f053c | 1-concept-dictionary.md |
| D2 | 씨앗은 개념 페이지와 다른 wiki 페이지의 별칭이고, 64자를 넘는 제목은 쓰지 않는다 | proposed | basis X11, X12, X13; depends D1 | A1, A13 | 개념 사전 | 7e96475b | 1-concept-dictionary.md |
| D3 | 사전은 파일로 두지 않고 작업기가 실행마다 Vault에서 읽는다 | proposed | basis X11, X18, X20; depends D1, D2 | A2, A13 | 개념 사전 | 1915d2aa | 1-concept-dictionary.md, 5-worker-concepts.md |
| D4 | 후보는 설정된 임베딩 모델로 교환과 가장 가까운 사전 개념 20개다 | decided | basis X4, X19, X20, I4; depends D3 | A3, A13, A14 | 개념 후보 | bf5941f5 | 2-concept-candidates.md |
| D5 | 프롬프트는 교환마다 후보를 주고, schema는 호출마다 만든다 | proposed | basis X1, X2; depends D4 | A5, A13 | 사실 추출 | 4761395c | 3-extractor-concepts.md |
| D6 | 규칙에 맞지 않는 개념은 그 개념만 버리고 답은 받는다 | decided | basis X2, I1; depends D5 | A6, A13 | 사실 추출 | 5f7a1c0c | 3-extractor-concepts.md |
| D7 | 보내는 말은 모델이 쓴 말이고, 인증 전의 새 말도 보낸다 | decided | basis X8, X9, I1; depends D6; replaces 2026-11-26-session-facts-v2-input-2:D1 | A7, A13 | 사실 입력 | c137e04b | 5-worker-concepts.md |
| D8 | 캐시 키에 후보 목록 해시를 넣고 캐시 판을 3으로 올린다 | proposed | basis X3, X18; depends D5; replaces 2026-11-26-session-facts-v2-input-2:D8 | A8, A13 | 사실 추출 | 3f36e89c | 5-worker-concepts.md |
| D9 | 새 말은 Graph Home 목록에 세고, 두 part 이상에서 나온 것만 명령으로 제안한다 | decided | basis X10, X16, I2; depends D7 | A9, A10, A13 | 개념 인증 | 95aa7948 | 4-new-phrases.md, 6-concept-proposals.md, 7-concepts-commands.md |
| D10 | 제안은 페이지 하나에 하나이고, 새 개념은 `upsert-page`, 기존 개념은 별칭 `patch-page`다 | proposed | basis X13, X14, X16, X17, I3; depends D1, D12 | A10, A12, A13 | 개념 인증 | 9f01916d | 6-concept-proposals.md, 7-concepts-commands.md |
| D11 | `vg concepts pilot`은 첨부 없이 최근 part를 추출해 제안까지 만든다 | proposed | basis X1, X15, I3; depends D4, D9, D10 | A11, A13, A14 | 개념 인증 | 8d28cd2a | 7-concepts-commands.md |
| D12 | 새 말은 임베딩 코사인 0.85 이상이면 한 묶음으로 본다 | proposed | basis X20; depends D4 | A10, A13 | 개념 인증 | cc94d79c | 6-concept-proposals.md |
| D13 | 릴리즈와 PR 없이 현재 branch에 commit만 한다 | decided |  | A15 | global | 5db991fd | 8-verify-and-pilot.md |
| D14 | 사전이 비거나 모델을 못 쓰면 후보 없이 추출하고 새 말은 받는다 | proposed | basis X5, X19; depends D4, D5 | A4, A13 | 사실 추출 | c2af2f16 | 5-worker-concepts.md |
| D15 | 캐시에 없는 교환은 글자 예산에 맞춰 여러 번 나눠 추출한다 | decided | basis X1, D5 | A16 | 사실 추출 | b0ac9894 | 9-large-parts-and-id-phrases.md |
| D16 | 번호 모양의 새 개념 말은 받지 않는다 | decided | basis D6, D7 | A17 | 사실 추출 | 58c6b0fa | 9-large-parts-and-id-phrases.md |
| F1 | Vault에 개념 페이지도 별칭도 없다 |  | basis D14, D2 | A4 |  | 9d3c1da7 | 5-worker-concepts.md |
| F2 | 임베딩 모델 파일이 없거나 적재, 임베딩이 실패한다 |  | basis D14, D4, I6 | A4 |  | 14d4bc97 | 5-worker-concepts.md |
| F3 | 모델이 후보에도 없고 `new:`로 시작하지도 않는 말을 답한다 |  | basis D6 | A6 |  | 65a8d0a7 | 3-extractor-concepts.md |
| F4 | `new:` 뒤가 비었거나 64자를 넘거나 쉼표, 제어 문자를 담는다 |  | basis D6, I1 | A6 |  | 37bedb96 | 3-extractor-concepts.md |
| F5 | 한 사실의 개념이 8개를 넘거나 대소문자만 다른 중복이 있다 |  | basis D6, I1 | A6 |  | c2a9c249 | 3-extractor-concepts.md |
| F6 | `new:` 말이 사전 이름이나 별칭과 대소문자만 다르다 |  | basis D7, D9 | A7 |  | 4b6cdea7 | 5-worker-concepts.md |
| F7 | Vault가 `/2`를 `bad_concept`로 거부한다 |  | basis D7, I1, 2026-11-26-session-facts-v2-input-2:D11 | A7 |  | 93ff40c6 | 5-worker-concepts.md |
| F8 | 개념 페이지가 수락되어 사전이 바뀐다 |  | basis D8, I5 | A8 |  | 028785dd | 5-worker-concepts.md |
| F9 | 개념 페이지 제목이 개념 규칙에 맞지 않거나 두 페이지가 같은 이름을 쓴다 |  | basis D2 | A1 |  | cc4d6b07 | 1-concept-dictionary.md |
| F10 | 시범에서 llama-server가 응답하지 않는다 |  | basis D11 | A11 |  | 0146c65d | 7-concepts-commands.md |
| F11 | 같은 묶음의 제안이 이미 대기 중이거나 거절됐다 |  | basis D9, D10 | A10 |  | da1d4b7f | 6-concept-proposals.md |
| F12 | 별칭 `patch-page`를 수락하기 전에 개념 페이지가 바뀌었다 |  | basis D10 | A12 |  | 5d9fbfe5 | 8-verify-and-pilot.md |
| F13 | 새 말 목록 파일이 깨졌거나 쓸 수 없다 |  | basis D9, I6 | A9 |  | 1bdcf8d8 | 4-new-phrases.md |
| F14 | 교환 하나가 글자 예산보다 길다 |  | basis D15 | A16 |  | 7d8ca2cc | 9-large-parts-and-id-phrases.md |
| R1 | llama-server가 큰 `enum`과 `anyOf` schema를 느리게 처리하거나 거절할 수 있다 |  | basis D5, D6, X2 |  |  | f057ce8d |  |
| R2 | claude `--json-schema`가 `anyOf`나 `pattern`을 지키지 않을 수 있다 |  | basis D5, D6 |  |  | 18c41714 |  |
| R3 | 작업기 메모리가 1GB 넘게 늘어난다 |  | basis D4, X19, X20 |  |  | 26f17ff0 |  |
| R4 | 씨앗이 얇아 후보가 쓸모없고 대부분 새 말이 될 수 있다 |  | basis D2, X11, X12 |  |  | 0d61b292 |  |
| R5 | 묶음 기준 0.85가 맞는지 모른다 |  | basis D12, X20 |  |  | 90a2ff85 |  |
| R6 | 새 개념 페이지가 Vault 검사를 통과하지 못할 수 있다 |  | basis D10, X13, X16 |  |  | a88d4261 |  |
| R7 | 작은 모델이 후보를 엉뚱하게 고르고, 그 말이 첨부에 영원히 남는다 |  | basis D7 |  |  | f378fbe5 |  |
| R8 | 템플릿 개념 세 쪽이 후보로 자주 끼어들 수 있다 |  | basis D2, X17 |  |  | 81048b5d |  |
| R9 | 설치된 Vault가 `/2`를 거부하는 동안에는 개념 태그가 첨부에 남지 않는다 |  | basis X15, 2026-11-26-session-facts-v2-input-2:D2 |  |  | 0c4808d4 |  |
| A1 | 시험 Vault에서 사전이 개념 페이지와 별칭으로 만들어진다 |  | covers D1, D2, F9 |  |  | 9529b395 | 1-concept-dictionary.md |
| A2 | Graph Home을 비워도 같은 사전과 후보가 나온다 |  | covers D3, I2 |  |  | ab378d7f | 1-concept-dictionary.md, 2-concept-candidates.md |
| A3 | 후보는 임베딩 순위 20개이고 모델은 필요할 때 한 번만 올린다 |  | covers D4, I4 |  |  | 8c7892f0 | 2-concept-candidates.md, 5-worker-concepts.md |
| A4 | 사전이 비거나 모델이 없어도 job은 끝나고 새 말은 나간다 |  | covers D14, I6, F1, F2 |  |  | 053b0c71 | 5-worker-concepts.md |
| A5 | 프롬프트가 교환마다 후보를 주고 schema가 호출마다 만들어진다 |  | covers D5 |  |  | efbb7b96 | 3-extractor-concepts.md |
| A6 | 규칙에 맞지 않는 개념은 그 말만 빠진다 |  | covers D6, I1, F3, F4, F5 |  |  | ece17ef5 | 3-extractor-concepts.md |
| A7 | `/2` 입력이 모델의 말을 담고 `/1`로 다시 보낼 때는 빠진다 |  | covers D7, I1, F6, F7 |  |  | d73ac1f7 | 5-worker-concepts.md |
| A8 | 캐시 판이 3이고 후보가 바뀌면 다시 추출한다 |  | covers D8, I5, F8 |  |  | 1bd36313 | 5-worker-concepts.md |
| A9 | 새 말은 Vault별로 part 수가 세어진다 |  | covers D9, F13 |  |  | d130b203 | 4-new-phrases.md |
| A10 | 제안은 기준 이상인 묶음마다 하나씩, 새 개념과 별칭 더하기로 나간다 |  | covers D9, D10, D12, F11 |  |  | 39f9fda9 | 6-concept-proposals.md |
| A11 | 시범은 첨부 없이 돌고 llama-server가 없으면 멈춘다 |  | covers D11, I3, F10 |  |  | d77739bb | 7-concepts-commands.md |
| A12 | `vg review`가 개념 제안을 보이고 수락하면 개념 페이지가 생긴다 |  | covers D10, F12 |  |  | 99a4bc07 | 8-verify-and-pilot.md |
| A13 | 저장소 전체 검증이 통과한다 |  | covers D1, D2, D3, D4, D5, D6, D7, D8, D9, D10, D11, D12, D14 |  |  | 6d0be02e | 8-verify-and-pilot.md |
| A14 | sgp-981-app 시범이 llama-server로만 돌고 검토 항목만 남긴다 |  | covers D4, D11, I3 |  |  | ab6858d7 | 8-verify-and-pilot.md |
| A15 | 릴리즈와 PR이 없다 |  | covers D13 |  |  | 22ab9ece | 8-verify-and-pilot.md |
| A16 | 큰 part는 예산에 맞춰 나눠 추출하고 묶음마다 캐시에 남는다 |  | covers D15, F14 |  |  | bbdad893 | 9-large-parts-and-id-phrases.md |
| A17 | 번호 모양 새 말은 빠지고 프롬프트가 번호를 개념이 아니라고 말한다 |  | covers D16 |  |  | 23d01193 | 9-large-parts-and-id-phrases.md |
| O1 | 인증한 개념을 wiki 개념 페이지에 둘까? |  | decides D1 |  |  | a8081fba |  |
| O2 | 후보를 고를 때 어떤 모델을 쓸까? |  | decides D4 |  |  | 35020be9 |  |
| O3 | 새 개념 말을 언제 검토로 보낼까? |  | decides D9 |  |  | 0467f543 |  |
| O4 | 답에 틀린 개념이 섞이면 어떻게 할까? |  | decides D6 |  |  | c1442c45 |  |
| O5 | 인증 전의 새 말도 사실에 붙여 보낼까? |  | decides D7 |  |  | 16debe03 |  |
| X1 | 추출기는 part마다 한 번 불리고, 캐시에 없는 교환을 한 프롬프트에 모두 넣는다 |  |  |  |  | ec969b1a |  |
| X2 | 답 schema는 모듈 상수이고 두 추출기가 같이 쓴다 |  |  |  |  | a41aa3e9 |  |
| X3 | 캐시 키는 추출기, 모델, schema 판(2), 교환 원문 sha256이고 항목은 문장·날짜·종류만 담는다 |  |  |  |  | 607a04d4 |  |
| X4 | 기본 임베딩 모델은 arctic-m이고 사실 작업기는 임베딩 모델을 올리지 않는다 |  |  |  |  | e0277098 |  |
| X5 | 사실 작업기는 hook이 띄우는 분리 프로세스이고 시간·메모리 제한이 없다 |  |  |  |  | 973b985d |  |
| X6 | 제목과 `aliases`는 색인 네 곳에서 쓰인다 |  |  |  |  | 4f60515f |  |
| X7 | "개념 사전"이나 "답 가능성"이라는 코드는 없다. 그래프에 `Concept` 엔터티 종류는 있다 |  |  |  |  | 9d319430 |  |
| X8 | `vg review`는 Vault 검토 대기열의 `memory-proposal`만 다루고 수락은 Vault 명령에 맡긴다 |  |  |  |  | 28873d1e |  |
| X9 | 사실 파일 색인은 v2 `concepts` 하위 줄을 읽어 키워드 메타에 넣는다 |  |  |  |  | 80ca3441 |  |
| X10 | 편집할 수 있는 설정 파일은 `<graph-home>/configs/`에 둔다 |  |  |  |  | d51613b9 |  |
| X18 | job은 Vault root를 알고, 캐시 키는 교환 원문을 쓰지만 추출기는 줄인 문장을 본다 |  |  |  |  | 282afa24 |  |
| X19 | 임베딩 설정은 메모리 arena를 켠 채로 만들고, 모델은 처음 쓸 때 올린다 |  |  |  |  | eca506d8 |  |
| X11 | 개념 페이지는 템플릿이 넣은 세 개뿐이고 별칭이 있는 페이지는 모두 결정 페이지다 |  |  |  |  | 53bcd261 |  |
| X12 | 제목은 거의 영어이고 별칭은 한국어 질문 말투와 영어 식별자가 섞여 있다 |  |  |  |  | 79e1ccea |  |
| X13 | Vault 개념 페이지는 공통 필수 칸만 있고 `aliases`는 목록인지만 검사한다 |  |  |  |  | d01ba0ce |  |
| X14 | 검토 대기열로 개념 페이지를 새로 제안하거나 별칭을 더할 수 있다 |  |  |  |  | 976d2773 |  |
| X15 | 지금 사실 파일은 모두 v1이고 개념 줄이 없다 |  |  |  |  | 8c84ff4d |  |
| X20 | arctic-m으로 교환 하나를 임베딩하는 데 약 83ms, 최대 메모리 약 1.1GB가 든다 |  |  |  |  | fbcd359f |  |
| X16 | `review propose`는 페이지 하나짜리 draft만 받고 `memory-proposal` 항목을 만든다 |  | basis X14 |  |  | 82d3ab72 |  |
| X17 | Vault는 `type: concept`을 받고 색인 페이지에 `## Concepts` 칸이 있다 |  |  |  |  | 897030e5 |  |
<!-- bake: index end -->

## 1. Problem

계약 v2는 사실마다 개념 태그(`concepts`)를 받고, 태그의 대소문자와 동의어 정리는 vault-graph 개념 사전에 맡긴다(`docs/contracts/vault-session-facts-v2.md` §2). 그런데 사실 작업기는 `/2` 입력에 `concepts`를 넣지 않는다(research X18). 앞 spec `2026-11-26-session-facts-v2-input-2`에서 사용자가 "태그 없이"를 골랐기 때문이다. 옵션1B의 개념 사전이 아직 없었다.

개념 사전은 지금도 없다(research X7). 막히는 곳은 이렇다.

- 사전 재료가 얇다. 두 Vault의 개념 페이지는 템플릿이 넣은 세 쪽뿐이고 별칭이 없다. 별칭은 결정 페이지에만 있고, 제목은 거의 영어 결정 문장이고 64자를 넘는 것이 많다(research X11, X12, X17).
- 추출기는 part의 교환을 한 프롬프트에 모두 넣고, 답 schema는 모듈 상수다(research X1, X2). 교환마다 다른 후보 목록을 주거나 고른 값을 schema로 묶을 자리가 없다.
- 캐시 키는 교환 원문만 본다(research X3). 후보 목록이 바뀌어도 옛 개념 답을 다시 쓴다.
- 작업기는 임베딩 모델을 올리지 않는다(research X4, X5). arctic-m은 교환 하나에 약 83ms, 최대 메모리 약 1.1GB가 든다(research X20).
- 새 개념을 사람이 인증할 길이 없다. 다만 `review propose`로 개념 페이지를 제안하면 `vg review`가 그대로 읽는다(research X8, X14, X16).

시간 문제도 있다. 첨부는 한 번 쓰면 바뀌지 않고, backfill(후속3)은 한 번만 돈다. 사전 없이 backfill을 돌리면 그때 쓴 part는 개념 태그를 영영 받지 못한다. 지금 사실 추출은 꺼져 있고 모든 사실 파일이 v1이다(research X15).

확인 방법: 72ca3b1의 작업기, 추출기, 캐시, 임베딩, `vg review` 코드와 vault-builder main 73ed3a7, 두 Vault의 wiki를 읽었다. 근거 줄은 `research/`에 있다. 부모는 TODO 결정필요1, 결정필요4와 spec `2026-11-25-memory-intent-layers` §4.2 질의1이다.

## 2. Intent

사용자는 2026-11-26에 결정필요1의 옵션1B를 골랐고, 2026-11-27에 "Concept dictionary (1B)"와 "Continue"로 이 일을 시작했다. 옵션1B 내용은 TODO 결정필요1에 있다. 씨앗은 wiki 제목과 `aliases`, 시범 추출 뒤 `vg review` 인증, 교환마다 임베딩으로 가까운 개념 20개, `new:` 제안, llama-server `json_schema`, 사실 파일에는 모델의 말, 별칭 표는 고칠 수 있는 사전이다. 결정필요4에서는 인증한 별칭을 wiki 개념 페이지 `aliases`에 두기로 했다.

목표는 한 생각이 `사실 계약`, `facts contract`, `session-facts`처럼 여러 이름으로 흩어지지 않게 하는 것이다(TODO 결정필요1).

[가정] backfill이 이 변경 뒤에 돌아야 개념 태그가 첨부에 남는다. 그래서 이 변경은 backfill 전에 끝나야 한다.

[가정] 사전이 비었거나 임베딩 모델이 없어도 사실 추출은 지금처럼 끝나야 한다. 개념 태그는 검색을 돕는 덤이고, 그 때문에 사실을 잃으면 안 된다.

릴리즈는 하지 않고 PR은 사용자가 요청할 때까지 열지 않는다.

## 3. Non-goals

- 질의 설계: 답 가능성 검사(결정필요4 단계 B), 층별 조회(단계 A), 질의 때 개념 맞추기.
- 색인이 사실의 개념 태그를 사전 개념으로 묶는 일. 색인은 지금처럼 태그를 키워드 메타에 넣는다.
- UserPromptSubmit hook(4d)과 그 개념 일치 규칙(결정필요3).
- backfill 명령(후속3)과 vault-builder 릴리즈, 설치 Vault 갱신(후속5).
- 이미 쓴 첨부에 개념 태그를 더하기.
- 계약 문서와 vault-builder 코드 고치기.
- `vg review`의 항목 종류 넓히기. 개념 제안도 `memory-proposal`이다.
- 릴리즈와 PR.

## 4. Design

흐름은 넷이다.

1. 사전 읽기: 작업기가 job의 Vault root에서 wiki 페이지 frontmatter를 읽어 개념 사전을 만든다(D1, D2, D3). 사전은 파일로 두지 않는다.
2. 후보 고르기: 캐시에 없는 교환마다 임베딩으로 가까운 사전 개념 20개를 고른다(D4).
3. 추출: 프롬프트가 교환마다 후보를 주고, 모델은 사실마다 후보 이름이나 `new:<말>`을 답한다(D5). 작업기는 규칙에 맞는 말만 `/2`의 `concepts`로 보내고(D6, D7), 새 말은 Graph Home 목록에 센다(D9).
4. 인증: `vg concepts propose`가 두 part 이상에서 나온 새 말을 묶어 개념 페이지 제안으로 Vault 검토 대기열에 넣는다(D9, D10, D12). `vg concepts pilot`은 첨부 없이 시범 추출을 돌려 같은 제안을 만든다(D11). 사람은 `vg review`로 수락한다.

바꾸는 파일과 심볼(경로는 `src/vault_graph/` 아래):

- 새 모듈 `operation/concepts/concept_dictionary.py`: `ConceptEntry(name: str, aliases: tuple[str, ...], page: str, certified: bool)`, `read_concept_dictionary(vault_root: Path) -> tuple[ConceptEntry, ...]`, `valid_concept(text: str) -> bool`(계약 §2 개념 규칙).
- 새 모듈 `interface/composition/adapters/concept_candidates.py`: `ConceptCandidates.nearest(texts: Sequence[str], limit: int = 20) -> list[tuple[str, ...]]`. 이름 벡터는 실행마다 만든다.
- `adapters/fact_extractor.py`: `FactExchange.candidates: tuple[str, ...] = ()`, `ExtractedFact.concepts: tuple[str, ...] = ()`, `MAX_CONCEPTS = 8`.
- `adapters/claude_fact_extractor.py`: 상수 `FACTS_SCHEMA` 대신 `facts_schema(candidates: Sequence[str]) -> dict[str, Any]`. `build_facts_prompt`가 교환마다 `candidates`를 넣고, `parse_facts_answer`가 `concepts`를 거른다. `ClaudeFactExtractor.command`와 llama 요청이 호출마다 schema를 만든다.
- `adapters/fact_cache.py`: `FACT_SCHEMA_VERSION = 3`, `CachedFact.concepts`, `get`과 `put`에 `candidates_hash` 인자.
- `adapters/fact_worker.py`: `_Extraction`이 Vault root별 사전과 `ConceptCandidates`를 한 실행 동안 들고 있다. `_input_v2`가 `concepts`를 넣는다. 새 말은 `concept_phrases.record`로 센다.
- 새 모듈 `adapters/concept_phrases.py`: `<graph-home>/concepts/new-phrases.json`을 읽고 쓴다.
- 새 모듈 `operation/concepts/concept_drafts.py`: 새 개념 `upsert-page`, 별칭 더하기 `patch-page` 초안.
- 새 CLI `interface/cli/concept_commands.py`: `vg concepts pilot --vault <이름> [--parts 20] [--extractor ...]`, `vg concepts propose --vault <이름> [--min-parts 2]`. 제안은 기존 `VaultPublishCli.propose`로 낸다.

`/2` 사실 하나는 `kind` 다음에 값이 있을 때만 `concepts`를 둔다. `/1`로 다시 보낼 때는 지금처럼 세 키만 남는다.

### I1. 보내는 개념 태그는 모두 계약 §2 규칙을 지킨다
- by: 가정 (Vault가 `bad_concept`로 거부해 사실이 `/1`로 밀리지 않게 한다)
- area: 사실 입력
- basis: D6, D7

사실 하나의 `concepts`는 0~8개이고, 각각 1~64자이며 앞뒤 공백, 쉼표, 제어 문자, 줄 구분 문자가 없다. 대소문자만 다른 것도 중복으로 보고 처음 것만 남긴다. 규칙에 맞지 않는 말은 그 말만 뺀다.

### I2. 개념 사전은 Vault 페이지만으로 정해진다
- by: 사람 (결정필요4 "certified aliases live in the `aliases` of wiki concept pages"), 가정 (사전을 파일로 두지 않는다)
- area: global
- basis: D1, D3, 2026-11-25-memory-intent-layers:I7

같은 Vault 페이지면 같은 사전이 나온다. Graph Home의 어떤 파일도 사전 이름이나 별칭을 바꾸지 않는다. 새 말 목록은 제안 재료일 뿐 사전에 들어가지 않는다.

### I3. 개념 명령은 Vault에 검토 항목 말고는 쓰지 않는다
- by: 가정 (brief "the pilot must not attach to the Vault", 사실 추출을 끈 2026-11-27 사용자 결정에서 나온 조건)
- area: 개념 인증
- basis: D10, D11, X16

`vg concepts pilot`과 `propose`는 `sessions attach-facts`를 부르지 않는다. Vault에 생기는 파일은 `review propose`가 만든 `scratch/review/` 항목뿐이다. 페이지는 사람이 `vg review`로 수락할 때만 생긴다.

### I4. 후보 고르기에 LLM을 쓰지 않는다
- by: 사람 (부모 spec 의도3)
- area: 개념 후보
- basis: D4, 2026-11-25-memory-intent-layers:I3

후보는 임베딩 코사인 순위로만 고른다. LLM은 추출 답에서 후보를 고를 때만 쓴다.

### I5. 캐시 항목은 같은 후보 목록에서 나온 답일 때만 다시 쓴다
- by: 가정 (brief 가정8)
- area: 사실 추출
- basis: D8, X3

캐시 키에 그 교환의 후보 목록 해시가 들어간다. 사전이나 후보가 바뀌면 그 교환은 다시 추출한다.

### I6. 사전과 임베딩 때문에 job이 실패하지 않는다
- by: 가정 (brief 가정9)
- area: 사실 추출
- basis: D14, X5

사전 읽기, 모델 적재, 임베딩, 새 말 목록 쓰기가 실패하면 그 Vault는 후보 없이 추출한다. 실패 기록이나 다시 시도가 생기지 않는다.

## 5. Decisions

D1, D4, D6, D7, D9는 2026-11-27 spec gate에서 사용자가 §9의 추천을 골라 `decided`다. D13도 `decided`다. 나머지는 옵션1B와 결정필요4를 풀어 쓴 가정이고, 사용자는 spec 전체를 승인했다.

### D1. 인증된 개념은 `wiki/concepts/*.md` 페이지이고, `title`이 이름, `aliases`가 다른 이름이다
- by: 사람 (2026-11-27 spec gate O1 답 "개념 페이지"), 사람 (결정필요4)
- status: decided
- area: global
- basis: X13, X14, X17, 2026-11-25-memory-intent-layers:I7

개념 하나는 `type: concept` 페이지 하나다. 이름은 `title`이고, 한국어와 영어의 다른 이름은 `aliases`에 둔다. 사용자가 말한 "고칠 수 있는 사전"은 이 페이지들의 frontmatter다. Vault가 이미 이 페이지를 검사하고(X13, X17) 검토 대기열로 만들고 고칠 수 있으므로(X14) 새 파일 형식이 필요 없다. 상태가 `deprecated`, `retired`인 페이지는 사전에서 뺀다.

### D2. 씨앗은 개념 페이지와 다른 wiki 페이지의 별칭이고, 64자를 넘는 제목은 쓰지 않는다
- by: 사람 (옵션1B "wiki 제목과 `aliases`"), 가정 (brief 가정2)
- status: proposed
- area: 개념 사전
- basis: X11, X12, X13
- depends: D1

개념 페이지는 `title`을 이름으로 한다. `title`이 개념 규칙(1~64자, 쉼표 없음 등)에 맞지 않으면 규칙에 맞는 첫 별칭을 이름으로 쓰고, 그것도 없으면 뺀다. 결정, 시스템, 작업 흐름 같은 다른 페이지는 제목을 쓰지 않고, 규칙에 맞는 별칭마다 그 페이지를 가리키는 이름 하나를 만든다(인증 안 된 씨앗). `index`, `log`, `map`, `overview` 페이지는 건너뛴다. 결정 제목은 긴 영어 문장이라 개념 이름이 되지 못한다(X12).

### D3. 사전은 파일로 두지 않고 작업기가 실행마다 Vault에서 읽는다
- by: 가정 (brief 가정1의 Graph Home 사전 파일 대신 고름)
- status: proposed
- area: 개념 사전
- basis: X11, X18, X20
- depends: D1, D2

작업기는 job의 Vault root마다 한 실행에 한 번 사전을 읽고, 이름 벡터도 그때 만든다. 이름 300개에 모델 적재까지 1.3초다(X20). 지금 Vault 페이지는 50쪽 남짓이다(X11). 파일을 두지 않으면 지우고 다시 만드는 일이 없고, 수락한 개념이 다음 실행에 바로 들어간다. 질의 설계가 Graph Home 사전을 만들 때 같은 `read_concept_dictionary`를 쓴다.

### D4. 후보는 설정된 임베딩 모델로 교환과 가장 가까운 사전 개념 20개다
- by: 사람 (2026-11-27 spec gate O2 답 "arctic-m"), 사람 (옵션1B "20 nearest concepts by embedding")
- status: decided
- area: 개념 후보
- basis: X4, X19, X20, I4
- depends: D3

모델은 `embedding.json`의 모델(기본 arctic-m)이고 `local_files_only=True`, `cpu_mem_arena=False`로 만든다. 사전 이름과 별칭을 문서로 임베딩하고, 교환의 `extractor_text` 앞 2000자를 query로 임베딩한다. 개념마다 이름과 별칭 중 가장 높은 코사인을 점수로 삼아 20개를 고른다. 사전이 20개 이하면 모두 준다. 모델은 캐시에 없는 교환이 있고 사전이 비지 않았을 때만, 한 실행에 한 번 올린다.

### D5. 프롬프트는 교환마다 후보를 주고, schema는 호출마다 만든다
- by: 사람 (옵션1B "constrained by `json_schema`"), 가정 (brief 가정4)
- status: proposed
- area: 사실 추출
- basis: X1, X2
- depends: D4

교환 JSON에 `candidates`를 더한다. 사실 항목에 필수 `concepts`(0~8개 문자열 목록)를 더한다. 각 항목은 `anyOf`로 이 호출 후보 전체의 `enum`이거나 `^new:` 패턴이다. 후보가 없으면 패턴만 남는다. 프롬프트 규칙: 그 교환의 후보 중 맞는 것을 철자 그대로 쓰고, 맞는 것이 없을 때만 `new:<짧은 이름>`을 쓴다. 이름은 교환의 언어로 쓴다.

### D6. 규칙에 맞지 않는 개념은 그 개념만 버리고 답은 받는다
- by: 사람 (2026-11-27 spec gate O4 답 "그 이름만 버림")
- status: decided
- area: 사실 추출
- basis: X2, I1
- depends: D5

`concepts`가 없거나 목록이 아니면 지금처럼 `FactOutputInvalid`다. 목록 안의 말은 하나씩 본다. 이 호출 후보에도 없고 `new:`로 시작하지도 않는 말, 접두어를 뗀 뒤 개념 규칙에 맞지 않는 말은 버린다. 다른 교환의 후보를 고른 말은 사전 이름이므로 받는다. 8개를 넘으면 앞의 8개만 남긴다. 개념 하나 때문에 사실 전체를 다시 추출하면 같은 답이 다시 나올 가능성이 크다.

### D7. 보내는 말은 모델이 쓴 말이고, 인증 전의 새 말도 보낸다
- by: 사람 (2026-11-27 spec gate O5 답 "둘 다 보냄"), 사람 (옵션1B "fact file keeps the model's own phrase")
- status: decided
- area: 사실 입력
- basis: X8, X9, I1
- depends: D6
- replaces: 2026-11-26-session-facts-v2-input-2:D1

앞 spec의 "개념 태그는 아직 보내지 않는다"를 바꾼다. 후보 이름은 그대로, `new:` 말은 접두어를 떼고 `/2`의 `concepts`에 넣는다. 첨부는 바뀌지 않으므로(X8) 새 말을 빼면 backfill 뒤에 인증한 개념은 그 part에 영영 붙지 않는다. 말을 남겨 두면 나중에 사전이 별칭으로 이어 줄 수 있다. 첨부에서 고른 말과 새 말은 구별되지 않는다.

### D8. 캐시 키에 후보 목록 해시를 넣고 캐시 판을 3으로 올린다
- by: 가정 (brief 가정8)
- status: proposed
- area: 사실 추출
- basis: X3, X18
- depends: D5
- replaces: 2026-11-26-session-facts-v2-input-2:D8

앞 spec의 캐시 판 2를 3으로 바꾼다. 종류를 여섯 값 중 하나로 꼭 답하고 `other`는 보내지 않는다는 앞 spec 규칙은 그대로 둔다. 키는 (추출기, 모델, 판 3, 교환 원문 sha256, 후보 목록 해시)다. 후보 목록 해시는 그 교환 후보를 순서대로 `\n`으로 이은 문자열의 sha256이고, 후보가 없으면 빈 문자열의 해시다. 항목의 사실은 `{"text", "date", "kind", "concepts"}`이고 `concepts`에는 접두어를 뗀 말과 새 말 표시를 함께 둔다. 캐시에서 꺼낸 답도 새 말 목록에 다시 셀 수 있게 하기 위해서다. 모든 교환이 캐시에 있을 때 모델을 올리지 않도록, 교환마다 고른 후보 목록도 `<cache dir>/candidates/`에 둔다. 키는 사전 말, `embedding.json` 내용, 추출기에 넘기는 문장 앞 2000자의 해시다. 지워도 같은 사전이면 같은 후보가 다시 나오므로 사전이 Vault 페이지만으로 정해진다는 조건을 지킨다.

### D9. 새 말은 Graph Home 목록에 세고, 두 part 이상에서 나온 것만 명령으로 제안한다
- by: 사람 (2026-11-27 spec gate O3 답 "2회 이상, 명령 때")
- status: decided
- area: 개념 인증
- basis: X10, X16, I2
- depends: D7

`<graph-home>/concepts/new-phrases.json`에 Vault root별로 말, 나온 part 수, 예시 사실 하나, 제안 상태를 적는다. 대소문자와 앞뒤 공백만 다른 말은 같은 말로 센다. 사전 이름과 같은 말은 세지 않는다. 작업기는 제안하지 않는다. `vg concepts propose`가 `--min-parts`(기본 2) 이상인 말만 묶어 제안한다. 같은 이름이 한 번 나올 때마다 검토 항목이 생기면 대기열이 넘친다.

### D10. 제안은 페이지 하나에 하나이고, 새 개념은 `upsert-page`, 기존 개념은 별칭 `patch-page`다
- by: 사람 (결정필요4), 가정 (brief 가정6)
- status: proposed
- area: 개념 인증
- basis: X13, X14, X16, X17, I3
- depends: D1, D12

묶음 하나가 기존 개념 이름이나 별칭과 가까우면(D12) 그 페이지에 별칭을 더하는 `patch-page`를 낸다. 기존 별칭을 모두 담는다(X14). 아니면 `wiki/concepts/<slug>.md` `upsert-page`를 낸다. 제목은 가장 많이 나온 말, 별칭은 묶음의 나머지, `status: seed`, `owner: agent`, 색인 칸은 `Concepts`, 근거는 그 말이 나온 part 경로다. slug는 `page_slug`로 만든다. `review propose`는 한 장만 받으므로(X16) 묶음마다 한 번 부른다. 항목 종류가 `memory-proposal`이라 `vg review`는 고치지 않는다.

### D11. `vg concepts pilot`은 첨부 없이 최근 part를 추출해 제안까지 만든다
- by: 사람 (옵션1B "pilot extraction on 15 to 20 sessions", 결정필요2), 가정 (brief 가정7)
- status: proposed
- area: 개념 인증
- basis: X1, X15, I3
- depends: D4, D9, D10

`--vault`의 `raw/sessions/` 아래 `vault-session/v2` part 중 `first_turn_at`이 최근인 `--parts`개(기본 20)를 작업기와 같은 추출, 후보, 캐시로 돌린다. `vg facts`가 꺼져 있어도 돈다. 새 말을 목록에 세고, 끝나면 `--min-parts 1`로 D9의 제안을 낸다. 시범은 사람이 보라고 돌리기 때문이다. `--extractor`(기본은 facts 설정)가 `llama-server`면 claude로 넘어가지 않는다.

### D12. 새 말은 임베딩 코사인 0.85 이상이면 한 묶음으로 본다
- by: 가정 (brief 가정7 "cluster near-duplicate phrases by embedding")
- status: proposed
- area: 개념 인증
- basis: X20
- depends: D4

말을 나온 part 수가 많은 순으로 보면서, 기존 묶음 대표와 코사인 0.85 이상이면 그 묶음에 넣고 아니면 새 묶음을 만든다. 기존 개념 이름이나 별칭과 0.85 이상이면 그 개념 묶음이 된다. 0.85는 시작 값이고 시범 결과로 고친다. 묶음은 제안 재료일 뿐이고 사람이 수락할 때 정해진다.

### D13. 릴리즈와 PR 없이 현재 branch에 commit만 한다
- by: 사람 (brief "no PR until asked; no release; no new branch/worktree without asking")
- status: decided
- area: global

작업은 `feat/jh/memory-followups` branch에 commit으로만 남긴다. 새 branch, 버전 태그, 배포, PR은 만들지 않는다.

### D14. 사전이 비거나 모델을 못 쓰면 후보 없이 추출하고 새 말은 받는다
- by: 가정 (brief 가정9)
- status: proposed
- area: 사실 추출
- basis: X5, X19
- depends: D4, D5

후보가 없는 교환도 schema의 `concepts`는 `new:` 패턴만으로 받는다. 모델 파일이 없거나 적재, 임베딩이 실패하면 그 Vault는 그 실행 동안 후보 없이 간다. 로그에 한 줄을 남기고 job은 계속한다. 모델은 내려받지 않는다.

### D15. 캐시에 없는 교환은 글자 예산에 맞춰 여러 번 나눠 추출한다
- by: 사람 (2026-11-27 시범 뒤 답 "나눠 보냄")
- status: decided
- area: 사실 추출
- basis: X1, D5

part 하나의 캐시 없는 교환을 한 호출에 모두 넣지 않는다. 교환 순서대로 묶되, 한 호출에 들어가는 교환의 추출기 문장 글자 수 합이 `MAX_CALL_CHARS`(24,000자)를 넘지 않게 한다. 한국어는 글자 하나가 토큰 하나에 가깝기 때문에, 이 예산이면 후보와 규칙을 더해도 32k 토큰 문맥에 들어간다. 교환 하나가 혼자 예산을 넘으면 그 교환의 추출기 문장은 앞 24,000자만 보낸다. 캐시 키는 지금처럼 교환 원문 해시이므로 바뀌지 않는다. 묶음마다 답을 받는 즉시 그 묶음의 교환을 캐시에 넣는다. 그래서 뒤 묶음이 실패해도 앞 묶음은 다시 추출하지 않는다. 묶음 하나가 실패하면 지금처럼 job 전체가 그 이유로 실패한다. 2026-11-27 시범에서 sgp-981-app part 166개 중 42개가 400KB를 넘었고, 33만 토큰짜리 part가 128k 문맥을 넘어 llama-server가 HTTP 400으로 거절했다.

### D16. 번호 모양의 새 개념 말은 받지 않는다
- by: 사람 (2026-11-27 시범 뒤 답 "번호는 뺌")
- status: decided
- area: 사실 추출
- basis: D6, D7

프롬프트 규칙에 "티켓·PR·이슈·노드 번호, spec 항목 코드(T1, VS-03 같은 것), 파일 이름, commit 해시는 개념이 아니다"를 더한다. `new:` 말 중 번호 모양인 것은 그 말만 버린다. 번호 모양이란 `#` 뒤 숫자(`PR #121`), 대문자 접두어와 하이픈 뒤 숫자(`APPS-2536`, `VS-03`), 영문자 하나나 둘 뒤 숫자만 있는 말(`T1`), 숫자 덩어리와 `:`로 된 말(`3343:7024`), 파일 확장자로 끝나는 말(`verify.sh`, `x.md`), 7자 이상 16진수 덩어리를 담은 말이다. 후보 이름은 Vault 페이지에서 온 이름이므로 이 규칙을 적용하지 않는다. 시범 part 7개의 새 말 42개 중 절반가량이 이런 번호였다.

## 6. Failure and boundary behavior

### F1. Vault에 개념 페이지도 별칭도 없다
- basis: D14, D2

사전이 비므로 모델을 올리지 않는다. 모든 교환이 빈 후보로 추출되고 `new:` 말만 나온다.

### F2. 임베딩 모델 파일이 없거나 적재, 임베딩이 실패한다
- basis: D14, D4, I6

그 Vault는 그 실행 동안 후보 없이 추출한다. 후보 목록 해시는 빈 목록의 해시라 캐시도 그 키로 남는다. 다음 실행에서 모델이 되면 후보가 생기고 그 교환은 다시 추출된다.

### F3. 모델이 후보에도 없고 `new:`로 시작하지도 않는 말을 답한다
- basis: D6

claude `--json-schema`가 `anyOf`를 지키지 않을 때 생긴다. 그 말만 버린다.

### F4. `new:` 뒤가 비었거나 64자를 넘거나 쉼표, 제어 문자를 담는다
- basis: D6, I1

그 말만 버린다. 잘라서 쓰지 않는다.

### F5. 한 사실의 개념이 8개를 넘거나 대소문자만 다른 중복이 있다
- basis: D6, I1

처음 나온 것부터 중복 없이 8개만 남긴다.

### F6. `new:` 말이 사전 이름이나 별칭과 대소문자만 다르다
- basis: D7, D9

모델이 쓴 말 그대로 보내고 새 말 목록에는 세지 않는다.

### F7. Vault가 `/2`를 `bad_concept`로 거부한다
- basis: D7, I1, 2026-11-26-session-facts-v2-input-2:D11

앞 spec 규칙대로 같은 사실을 `/1`로 한 번 더 보낸다. 작업기가 규칙을 미리 지키므로(I1) 버그일 때만 생긴다.

### F8. 개념 페이지가 수락되어 사전이 바뀐다
- basis: D8, I5

후보가 바뀐 교환은 캐시가 빗나가 다시 추출된다. 이미 쓴 첨부는 바뀌지 않는다.

### F9. 개념 페이지 제목이 개념 규칙에 맞지 않거나 두 페이지가 같은 이름을 쓴다
- basis: D2

제목이 맞지 않으면 맞는 첫 별칭을 이름으로 쓰고, 없으면 그 페이지를 뺀다. 같은 이름(대소문자 무시)은 개념 페이지가 먼저, 그다음 경로 순으로 처음 것만 남긴다.

### F10. 시범에서 llama-server가 응답하지 않는다
- basis: D11

`--extractor llama-server`면 claude로 넘어가지 않고 "llama-server를 켜고 다시 실행" 안내와 함께 1로 끝낸다. 끝난 part의 캐시와 새 말 목록은 남는다.

### F11. 같은 묶음의 제안이 이미 대기 중이거나 거절됐다
- basis: D9, D10

목록에 적어 둔 검토 경로의 상태가 `pending`이면 다시 내지 않는다. `rejected`면 그 말들을 거절로 적고 다시 내지 않는다. 같은 날 같은 초안은 Vault도 거절한다.

### F12. 별칭 `patch-page`를 수락하기 전에 개념 페이지가 바뀌었다
- basis: D10

Vault가 `target-changed`로 거절하고 `vg review`가 지금처럼 "거절하고 다시 제안" 안내를 보인다. 다음 `vg concepts propose`가 바뀐 별칭을 담아 새로 낸다.

### F13. 새 말 목록 파일이 깨졌거나 쓸 수 없다
- basis: D9, I6

작업기는 빈 목록으로 보고 경고 한 줄을 남긴 뒤 새로 쓴다. 쓰기가 실패해도 job은 끝난다.

### F14. 교환 하나가 글자 예산보다 길다
- basis: D15

그 교환만 따로 한 호출로 보내고 추출기 문장은 앞 24,000자만 넣는다. 뒷부분의 사실은 얻지 못한다.

## 7. What could be wrong

### R1. llama-server가 큰 `enum`과 `anyOf` schema를 느리게 처리하거나 거절할 수 있다
- basis: D5, D6, X2

후보 전체 `enum`은 한 part에서 수백 개가 될 수 있다. llama-server의 `json_schema` 문법 변환이 이 크기에서 얼마나 걸리는지, `anyOf`와 `pattern`을 함께 받는지 돌려 보지 않았다. 안 되면 `enum`을 빼고 문자열만 받게 하고 D6의 거르기에 맡겨야 한다.

### R2. claude `--json-schema`가 `anyOf`나 `pattern`을 지키지 않을 수 있다
- basis: D5, D6

claude CLI가 이 schema를 어디까지 강제하는지 확인하지 않았다. 지키지 않아도 D6이 말 단위로 거르므로 사실은 남지만 버려지는 개념이 늘 수 있다.

### R3. 작업기 메모리가 1GB 넘게 늘어난다
- basis: D4, X19, X20

X20의 1.1GB는 `cpu_mem_arena=False`로 잰 값이다. 작업기는 hook이 띄우는 분리 프로세스이고 llama-server와 같은 기계에서 돈다. 긴 교환 수백 개를 한 번에 임베딩할 때의 최대치는 재지 않았다.

### R4. 씨앗이 얇아 후보가 쓸모없고 대부분 새 말이 될 수 있다
- basis: D2, X11, X12

씨앗 대부분은 결정 페이지의 한국어 질문 말투 별칭이다. 시범 전까지는 후보가 교환 내용과 맞지 않을 수 있고, 그동안 나오는 태그는 거의 새 말이다.

### R5. 묶음 기준 0.85가 맞는지 모른다
- basis: D12, X20

한국어와 영어가 섞인 짧은 이름에서 arctic-m 코사인 분포를 재지 않았다. 너무 낮으면 다른 개념이 한 페이지로 묶이고, 너무 높으면 같은 개념이 여러 제안으로 나온다.

### R6. 새 개념 페이지가 Vault 검사를 통과하지 못할 수 있다
- basis: D10, X13, X16

한글 slug 파일 이름, 근거 줄 형식, `source_count`와 출처 수준 검사를 실제 `review propose`로 돌려 보지 않았다. 걸리면 제안이 거절되고 명령이 그 메시지를 보여 준다.

### R7. 작은 모델이 후보를 엉뚱하게 고르고, 그 말이 첨부에 영원히 남는다
- basis: D7

qwen3 같은 llama-server 모델이 20개 중 맞는 것을 얼마나 고르는지 재지 않았다. 틀린 태그도 바뀌지 않는다.

### R8. 템플릿 개념 세 쪽이 후보로 자주 끼어들 수 있다
- basis: D2, X17

`compiled-knowledge` 같은 Vault 운영 개념이 모든 Vault 사전에 들어간다. 세션 내용과 거리가 멀어 순위에서 밀릴 것으로 보지만 확인하지 않았다.

### R9. 설치된 Vault가 `/2`를 거부하는 동안에는 개념 태그가 첨부에 남지 않는다
- basis: X15, 2026-11-26-session-facts-v2-input-2:D2

후속5 릴리즈 전에는 `/2`가 `/1`로 다시 나가 개념 태그가 빠진다. 사실 추출이 꺼져 있어 지금 당장 잃는 part는 없다.

## 8. Acceptance criteria

### A1. 시험 Vault에서 사전이 개념 페이지와 별칭으로 만들어진다
- covers: D1, D2, F9
- check: tests/test_concept_dictionary.py
- evidence: tests/test_concept_dictionary.py: test_dictionary_uses_concept_pages_and_other_page_aliases, test_concept_page_without_valid_title_or_alias_is_left_out, test_name_clash_keeps_concept_page_then_path_order

임시 Vault에 개념 페이지 셋(보통, 70자 제목, `retired`), 별칭 둘인 결정 페이지, 별칭 있는 `map` 페이지를 둔다. 사전에는 개념 두 쪽(70자 제목 쪽은 첫 별칭이 이름)과 결정 별칭 둘만 있다. 쉼표 든 별칭, 결정 제목, `map` 별칭, `retired` 개념은 없다. 이름이 겹치면 개념 페이지 것만 남는다.

### A2. Graph Home을 비워도 같은 사전과 후보가 나온다
- covers: D3, I2
- check: tests/test_concept_dictionary.py, tests/test_concept_candidates.py
- evidence: tests/test_concept_dictionary.py: test_same_vault_gives_same_dictionary_and_graph_home_files_do_not_change_it, tests/test_concept_candidates.py: test_a2_same_candidates_after_graph_home_is_removed

같은 Vault로 두 번 사전을 읽으면 이름, 별칭, 순서가 같다. `new-phrases.json`에 말을 적어 두어도 사전은 바뀌지 않는다. Graph Home 폴더를 지우고 다시 후보를 골라도 같은 후보가 나온다.

### A3. 후보는 임베딩 순위 20개이고 모델은 필요할 때 한 번만 올린다
- covers: D4, I4
- check: tests/test_concept_candidates.py, tests/test_fact_worker.py
- evidence: tests/test_concept_candidates.py: test_a3_twenty_nearest_by_best_of_name_and_alias, test_query_is_first_2000_characters_of_text, test_a3_i4_module_imports_no_extractor_or_llm_module, tests/test_fact_worker.py: test_a3_two_jobs_build_the_backend_once_and_each_exchange_gets_its_nearest_concepts

가짜 임베딩 backend와 사전 30개로 돌린다. 교환마다 이름과 별칭 중 최고 코사인 순 20개가 나오고 query는 `extractor_text` 앞 2000자다. job 둘에 backend는 한 번 만들어지고, 모두 캐시에 있으면 만들지 않는다. `concept_candidates.py`는 추출기 모듈을 import하지 않는다.

### A4. 사전이 비거나 모델이 없어도 job은 끝나고 새 말은 나간다
- covers: D14, I6, F1, F2
- check: tests/test_fact_worker.py
- evidence: tests/test_fact_worker.py: test_a4_empty_dictionary_loads_no_model_and_new_phrases_still_go_out, test_a4_a_failing_model_or_dictionary_extracts_without_candidates

개념 페이지와 별칭이 없는 Vault, 모델 적재가 예외를 내는 backend, 두 경우로 job을 돌린다. 둘 다 `written`으로 끝나고 실패 기록이 없다. 추출기가 받은 교환의 `candidates`는 비어 있고, 가짜 추출기가 답한 `new:세션 사실`은 `/2`에 `세션 사실`로 나간다.

### A5. 프롬프트가 교환마다 후보를 주고 schema가 호출마다 만들어진다
- covers: D5
- check: tests/test_fact_extractors.py
- evidence: tests/test_fact_extractors.py: test_facts_schema_offers_the_candidates_or_a_new_phrase, test_facts_schema_without_candidates_has_only_the_new_pattern, test_prompt_gives_each_exchange_its_candidates_and_the_concept_rules, test_claude_command_carries_the_schema_of_its_call, test_llama_request_carries_the_schema_of_its_call

`facts_schema(["a", "b"])`의 사실 항목 필수 키에 `concepts`가 있고, 최대 8개, 항목은 `enum ["a", "b"]`와 `^new:` 패턴의 `anyOf`다. 빈 후보면 패턴만 있다. 프롬프트의 교환 JSON에 `candidates`가 있다. claude 명령 줄과 llama 요청 본문에 그 호출의 schema가 들어간다.

### A6. 규칙에 맞지 않는 개념은 그 말만 빠진다
- covers: D6, I1, F3, F4, F5
- check: tests/test_fact_extractors.py
- evidence: tests/test_fact_extractors.py: test_only_the_bad_concepts_are_dropped, test_concepts_keep_the_first_eight_distinct, test_fact_without_concepts_is_invalid

답에 후보 이름, 다른 교환의 후보, 후보에 없는 말, 빈 `new:`, 65자 새 말, 쉼표 든 말, 대소문자만 다른 중복, 10개 목록을 넣는다. 앞의 두 종류와 규칙에 맞는 새 말만 중복 없이 최대 8개 남고, 모두 `valid_concept`를 통과한다. `concepts`가 없는 사실은 `FactOutputInvalid`다.

### A7. `/2` 입력이 모델의 말을 담고 `/1`로 다시 보낼 때는 빠진다
- covers: D7, I1, F6, F7
- check: tests/test_fact_worker.py
- evidence: tests/test_fact_worker.py: test_a7_concepts_go_out_in_the_models_words_and_resend_as_input_1_drops_them

가짜 추출기가 후보 이름 하나와 `new:` 말 하나를 답하면 `/2` 사실의 `concepts`는 그 이름과 접두어를 뗀 말이다. 사전 이름과 대소문자만 다른 `new:` 말은 그대로 나가고 새 말 목록에 없다. Vault가 `bad_concept`로 거부하면 같은 사실이 `concepts` 없는 `/1`로 다시 나간다.

### A8. 캐시 판이 3이고 후보가 바뀌면 다시 추출한다
- covers: D8, I5, F8
- check: tests/test_fact_worker.py
- evidence: tests/test_fact_worker.py: test_a8_cache_is_version_3_holds_kind_and_concepts_and_a_version_2_entry_is_extracted_again, test_a8_the_same_exchange_again_reuses_the_cache_until_the_candidates_change

`FACT_SCHEMA_VERSION`이 3이다. 같은 교환을 두 번 돌리면 두 번째는 추출기를 부르지 않고 같은 `concepts`를 보낸다. 사이에 개념 페이지를 하나 더해 후보가 바뀌면 다시 부른다. 판 2 항목만 있는 캐시에서도 다시 부른다.

### A9. 새 말은 Vault별로 part 수가 세어진다
- covers: D9, F13
- check: tests/test_concept_phrases.py
- evidence: tests/test_concept_phrases.py: test_a9_case_and_space_variants_count_as_one_phrase_per_part, test_a9_other_vault_counts_separately, test_a9_broken_file_reads_empty_with_one_warning_and_is_rewritten, test_a9_write_failure_does_not_raise

한 Vault의 part 셋에서 `Session 사실`, `session 사실 `, ` SESSION 사실`이 나오면 한 말로 part 3이 된다. 다른 Vault의 같은 말은 따로 센다. 깨진 파일은 빈 목록으로 보고 다시 쓴다. 쓰기 권한이 없어도 job은 끝난다.

### A10. 제안은 기준 이상인 묶음마다 하나씩, 새 개념과 별칭 더하기로 나간다
- covers: D9, D10, D12, F11
- check: tests/test_concept_proposals.py
- evidence: tests/test_concept_proposals.py: test_groups_become_one_upsert_or_alias_patch_each, test_pending_rows_whose_review_item_was_accepted_are_marked_and_not_sent

가짜 propose 실행기와 가짜 임베딩으로 돌린다. part 1개인 말은 제안되지 않는다. 가까운 두 말은 `upsert-page` 하나(제목은 더 많이 나온 말)가 되고, 기존 개념과 가까운 말은 기존 별칭을 모두 담은 `patch-page`가 된다. 초안마다 실행기가 한 번 불리고, `pending`, `rejected` 묶음은 다시 내지 않는다.

### A11. 시범은 첨부 없이 돌고 llama-server가 없으면 멈춘다
- covers: D11, I3, F10
- check: tests/test_concept_commands.py
- evidence: tests/test_concept_commands.py: test_pilot_extracts_the_20_most_recent_v2_parts_and_writes_only_a_review_item, test_pilot_with_llama_server_not_answering_stops_without_calling_claude

v2 part 25개 중 최근 20개만 가짜 추출기에 간다. attach 실행기는 불리지 않고, Vault에 새 파일은 검토 항목뿐이다. 응답 없는 llama-server endpoint면 claude를 부르지 않고 1로 끝난다.

### A12. `vg review`가 개념 제안을 보이고 수락하면 개념 페이지가 생긴다
- covers: D10, F12
- check: 수동: vault-builder main 도구를 넣은 임시 Vault에서 `vg concepts propose`를 돌린 뒤 `vg review list`와 `vg review accept`를 실행한다
- evidence: 수동: vault-builder main 도구를 넣은 임시 Vault에서 `vg concepts propose`를 돌린 뒤 `vg review list`와 `vg review accept`를 실행하고, 별칭 제안을 낸 뒤 페이지를 고치고 수락해 `target-changed` 안내를 확인한다

목록에 개념 제안이 나오고, 수락하면 `wiki/concepts/<slug>.md`가 `aliases`와 함께 생기며 색인 `## Concepts`에 줄이 붙는다. 별칭 제안을 낸 뒤 그 페이지를 손으로 고치고 수락하면 `target-changed` 안내가 나온다.

### A13. 저장소 전체 검증이 통과한다
- covers: D1, D2, D3, D4, D5, D6, D7, D8, D9, D10, D11, D12, D14
- check: 수동: 저장소의 전체 검증(lint, type check, 전체 테스트)을 실행한다
- evidence: bake-verify.log (`.git/worktrees/feat-jh-memory-followups/bake-verify.log`, 13:39, HEAD b7cbe07 뒤): `4326 passed, 22 skipped, 1 warning in 190.33s (0:03:10)`, 8d2ed99에서 직접 돌린 `uv run ruff check src tests`: `All checks passed!`, `uv run mypy src`: `Success: no issues found in 290 source files` (b7cbe07은 spec만 바꿨다)

lint, type check, 전체 테스트가 모두 통과한다.

### A14. sgp-981-app 시범이 llama-server로만 돌고 검토 항목만 남긴다
- covers: D4, D11, I3
- check: 수동: llama-server를 켜고 `vg concepts pilot --vault sgp-981-app --extractor llama-server`를 실행한다
- evidence: 수동: llama-server를 켜고 `vg concepts pilot --vault sgp-981-app --extractor llama-server`를 실행해 Vault git status, 최대 RSS, 걸린 시간, 묶음별 말 목록을 적는다

claude를 부르지 않고 20 part를 추출한다. Vault git status에는 `scratch/review/` 항목만 새로 생긴다. 프로세스 최대 RSS, 걸린 시간, 묶음별 말 목록을 적어 메모리 위험과 묶음 기준을 확인한다.

### A15. 릴리즈와 PR이 없다
- covers: D13
- check: 수동: 작업이 끝난 뒤 새 버전 태그, 새 branch, 이 branch의 PR이 없는지 본다
- evidence: 수동: 작업이 끝난 뒤 새 버전 태그, 새 branch, 이 branch의 PR이 없는지 본다

새 태그, branch, PR이 없다.

### A16. 큰 part는 예산에 맞춰 나눠 추출하고 묶음마다 캐시에 남는다
- covers: D15, F14
- check: tests/test_fact_worker.py
- evidence:

글자 수가 예산의 2.5배인 교환들로 된 part를 돌리면 추출기가 여러 번 불리고, 호출마다 문장 글자 수 합이 24,000자 이하다. 예산보다 긴 교환 하나는 혼자 불리고 문장이 24,000자로 잘린다. 둘째 묶음에서 추출기가 실패하면 job은 실패하지만 첫 묶음 교환은 캐시에 있어, 다음 실행에서 둘째 묶음부터 부른다.

### A17. 번호 모양 새 말은 빠지고 프롬프트가 번호를 개념이 아니라고 말한다
- covers: D16
- check: tests/test_fact_extractors.py
- evidence:

답의 `new:PR #121`, `new:APPS-2536`, `new:T1`, `new:VS-03`, `new:Figma 노드 3343:7024`, `new:verify.sh`, `new:a1b2c3d4e5`는 빠지고 `new:공용 컴포넌트`, `new:CI 가속`은 남는다. 같은 모양의 후보 이름은 남는다. 프롬프트에 번호 규칙 문장이 있다.

## 9. Open decisions

### O1. 인증한 개념을 wiki 개념 페이지에 둘까?
- decides: D1

답(2026-11-27): "개념 페이지". 추천대로다.

배경: 옵션1B 문구는 "별칭 표는 고칠 수 있는 사전에 둔다"이고, 결정필요4 답은 "인증한 별칭은 wiki 개념 페이지의 `aliases`에 둔다"이다. 두 Vault에는 템플릿 개념 세 쪽만 있다.

추천: `wiki/concepts/*.md` 페이지 하나가 개념 하나다. Vault가 이미 이 페이지를 검사하고, `vg review`가 고치지 않고도 이 페이지 제안을 받는다. 사람이 직접 고칠 사전은 페이지 frontmatter다.

이 답으로 바뀌는 것: 개념마다 페이지가 하나씩 생겨 wiki 색인 `## Concepts`가 길어진다. 다른 답은 Vault에 사전 파일 하나(예: `wiki/concepts.yaml`)를 두는 것이다. 한눈에 고치기 쉽지만 Vault 검사와 검토 대기열이 그 파일을 모르므로 vault-builder를 바꿔야 한다.

### O2. 후보를 고를 때 어떤 모델을 쓸까?
- decides: D4

답(2026-11-27): "arctic-m". 추천대로다.

배경: 사용자는 "임베딩으로 가까운 20개"라고 했다. 설정된 arctic-m은 교환 하나에 약 83ms, 이름 300개에 1.3초, 최대 메모리 약 1.1GB를 썼다(`research/vault-data.md`의 2026-11-27 측정. D4가 근거로 인용한다). e5-small은 이 컴퓨터에 없어 재지 못했다.

추천: 설정된 임베딩 모델(arctic-m)을 쓴다. 한국어 질문과 영어 이름 사이 순위가 가장 낫다고 잰 모델이고, 모델을 더 받지 않는다. part 하나의 추출(약 14초)에 비하면 몇 초는 작다.

이 답으로 바뀌는 것: 작업기가 추출 중 약 1GB를 더 쓴다. 다른 답: 제목과 별칭 글자 겹침만 보기(결정필요3의 hook 방식, 모델은 없지만 한국어 교환에 영어 이름이 거의 걸리지 않는다), e5-small 고정(메모리는 줄지만 135MB를 더 받고 순위 품질을 재지 않았다).

### O3. 새 개념 말을 언제 검토로 보낼까?
- decides: D9

답(2026-11-27): "2회 이상, 명령 때". 추천대로다.

배경: 모델이 `new:`로 낸 말은 part마다 나온다. 한 번씩 바로 제안하면 검토 대기열에 비슷한 항목이 쌓인다.

추천: 두 part 이상에서 나온 말만, 사람이 `vg concepts propose`를 돌릴 때 묶어서 낸다. 한 번 나온 우연한 말이 대기열을 채우지 않는다.

이 답으로 바뀌는 것: 사람이 명령을 돌려야 제안이 생기고, 한 번만 나온 개념은 시범 외에는 제안되지 않는다. 다른 답: 나올 때마다 바로 제안(놓치는 말은 없지만 대기열이 넘친다), 시범 때만 제안(가장 조용하지만 시범 뒤 새 개념은 쌓이기만 한다).

### O4. 답에 틀린 개념이 섞이면 어떻게 할까?
- decides: D6

답(2026-11-27): "그 이름만 버림". 추천대로다.

배경: 지금은 답의 어느 칸이든 틀리면 답 전체를 버리고 30분 뒤 다시 추출한다. 개념은 schema로 묶어도 claude가 지키는지 모른다.

추천: 틀린 개념만 버리고 나머지 사실과 개념은 받는다. 개념은 덤이고, 같은 입력으로 다시 물어도 같은 실수가 나올 가능성이 크다.

이 답으로 바뀌는 것: 틀린 말은 조용히 빠지고 job은 끝난다. 다른 답은 답 전체를 버리는 것이다. 개념이 늘 규칙대로 나오지만 한 말 때문에 part 전체가 계속 다시 추출되고, claude면 사용량도 든다.

### O5. 인증 전의 새 말도 사실에 붙여 보낼까?
- decides: D7

답(2026-11-27): "둘 다 보냄". 추천대로다.

배경: 첨부는 한 번 쓰면 바뀌지 않고 backfill은 한 번만 돈다. 옵션1B 문구는 "사실 파일에는 모델이 쓴 말을 그대로 둔다"이다.

추천: 후보에서 고른 이름과 `new:` 말(접두어를 뗀 것)을 모두 보낸다. 나중에 그 말을 개념 페이지 별칭으로 인증하면 이미 쓴 첨부도 개념에 이어진다.

이 답으로 바뀌는 것: 첨부에 인증 안 된 말이 섞여 키워드 검색에 걸린다. 첨부만 보고는 고른 이름과 새 말을 구별할 수 없다. 다른 답은 후보 이름만 보내는 것이다. 첨부가 깔끔하지만 backfill 때 사전에 없던 개념은 그 part에 영영 붙지 않는다.
