# 파일 hook과 찾기 비용

모든 참조는 engine/ 기준이고 commit e8c3ff4에서 읽었다. 브리프가 적은 행 번호와 다른 곳은 실제로 읽은 행 번호를 적었다.

### X4. 파일 hook은 온톨로지 전체를 읽은 뒤에야 세션당 한 번 확인을 한다
- source: engine/crates/vg-cli/src/hooks.rs:472-504 @e8c3ff4

`tell_about_the_file`은 경로를 꺼낸 뒤 `store.load()`로 온톨로지 전체를 파싱한다. 이어서 `read_vault_pages`와 `look_up_for_a_path`를 부른다. 찾은 것이 있을 때만 term ID 묶음의 hash를 key로 `mark_once`를 부른다. 그래서 이미 건넨 묶음이어도, 건넬 것이 없어도 전체 파싱 비용을 낸다. 브리프는 이 함수를 516-546행으로 적었지만 같은 commit에서 실제 위치는 472행부터다.

### X5. 경로와 항목의 연결은 경로 안에 term 이름이 있는지로 정한다
- source: engine/crates/vg-verify/src/lookup.rs:58-67, 70-176, 178-180, 205-218 @e8c3ff4

`look_up`은 경로를 접는다(소문자로 바꾸고 `-`, `_`를 공백으로). 모든 term의 모든 이름을 긴 것부터 훑어 경로에 있으면 그 term을 찾은 것으로 하고, 찾은 이름 자리는 가린다. `look_up_for_a_path`는 찾은 이름이 모두 소문자 한 단어(`is_one_plain_word`)면 빈 결과를 낸다.

### X6. 찾기 결과는 찾은 term 묶음 전체에 기대어 계산된다
- source: engine/crates/vg-verify/src/lookup.rs:96-175 @e8c3ff4

결과의 사실은 세 갈래다. 찾은 term이 주어나 목적어인 사실, triple이 없고 문장에 찾은 이름이 있는 사실, 한 단계 건너 이웃 term에 걸린 사실이다. 앞 두 갈래는 찾은 이름의 가장 긴 길이로 무게를 매겨 정렬한다. 대체된 사실은 뺀다. 규칙은 문장에 찾은 이름이 있으면 들어간다. Vault 페이지는 찾은 term과 몇 개 이어졌는지로 점수를 매겨 정렬한다. 그래서 term 하나씩 미리 계산한 결과를 그냥 이어 붙이면 같은 결과가 나오지 않는다.

### X7. 겹치는 두 답(conflict)을 고르려면 온톨로지 전체가 필요하다
- source: engine/crates/vg-cli/src/graph.rs:270-284 @e8c3ff4

`list_conflicts_about`은 `vg_build::list_conflicts_in(store, ontology)`로 온톨로지 전체의 conflict를 구한 뒤 보여 줄 사실에 걸린 것만 남긴다. 파일 hook의 출력(`format_context`, hooks.rs:308-350)은 이 conflict를 최대 두 개 넣는다.

### X8. 온톨로지 읽기는 원본 다섯 파일과 personal 폴더 하나, 추론 결과를 합친다
- source: engine/crates/vg-store/src/store.rs:97-101, 209-212, 476-508 @e8c3ff4

`Store`는 `personal: Option<PathBuf>` 하나만 가진다. `read_original`은 프로젝트 ontology 폴더와 personal 폴더의 같은 이름 파일을 이어 붙인다. `load`는 terms, actions, rules, facts, frame과 `cache/inferred.ttl`을 파싱한다.

### X9. pre-tool hook은 파일 도구에도 규칙 검사를 먼저 한다
- source: engine/crates/vg-cli/src/hooks.rs:506-518, engine/crates/vg-verify/src/gate.rs:37-55 @e8c3ff4

`handle_pre_tool`은 `check_and_log`로 판정을 먼저 구하고 막히지 않았을 때만 `tell_about_the_file`을 부른다. 판정은 `actions.ttl`을 읽고 맞는 action이 없으면 바로 끝난다(결정 0034). 이 비용과 판정 기록 한 줄 쓰기는 파일을 열 때마다 든다.

### X10. 세션당 한 번은 sessions 폴더에 표시 파일을 만들어 지킨다
- source: engine/crates/vg-store/src/store.rs:240-253 @e8c3ff4

`mark_once`는 `sessions/<세션>.<key>` 파일을 `create_new`로 만든다. 처음이면 참, 이미 있으면 거짓이다. 파일 하나를 만드는 비용뿐이다.

### X11. cache 폴더 쓰기는 잠금을 잡고 통째로 바꿔 쓴다
- source: engine/crates/vg-store/src/store.rs:712-735, 37-38, 410-423 @e8c3ff4

`write_cache`는 `.vg/.lock`을 잡고 임시 파일에 쓴 뒤 이름을 바꾼다. 잠금은 최대 2초 기다리고 못 잡으면 `Busy` 오류를 낸다. `cache/`는 `.vg/.gitignore`에 들어 있어 commit되지 않는다.

### X12. 지금 측정은 Bash 판정만 재고 최악값 300ms를 한계로 둔다
- source: engine/xtask/src/main.rs:78-164 @e8c3ff4

`cargo xtask measure`는 규칙 200개와 term 301개, 사실 300개를 만든다. Bash 호출 세 경우를 각각 30번 재서 중앙값과 최악값을 출력한다. 최악값이 300ms 이상이면 실패한다. 파일 도구 경우는 없다.

### X13. 결정 0034는 프로세스 시작 3.5ms와 전체 파싱 비용을 쟀다
- source: engine/docs/decisions/0034-a-check-reads-only-what-the-call-needs.md

판정 한 번은 규칙 200개에서 4~5ms였고 그중 3.5ms가 프로세스 시작이다. 전체를 읽는 프롬프트 hook은 규칙 5,000개에서 73ms였다. 규칙 200개 옆에 개념과 사실 1만 개를 두면 전체 파싱만으로 82ms였다.
