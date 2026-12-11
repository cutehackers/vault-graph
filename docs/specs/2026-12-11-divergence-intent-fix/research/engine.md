# engine/ 사실 (HEAD 85110fb)

### X1. 개념 이름은 접은 이름이 용어 이름이나 별칭과 같을 때만 용어에 맞는다
- source: engine/crates/vg-verify/src/intent.rs:136-163@85110fb, engine/crates/vg-verify/src/lookup.rs:58-63@85110fb

`find_term`은 이름을 소문자로 바꾸고 `-`와 `_`를 공백으로 접은 뒤, 용어 이름과 별칭 중 같은 것을 찾는다. 없으면 M 블록 확인은 `NoTerm`, 종류가 없으면 `NoKind`로 unchecked다. `fold_text`는 vg-verify 안에만 있다.

### X2. 정리 목록은 틀 무리 안에서 from, to 순으로만 줄을 세우고 개념 제목 줄이 없다
- source: engine/crates/vg-verify/src/new_link_review.rs:43-74@85110fb, engine/crates/vg-verify/src/new_link_review.rs:108-128@85110fb, engine/crates/vg-cli/src/new_links.rs:394-446@85110fb

`judge_frame`은 두 끝 중 하나라도 `find_term`이 못 찾으면 "no term is named X"를 까닭으로 `Unchecked`를 낸다. `number_groups`는 (무리, from, to)로 정렬하고 번호를 1부터 잇는다. `format_review`는 무리 이름 한 줄 다음에 번호 줄만 찍는다.

### X3. 이 저장소의 복제본에서 새 연결 다섯 개가 모두 "Frame not checked"였다
- source: 브리프 발견1 (메인 세션이 이 저장소의 복제본에서 vg new-links를 돌려 잰 값)

다섯 줄의 까닭은 모두 "no term is named X"였다. 개념 지도의 이름이 용어와 다른 말이기 때문이다. 같은 까닭으로 M 블록의 틀 확인도 unchecked였다. 이 값은 다시 재지 않았다.

### X4. 일괄 목록은 종류, 관계 정의, 종류 선택 세 가지 제안만 담고, 승인이 기본이다
- source: engine/crates/vg-model/src/state.rs:74-126@85110fb, engine/crates/vg-build/src/review.rs:226-356@85110fb, engine/docs/decisions/0040-batch-review-by-the-users-words.md:5-16@85110fb

`list_batch`는 `proposed/`의 제안 중 `is_in_a_batch`인 것만 종류, 관계 정의, 그 밖 순으로 세운다. 보인 id는 `cache/batch.json`에 남는다. `approve_batch`는 `except` 번호를 거절하고 나머지를 승인하며, `choose`는 번호마다 종류 하나를 받는다. 거절한 항목은 다시 제안되지 않는다.

### X5. 별칭을 더하거나 용어를 만드는 보정은 없고, 빌드는 이미 있는 용어를 덮지 않는다
- source: engine/crates/vg-build/src/correct.rs:47-112@85110fb, engine/crates/vg-build/src/correct.rs:698-726@85110fb, engine/crates/vg-build/src/correct.rs:1018-1039@85110fb, engine/crates/vg-build/src/pipeline.rs:273-353@85110fb

보정 종류 열여섯에 별칭 추가와 용어 추가가 없다. 별칭은 이름 바꾸기와 합치기가 옛 이름을 남길 때만 생긴다. 빌드는 새 이름의 용어만 publish하므로 저장된 별칭은 남는다. `undo`는 판단 줄을 쓸 뿐 용어 파일을 되돌리지 않는다.

### X6. vg verify는 실패 수를 세어 exit code를 정하고 아무 파일도 쓰지 않는다
- source: engine/crates/vg-cli/src/gitflow.rs:321-384@85110fb, engine/ARCHITECTURE.md:191@85110fb

온톨로지 점검의 실패와 Intent layer의 실패를 더해 0이 아니면 exit 1이다. ARCHITECTURE는 "writes nothing"이라고 적는다.

### X7. Stop hook은 세션의 첫 Stop에서 검증 여부와 상관없이 새 연결 목록을 보인다
- source: engine/crates/vg-cli/src/hooks.rs:925-989@85110fb

`tell_the_new_links`는 세션 표시가 없으면 목록을 계산하고, 줄이 있으면 표시를 남기고 글을 낸다. 코드가 검증을 통과했는지는 보지 않는다.

### X8. 스펙에 추가의 초안은 한 줄 글이고, SpecBlock은 id, kind, title, text, file, line, hash, fields를 모두 요구한다
- source: engine/crates/vg-cli/src/new_links.rs:448-512@85110fb, engine/crates/vg-model/src/intent.rs:87-119@85110fb, engine/docs/schema/spec-export.schema.json:43-93@85110fb

`draft_spec_block`은 "M block draft: from: …, rel: …, to: …, at: …" 글을 돌려준다. rel은 맞는 관계 정의 이름이 하나일 때만 채운다. SpecBlock의 schema는 여덟 필드를 required로 둔다.

### X9. vg-build는 vg-verify를 테스트에서만 쓴다
- source: engine/crates/vg-build/Cargo.toml:12-27@85110fb

`[dependencies]`에 vg-verify가 없고 `[dev-dependencies]`에만 있다. 그래서 vg-build의 일괄 목록은 vg-verify의 `find_term`을 부를 수 없다.
