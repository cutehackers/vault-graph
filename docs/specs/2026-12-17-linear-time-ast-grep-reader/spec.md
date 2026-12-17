# AstGrepReader 선형 시간 AST 정의 요약 (Backlog 0024)

- **작성일**: 2026-12-17
- **상태**: Implemented
- **대상 백로그**: [engine/docs/backlogs/0024-linear-time-ast-definition-summaries.md](../../../engine/docs/backlogs/0024-linear-time-ast-definition-summaries.md)
- **관련 결정**: [ADR 0069](../../../engine/docs/decisions/0069-spec-checks-read-code-with-ast-grep.md), [ADR 0083](../../../engine/docs/decisions/0083-non-intrusive-invariant-verification-and-two-track-proof.md)
- **대상 파일**:
  - `engine/crates/vg-verify/src/code_facts/ast_grep.rs`
  - `engine/crates/vg-cli/src/why.rs`

---

## 요약 (TL;DR)

`AstGrepReader::read_facts`는 현재 `collect_tree_facts`를 `outline.extract`보다 먼저 실행하면서 파일 내 **모든 AST 노드**에 대해 `summarize_definition`을 호출하고 `node_summaries`에 저장한다. 이로 인해 대형 소스 파일에서 $O(N^2)$ 시간·메모리 병목이 발생한다(디버그 빌드 기준 `vg-verify`의 `tests/code_facts.rs` 단독 실행에 `11.37s` 소요).

`parser_language.outline.extract`를 먼저 실행해 비-import outline 바이트 범위 집합(`outline_ranges`)을 구한 뒤, `collect_tree_facts`가 `outline_ranges` 또는 `table.definition_kinds`에 해당하는 노드에만 `summarize_definition`과 `name_lines` 수집을 수행하도록 변경한다. 이를 통해 지원되는 9개 언어와 6개 하위 소비 경로 모두에서 **비트 단위 동등한 `FileFacts` 출력**을 유지하면서 엄격한 $O(N)$ 시간·메모리 복잡도를 복원한다.

---

## 1. Problem

### 핵심 병목: `AstGrepReader::read_facts`의 $O(N^2)$ AST 요약
`engine/crates/vg-verify/src/code_facts/ast_grep.rs`에서 다음 구조적 원인으로 $O(N^2)$ 비용이 발생한다.

1. `AstGrepReader::read_facts`가 `collect_tree_facts(&top, parser_language.table, is_package_init, &mut facts)`를 호출한 **뒤에** `parser_language.outline.extract(top.clone())`를 실행한다.
2. `collect_tree_facts`는 어떤 노드가 outline 정의로 채택될지 알지 못하므로, 파일의 루트(`source_file`), 블록, 문장, 표현식, 식별자, 리프 토큰을 포함한 **모든 AST 노드**에서 `summarize_definition(&node, table.name)`을 무조건 호출해 `node_summaries`에 클론·삽입한다(967–969행).
3. `summarize_definition`은 노드 서브트리를 최대 3회 순회(`read_text_without_comments`, `has_non_trivial_assertion`, `collect_called_names`)하고 `hash_canonical_text`와 `Vec<String>` 할당을 수행한다. 결과적으로 깊이·크기 $N$인 파일에서 총 연산량과 힙 할당량이 $O(N^2)$로 증가한다.
4. `vg verify`와 `vg trace record`처럼 다수의 소스 파일을 읽는 경로에서 지연이 누적되며, 기준선 측정 시 `cargo test --manifest-path engine/Cargo.toml -p vg-verify --test code_facts`가 디버그 모드에서 **11.37s** 걸린다.

### 감사 중 발견된 부차적 핫스팟
1. `collect_tree_facts`(994–997행): `name_lines`는 `push_outline_definition`에서만 조회되지만, 모든 AST 노드마다 `node.field("name")`을 호출해 `name_lines`에 삽입한다.
2. `read_text_without_comments`(296–323행): 주석이 전혀 없는 노드(`comments.is_empty()`)에서도 `kept` 문자열 버퍼를 새로 할당하고 복사한다.
3. `find_test_name`의 Go `TestNameRule::SubtestCall`(1172–1178행): `callee.text().ends_with(callee_suffix)`(`.Run`) 검사보다 `node.ancestors()` 전체 조상 순회를 먼저 실행한다.
4. `engine/crates/vg-cli/src/why.rs`의 `list_the_definitions`(116행): 스레드 로컬 캐시(`crate::code_reader::load_code_reader()`)를 재사용하지 않고 매 호출마다 `AstGrepReader::load()`를 직접 호출한다.

