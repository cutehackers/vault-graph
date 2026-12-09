# vg 엔진이 지금 가진 것

모든 참조는 engine/ 기준이고 commit 9f4c397에서 읽었다.

### X1. frame 확인은 네 가지 판정을 낸다
- source: engine/crates/vg-store/src/ontology.rs:61-67, 171-205 @9f4c397

`check_against_frame`은 triple 하나를 받는다. 주어 term이나 목적어 term에 kind가 없으면 `Unchecked`를 낸다. 같은 이름의 관계 정의가 하나도 없어도 `Unchecked`를 낸다. 주어 kind에서 목적어 kind로 정의가 있으면 `Fits`를 낸다. 반대 방향 정의만 있으면 `Reversed`를 낸다. 같은 이름의 정의는 있지만 두 kind 사이가 아니면 `Undefined`를 낸다. 이 함수는 모델을 부르지 않고 파일도 쓰지 않는다.

### X2. 관계 이름은 Slug로 접어 비교한다
- source: engine/crates/vg-model/src/item.rs:86-90, engine/crates/vg-model/src/ids.rs:16-42 @9f4c397

`normalize_predicate`는 `Slug::make`를 쓴다. Slug는 소문자로 바꾸고, 공백과 `-`, `_`, `/`, `:`를 `-` 하나로 바꾸고, 글자와 숫자와 점이 아닌 것은 버린다. 대문자 자리에서 낱말을 나누지 않는다. 그래서 `runsOn`은 `runson`이 되고 `runs on`은 `runs-on`이 된다. 둘은 같은 관계로 보지 않는다.

### X3. frame의 관계 이름은 모델이 문장에서 뽑은 짧은 영어 동사구다
- source: engine/crates/vg-build/src/extract.rs:23-28 @9f4c397

추출 지시문은 관계 이름을 "uses", "owns", "writes", "runs on" 같은 짧은 동사구로 달라고 한다. 관계 정의는 같은 관계가 같은 kind 쌍 사이에 여러 번 보일 때 제안된다(ARCHITECTURE.md:152). 그래서 frame에 있는 관계 이름은 공백으로 나뉜 소문자 영어가 대부분이다.

### X4. 사실의 대체는 supersedes 필드 하나로 잇는다
- source: engine/crates/vg-model/src/item.rs:99-112, engine/crates/vg-model/src/turtle.rs:132-134, engine/ARCHITECTURE.md:160 @9f4c397

`Fact`는 `supersedes: Option<FactId>`를 가진다. Turtle에는 `vg:supersedes <옛 사실 IRI>`로 쓴다. ARCHITECTURE는 같은 것을 "the fact it replaces"라고 부른다. 대체된 사실은 찾기에서 빠진다. 한 사실은 최대 하나를 대체하고, 순환은 막는다.

### X5. 엔진이 쓰는 항목은 표시 줄 사이에 있고, 다시 쓰면 파일 끝으로 간다
- source: engine/crates/vg-store/src/store.rs:575-597, engine/ARCHITECTURE.md:113 @9f4c397

`put_block`은 같은 IRI의 블록을 지운 뒤 파일 끝에 다시 붙인다. 항목은 `# vg:begin <iri>`와 `# vg:end <iri>` 줄 사이에 있다. 파일 통째 쓰기는 `.vg/.lock`을 잡고 임시 파일에 쓴 뒤 이름을 바꾼다. 그래서 같은 항목 여러 개를 다른 순서로 넣으면 파일의 바이트가 달라진다.

### X6. committed 파일과 personal 파일은 .vg/.gitignore가 가른다
- source: engine/crates/vg-store/src/store.rs:29-45, 460-481, engine/ARCHITECTURE.md:109, 115 @9f4c397

personal로 빠지는 것은 sessions/, cache/, .lock, local.toml, ontology/log/, ontology/proposed/, ontology/held/ 일곱 개다. 그 밖의 ontology/ 아래 파일은 team mode에서 commit된다. solo mode에서는 .gitignore 첫 줄이 `*`라서 .vg/ 전체가 빠진다. ontology/.gitattributes는 `*.ttl merge=union`을 둔다. 이 패턴에는 `/`가 없어서 하위 폴더의 .ttl에도 걸린다.

### X7. 항목 ID는 소문자 Slug이고 96자에서 자른다
- source: engine/crates/vg-model/src/ids.rs:9-48, 121-127 @9f4c397

ID 타입은 모두 Slug를 감싼다. Slug는 96자에서 끊는다. 대문자 블록 ID와 그 소문자 꼴은 같은 Slug가 된다. 이름 공간은 `urn:vg:term:`, `urn:vg:fact:`처럼 종류마다 따로 있다. 스펙 블록을 위한 이름 공간은 아직 없다.

### X8. 데이터 구조는 vg-model에 한 번 정의하고 schema 파일을 만든다
- source: engine/ARCHITECTURE.md:42, engine/xtask/src/main.rs:49-75 @9f4c397

`cargo xtask schema`는 `docs/schema/`에 `graph.schema.json`과 `rules.schema.json`을 쓴다. `cargo xtask ci`는 마지막에 두 파일이 지금 정의와 같은지 확인하고, 다르면 실패한다. 목록에 파일을 더하면 같은 확인을 받는다.

### X9. term 이름 비교는 소문자로 바꾸고 하이픈과 밑줄을 공백으로 본다
- source: engine/crates/vg-verify/src/lookup.rs:58-63 @9f4c397

`fold_text`는 소문자로 바꾸고 `-`와 `_`를 공백으로 바꾼다. 찾기와 파일 hook이 이 규칙을 쓴다. 이 함수는 vg-verify 안에서만 보인다(`pub(crate)`).

### X10. 관계 정의 추가는 한 문장 승인 목록으로 받는다
- source: engine/ARCHITECTURE.md:152-156 @9f4c397

제안된 kind, 관계 정의, 엇갈린 판단은 번호 붙은 한 목록이 된다. `vg review`가 보여 주고 `vg review approve --all`이 정한다. 대화에서는 사람이 최근 프롬프트에 쓴 말이 있어야 받아들인다(결정 0040). 답하지 않은 목록은 아무것도 막지 않는다.

### X11. 더 높은 형식 번호를 만나면 읽지 않는다
- source: engine/crates/vg-store/src/store.rs:552-564, engine/ARCHITECTURE.md:115 @9f4c397

`check_format`은 ontology/format의 숫자가 엔진이 아는 것보다 크면 오류를 낸다. 결정 0032가 이 동작을 정했다.