---

## 2. Intent

수천 줄 이상의 대형 소스 파일에서도 `AstGrepReader::read_facts`가 선형 $O(N)$ 시간·메모리로 동작하도록 보장한다. 동시에 지원되는 모든 컴파일 언어 9종(Rust, TypeScript, TSX, JavaScript, Python, Go, Java, YAML, Dart)에서 생성되는 `FileFacts`가 기존과 100% 동일해야 하며, 이를 소비하는 모든 검증·추적·훅·질의 기능에 어떠한 오작동도 없어야 한다.

---

## 3. Non-goals

- **X1**: 공개 `CodeReader` 트레이트 시그니처와 `FileFacts`, `Definition`, `TestFact`, `Link`, `ReExport`, `NameAt` 구조체 레이아웃은 변경하지 않는다.
- **X2**: `ast-grep-outline` 크레이트를 교체하거나 `DEFAULT_OUTLINE_RULES` YAML 규칙을 수정하지 않는다.
- **X3**: 다른 후속 백로그 항목(0025 전이적 `target_hash` / `--plan`, 0026 파일 간 테스트 헬퍼, 0027 구조 검증 `forbid_link` 전이성 및 테스트 모듈 제외, 0028 JUnit 신선도 검사)은 본 스펙 범위에서 제외한다.

---

## 4. Design

### 처리 흐름

```mermaid
flowchart LR
    A["AstGrep::try_new(source)"] --> B["outline.extract(top) (비-import 항목)"]
    B --> C["outline_ranges: HashSet<(start, end)>"]
    C --> D["collect_tree_facts(..., &outline_ranges)"]
    D --> E{"is_outline || (is_table_definition && name_node.is_some())"}
    E -- "Yes (중첩 깊이 <= 2)" --> F["summarize_definition(&node)"]
    E -- "No (나머지 99%+ 노드)" --> G["요약 및 name_lines 스킵"]
    D --> H["push_outline_definition(&outline_items)"]
```

### 핵심 구현 형태 (`ast_grep.rs`)

```rust
let outline_items: Vec<OutlineItem<'_>> = parser_language
    .outline
    .extract(top.clone())
    .filter(|item| !item.is_import)
    .collect();
let outline_ranges = collect_outline_ranges(&outline_items);
let (name_lines, node_summaries) = collect_tree_facts(
    &top,
    parser_language.table,
    is_package_init,
    &outline_ranges,
    &mut facts,
);
for item in &outline_items {
    push_outline_definition(
        &item.entry,
        DefinitionScope::TopLevel,
        &name_lines,
        &node_summaries,
        &mut facts,
    );
    for member in &item.members {
        push_outline_definition(
            &member.entry,
            DefinitionScope::Member,
            &name_lines,
            &node_summaries,
            &mut facts,
        );
    }
}
```

`collect_tree_facts` 내부에서는 다음과 같이 범위를 제한한다:

```rust
let range = node.range();
let byte_range = (range.start, range.end);
let is_outline = outline_ranges.contains(&byte_range);
let is_table_definition = table.definition_kinds.contains(&kind.as_ref());
let name_node = if is_outline || is_table_definition {
    node.field("name")
} else {
    None
};
if is_outline && let Some(name) = &name_node {
    name_lines.insert(byte_range, name.start_pos().line());
}
if is_outline || (is_table_definition && name_node.is_some()) {
    let summary = summarize_definition(&node, table.name);
    if is_table_definition && let Some(name) = name_node {
        if is_outline {
            node_summaries.insert(byte_range, summary.clone());
        }
        facts.definitions.push(Definition {
            line,
            end_line: summary.end_line,
            name: name.text().to_string(),
            kind: kind.to_string(),
            scope: if is_in_member_body {
                DefinitionScope::Member
            } else {
                DefinitionScope::TopLevel
            },
            has_assertion: summary.has_assertion,
            body_hash: summary.body_hash,
            called_names: summary.called_names,
        });
    } else {
        node_summaries.insert(byte_range, summary);
    }
}
```

### Invariants

- **I1 (조건부 요약 실행)**: `summarize_definition`은 `(range.start, range.end)`가 `outline_ranges`에 포함되거나, `table.definition_kinds`에 속하면서 `node.field("name").is_some()`인 노드에서만 호출된다.
- **I2 (맵 크기 상한)**: `node_summaries`와 `name_lines`의 키 집합은 항상 `outline_ranges`의 부분집합이다(`node_summaries.len() <= outline_ranges.len()`, `name_lines.len() <= outline_ranges.len()`).
- **I3 (출력 비트 단위 동등성)**: 컴파일된 9개 언어 모두에서 `FileFacts`(`definitions`의 `line`, `end_line`, `name`, `kind`, `scope`, `has_assertion`, `body_hash`, `called_names`와 `links`, `reexports`, `code_names`, `tests`, `has_syntax_error`)가 변경 전과 비트 단위로 동일하다.
- **I4 (선형 복잡도 보장)**: `ast-grep-outline`의 `CombinedExtractors::extract`는 `Prune` 순회로 최상위 항목과 직속 멤버만 추출(중첩 깊이 ≤ 2)하고, `table.definition_kinds`(Dart/Go)는 로컬 정의 중첩 깊이(실제 코드에서 대개 ≤ 2인 상수 깊이)에만 비례하므로, 각 AST 노드는 상수 회수만 `summarize_definition`에 방문되어 전체 시간·메모리가 $O(N)$으로 유지된다.
- **I5 (저장소 코드 규칙 준수)**: `vg-verify`는 모델을 호출하지 않으며, 라이브러리 크레이트에 `unwrap`/`expect`/`panic!`/`unsafe`를 두지 않고, Rust 코드·테스트에 주석과 금지 접미사·약어(`Manager`, `Helper`, `Util`, `Data`, `Info`, `cfg`, `ctx`)를 쓰지 않으며, `cargo xtask ci`가 통과한다.

### Affected Features & Equivalence Proof

`ast-grep-outline 0.51.3`의 `source_range(node)`는 `byte_offset: node.range()`를 그대로 반환하므로 `push_outline_definition`의 조회 키 `(entry.range.byte_offset.start, entry.range.byte_offset.end)`와 `collect_tree_facts`의 `(range.start, range.end)`는 정확히 1:1 대응한다. `facts.definitions`에 항목이 추가되는 경로는 `outline_items`(`push_outline_definition`)와 `table.definition_kinds` 두 곳뿐이므로 어떤 정의도 요약이 누락되지 않는다.

| 번호 | 소비 모듈 / 기능 | 참조하는 `FileFacts` 필드 | 동등성 근거 |
| --- | --- | --- | --- |
| **M1** | `invariant_check.rs` (Invariant Track B) | `tests` (`has_assertion`, `called_names`, `statement_count`, `is_skipped`, `tags`, `line`, `end_line`), 로컬 헬퍼 `definitions` (`has_assertion`, `called_names`, `line`, `end_line`) | `TestFact` 추출과 `test_line` 지연 계산(`node.field("name").map_or(line, ...)`)이 기존과 동일하며, 모든 로컬 헬퍼 정의가 `outline_ranges` 또는 `definition_kinds`로 요약된다. |
| **M2** | `intent_check.rs`, `trace_drift.rs` (Target Hash Drift) | `definitions[].body_hash`, `definitions[].name` | `read_text_without_comments`의 `comments.is_empty()` 빠른 경로는 빈 루프 후 `kinds::join_words(&text)`와 동일하므로 주석 유무와 무관하게 `body_hash`가 일치한다. |
| **M3** | `relation_check.rs`, `structural_check.rs`, `new_links.rs` | `definitions`, `links`, `reexports`, `code_names`, `has_syntax_error` | `links`, `reexports`, `code_names`, `has_syntax_error` 경로가 변경되지 않았고 `definitions`도 완전히 동일하다. |
| **M4** | `hooks.rs`, `trace_drift.rs` (`pre-tool` AST 생존 판정) | `definitions`, `tests`, `links`, `code_names` | 모든 `FileFacts` 필드가 변경 전과 동일하다. |
| **M5** | Go 서브테스트 추출 (`find_test_name` `SubtestCall`) | `tests` | 부작용이 없는 두 조건(`callee_text.ends_with(callee_suffix)`와 `node.ancestors().any(...)`)의 평가 순서만 단축 평가로 바꿨으므로 결과가 100% 동일하다. |
| **M6** | `why.rs`, `mcp.rs`, `query.rs` (줄 문맥·감싼 정의 조회) | `definitions` (`list_enclosing_definitions`) | `crate::code_reader::load_code_reader()`는 스레드 로컬 캐시(`ParsedKey = (language, is_package_init, source.len(), hash_source)`)를 사용하며 파일 변경 시 키가 달라져 재파싱된다. |

---

## 5. Decisions

- **D1 (`outline.extract` 선행 추출)**: `AstGrepReader::read_facts`에서 `collect_tree_facts` 호출 전에 `parser_language.outline.extract(top.clone()).filter(|item| !item.is_import).collect()`를 실행하고, `collect_outline_ranges(&outline_items)`로 `OutlineRanges = HashSet<(usize, usize)>`를 만든다.
- **D2 (요약 및 `name_lines` 스코프 제한)**: `collect_tree_facts`에서 `node.field("name")`, `name_lines`, `summarize_definition`을 `outline_ranges` 또는 `table.definition_kinds` 노드에만 적용한다. 불필요한 `summary.clone()`을 제거해 `is_outline && is_table_definition && name_node.is_some()`인 경우에만 클론하고, `TestFact.line`은 테스트 규칙이 매칭된 노드에서만 지연 계산한다.
- **D3 (`read_text_without_comments` 빠른 경로)**: `comments.is_empty()`이면 `kept` 버퍼를 할당·복사하지 않고 `kinds::join_words(&text)`를 즉시 반환한다.
- **D4 (`SubtestCall` 단축 평가)**: `find_test_name`의 `TestNameRule::SubtestCall` 분기에서 `node.ancestors()` 순회 전에 `callee_text.ends_with(callee_suffix)`를 먼저 확인한다.
- **D5 (`vg why` 캐시된 리더 재사용)**: `engine/crates/vg-cli/src/why.rs`의 `list_the_definitions`에서 `AstGrepReader::load()` 대신 `crate::code_reader::load_code_reader()`를 사용해 `hooks.rs`, `intent.rs`, `trace.rs`, `new_links.rs`, `gitflow.rs`와 일관되게 스레드 로컬 캐시를 재사용한다.
- **D6 (문서·백로그 동기화)**: 구현 완료 시 [0024-linear-time-ast-definition-summaries.md](../../../engine/docs/backlogs/0024-linear-time-ast-definition-summaries.md)의 함수명 참조(`collect_tree_facts`)와 상태(`Done`), [engine/docs/backlogs/README.md](../../../engine/docs/backlogs/README.md)의 `0024` 상태(`Done`), [engine/ARCHITECTURE.md](../../../engine/ARCHITECTURE.md) 475행의 `Not built yet` 목록(`[backlogs 0025–0028]`)을 함께 갱신한다.

---

## 6. Failure and boundary behavior

- **F1 (동일 바이트 범위를 공유하는 부모/자식 AST 노드)**: 부모 래퍼 노드와 자식 노드가 같은 `(start, end)` 바이트 범위를 공유하더라도 `collect_tree_facts`의 DFS 스택 순회 순서가 그대로 유지되고 두 노드 모두 `outline_ranges.contains(&byte_range)`를 만족하므로, `name_lines`와 `node_summaries`의 최종 덮어쓰기 결과가 기존과 동일하다.
- **F2 (`has_outline_rules == false` 언어 — Dart, YAML)**: Dart는 `outline_items`가 비어 `outline_ranges`도 비지만, `table.definition_kinds` 13종(`function_signature` 포함)에 대해 `is_table_definition && name_node.is_some()` 경로가 실행된다. `summarize_definition` 내부의 `function_signature` + 형제 `function_body` 결합 처리도 기존과 동일하게 동작하며 `node_summaries`에는 불필요한 항목을 넣지 않는다.
- **F3 (`outline_ranges`와 `table.definition_kinds` 병행 — Go `type_spec`/`type_alias`)**: Go에서 `ast-grep-outline`은 `type_declaration`(`kind: "struct"`/`"interface"`)을, `table.definition_kinds`는 `type_spec`(`kind: "type_spec"`)을 서로 다른 바이트 범위와 `kind`로 추출하므로 `facts.sort()` 후에도 두 항목 모두 기존과 동일하게 유지된다. 향후 어떤 언어에서 동일 바이트 범위가 `is_outline`과 `is_table_definition`에 동시에 매칭되더라도 `node_summaries` 삽입(`summary.clone()`)과 `facts.definitions` 푸시가 모두 수행되도록 방어적으로 처리한다.
- **F4 (구문 오류 및 마스킹 노드)**: `has_syntax_error == true`인 파일이나 문자열/주석/문자 리터럴(`kinds::is_masked`) 분기는 변경되지 않으므로 기존 동작을 그대로 유지한다.
- **F5 (`why.rs`의 반복 호출 및 파일 수정 후 재조회)**: `ParsedKey`가 `(언어, __init__.py 여부, 바이트 길이, 소스 해시)`를 포함하므로 파일 내용이 바뀌면 새 키로 재파싱된다. `thread_local!`이므로 스레드 간 경합이 없고, `AstGrepReader::read_facts` 내부에서 `RefCell` borrow를 즉시 drop해 재진입 패닉이 발생하지 않는다.
- **F6 (수천 줄 대형 파일 및 거대 `impl`/클래스 블록)**: `impl` 내부에 메서드가 수백 개 있거나 단일 함수 본문에 수천 줄의 문장이 있더라도, 각 문장/표현식/식별자 노드에서는 `summarize_definition`이 실행되지 않고 최상위·멤버 정의 노드에서만 실행되므로 전체 작업량이 $O(N)$에 비례한다.

---

## 7. What could be wrong

- **R1 (`ast-grep-outline` 업그레이드 시 `source_range` 규약 변화 가능성)**: 향후 크레이트 버전 업그레이드에서 `entry.range.byte_offset`이 트리 노드의 `node.range()`와 달라질 경우 `node_summaries` 조회가 실패할 수 있다. → 단위 테스트에서 `node_summaries` 매칭과 `Definition`의 `end_line`/`has_assertion`/`body_hash`/`called_names`를 직접 검증해 즉시 탐지한다.
- **R2 (기존 골든 테스트의 요약 필드 미검증)**: `engine/crates/vg-verify/tests/code_facts.rs`의 `render_facts`는 `end_line`, `has_assertion`, `body_hash`, `called_names`를 출력하지 않는다. → 다언어 요약 필드 정확성 테스트를 별도로 추가해 회귀를 막는다.
- **R3 (디버그 CI 환경의 시간 측정 편차)**: 절대 실행 시간 단언(ms 임계치)은 CI 머신 부하에 따라 불안정(flaky)할 수 있다. → 구조적 불변식 단언(`node_summaries.len() <= outline_ranges.len()`, `name_lines.len() <= outline_ranges.len()`)과 대형 파일 통합 테스트로 결정론적 검증을 수행하고, 벽시계 시간 비교는 성능 검증 리포트로 확인한다.

---

## 8. Acceptance criteria

- **A1 (`I1`, `I2`)**: `ast_grep.rs` 단위 테스트 `node_summaries_only_cover_outline_ranges`에서 다수의 문장·표현식을 가진 Rust 파일을 파싱할 때 `node_summaries.len() == outline_ranges.len()` 및 `name_lines.len() <= outline_ranges.len()`이 성립하고, 정의의 `end_line`, `has_assertion`, `body_hash != 0`, `called_names`가 정확하다.
- **A2 (`I1`, `I2`, `I3`)**: `ast_grep.rs` 단위 테스트 `definition_kinds_summarize_without_populating_node_summaries`에서 Dart(`function_signature` + `function_body`, 클래스 멤버 포함) 파일 파싱 시 `node_summaries.is_empty()`이면서 `facts.definitions`의 요약 필드가 모두 정확하다.
- **A3 (`I3`)**: 다언어(Rust, TS, TSX, JS, Python, Go, Java, Dart) 요약 정확성 테스트에서 `end_line`, `has_assertion`, `body_hash`(주석 추가/제거 시 불변성 및 본문 수정 시 변경), `called_names`, Go `struct`/`type_spec`/`type_alias`/`t.Run` 서브테스트, 동일 바이트 범위 단일 함수, 멀티라인 시그니처 `name_lines` 추출이 모두 통과한다.
- **A4 (`I4`)**: `tests/code_facts.rs`의 2,500줄 이상 대형 Rust 파일 통합 테스트가 모든 정의와 요약 필드를 정확히 추출하며, `tests/code_facts` 전체 실행 시간이 기준선(`11.37s`) 대비 크게 단축된다.
- **A5 (`I3`, `D5`)**: `vg-cli` 통합 테스트(`why`, `hooks`, `verify_invariants`, `verify_trace_drift`) 및 `vg-verify`의 `invariant_evidence`, `trace_drift`, `code_facts`가 모두 통과한다.
- **A6 (`I5`, `D6`)**: `cd engine && cargo xtask ci`가 모든 검사(주석, 네이밍, fmt, clippy, workspace test, self `vg verify`, license, schema)를 통과하고 백로그 0024 및 `ARCHITECTURE.md`가 동기화된다.

---

## 9. Open decisions

- **O1**: `D5`(`why.rs`의 `crate::code_reader::load_code_reader()` 재사용)를 이번 Backlog 0024 구현에 함께 포함해 구현 완료했다.
