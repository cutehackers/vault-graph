# 바로 쓸 수 있는 Rust 언어별 분석기

사람이 스펙 게이트 5차에서 정의 줄을 어떻게 찾을지 묻는 질문에 이렇게 답했다. "언어별 분석기를 일일이 구현하지는 않는다. 바로 쓸 수 있는 Rust 기반 언어별 분석기 도구를 조사하라. 도구를 쓰는 만큼 성능과 안정성이 좋아야 한다." 사람이 찾은 후보는 codegraph, CGraph / codegraph-rust, stack-graphs(tree-sitter-graph), ast-grep이다. 문자열 가리기 질문은 이 조사 뒤 다시 고른다. 분석기를 쓰면 문자열과 주석을 파서가 알기 때문이다.

vg가 분석기에 바라는 것은 네 가지다. 파일마다 (1) 정의의 이름과 종류, (2) 다른 파일이나 모듈을 가리키는 import 줄과 경로, (3) 테스트 함수 이름, (4) 코드와 문자열·주석의 구분이다. 조건은 Rust 라이브러리로 넣을 수 있고, git 말고 외부 프로그램이 없고, 같은 입력에 같은 출력이고, 모델을 부르지 않고, 코드 지도를 저장하지 않는 것이다.

이 저장소는 commit d392b91의 작업 트리를 읽었다. bake 저장소는 commit a3bbec2를 읽었다. crates.io와 GitHub 값은 2026-12-10에 crates.io API와 \`gh api\`로 읽었다. 시험 crate는 /private/tmp/claude-501/s/565479104229/scratchpad/analyzers 에 만들었다. 저장소에는 이 파일 말고 아무것도 넣지 않았다. 빌드는 engine/rust-toolchain.toml이 고정한 1.99.1과 같은 판(Homebrew cargo 1.99.1)으로 했다. release 설정은 engine/Cargo.toml과 같게 \`lto = "thin"\`, \`codegen-units = 4\`, \`strip = true\`로 두었다. 기계는 Apple 5세대 Max 칩, 코어 18개다.

시험 crate는 둘이다. \`tsa\`는 tree-sitter와 tree-sitter-tags에 문법 crate를 붙였다. \`sg6\`는 ast-grep-core, ast-grep-language(언어 6개와 YAML만 켬), ast-grep-outline을 붙였다. 두 crate는 같은 시험 틀(/private/tmp/claude-501/s/565479104229/scratchpad/analyzers/common.rs)을 쓴다. 이 틀은 파일을 한 번씩 읽어 메모리에서만 사실을 뽑고, 아무 파일도 쓰지 않는다.

## 도구마다의 사실

### X120. ast-grep은 MIT 라이선스의 Rust 라이브러리 묶음이고, 2026-06-10 뒤로 판을 11번 냈다
- source: crates.io API (ast-grep-core 0.51.3, 2026-11-16, 판 187개), \`gh api repos/ast-grep/ast-grep\` (Rust, MIT, 보관 아님, 별 17,092, 열린 이슈 44), \`gh api 'repos/ast-grep/ast-grep/releases?per_page=100'\`에서 2026-06-10 뒤 판 11개

라이브러리는 ast-grep-core(구문 트리와 패턴), ast-grep-language(문법 묶음), ast-grep-config(규칙), ast-grep-outline(개요 뽑기)로 나뉜다. 모두 같은 판 번호로 같이 나온다. 0.x 판이라 판이 오를 때 API가 바뀔 수 있다.

### X121. ast-grep-outline은 언어 14개의 정의와 import를 뽑는 기본 규칙을 crate 안에 담고 있다
- source: https://github.com/ast-grep/ast-grep/blob/main/crates/outline/src/default_rule.rs, crates.io API (ast-grep-outline 0.51.3, MIT, 처음 올림 2026-06-22), $HOME/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/ast-grep-outline-0.51.3/src/model.rs:15-117

기본 규칙은 Rust, TypeScript/TSX, JavaScript, Python, Go, Kotlin, Java, Swift, C#, C++, C, Ruby, PHP, Markdown의 YAML 규칙 파일이다. 결과 항목은 이름, 종류(LSP DocumentSymbol 종류 이름: function, struct, method 등), 범위, 시그니처, tree-sitter 노드 종류, import 여부, export 여부를 가진다. 항목 아래에 method, field 같은 바로 아래 member가 붙는다. vg가 규칙을 쓰지 않아도 (1) 정의와 (2) import가 나온다.

### X122. ast-grep outline은 "실험" 표시가 붙은 기능이고, 참조 해석과 호출 그래프는 일부러 하지 않는다
- source: https://github.com/ast-grep/ast-grep.github.io/blob/main/website/guide/outline-code.md, https://github.com/ast-grep/ast-grep.github.io/blob/main/website/reference/outline-rules.md, \`gh api repos/ast-grep/ast-grep/releases/tags/0.44.0\` → 2026-06-22

문서 제목에 "Experimental" 표시가 있고, 0.44.0(2026-06-22)에 "alpha preview"로 들어왔다고 적었다. 문서는 outline이 "does not build an index, resolve types, follow references, or construct a call graph"라고 적었다. 규칙이 "may still change"라고도 적었다.

### X123. outline은 파일 맨 위 항목과 그 바로 아래만 보므로, 함수나 \`mod tests\` 안의 use 줄은 import로 나오지 않는다
- source: \`sg6 bench engine/crates\` (EXT=rs) → imports=389, \`tsa bench engine/crates\` (노드를 끝까지 걷는 방식) → imports=420, \`grep -rn "^\s\+use " --include=*.rs engine/crates\` 중 들여쓴 줄 31개 (d392b91)

420개 중 31개가 빠졌다. 빠진 것은 들여쓴 use 줄이다. 대부분 \`mod tests\` 안의 \`use super::*;\`다. 스펙의 설계 관계는 파일 맨 위 import로 잡히므로 판정에는 영향이 작다.

### X124. ast-grep-language는 문법마다 cargo feature가 있지만, 일부만 켜면 기본 outline 규칙을 한 번에 읽지 못한다
- source: ast-grep-language-0.51.3/Cargo.toml (\`builtin-parser\` 기본 feature가 문법 28개를 켬), ast-grep-language-0.51.3/src/lib.rs:27-44 (\`#[cfg(feature = "tree-sitter-rust")]\` 꼴), 시험 실행 \`sg6 places …\` → "called \`Result::unwrap()\` on an \`Err\` value: Kotlin is not supported!"

\`default-features = false\`에 \`tree-sitter-rust\` 같은 feature를 골라 켜면 그 문법만 들어간다. 그런데 \`DEFAULT_OUTLINE_RULES\`는 언어 14개 규칙을 이은 글 하나라, 꺼진 언어가 있으면 읽기 전체가 실패한다. 글을 \`---\` 줄로 나눠 한 규칙씩 읽고 실패한 규칙만 건너뛰면 된다. 시험 crate(sg6/src/main.rs)는 이렇게 고쳐 돌았다. 판이 오를 때 다시 확인할 곳이다.

### X125. tree-sitter와 tree-sitter-tags는 MIT이고, 문법 crate 대부분이 정의·참조 질의(TAGS_QUERY)를 함께 낸다
- source: crates.io API (tree-sitter 0.27.2와 tree-sitter-tags 0.27.2, 2026-11-07), \`gh api repos/tree-sitter/tree-sitter\` (별 27,794, 열린 이슈 109, 2026-06-10 뒤 정식 판 7개), 문법 crate의 bindings/rust/lib.rs에서 \`grep "pub const"\`
- basis: X76, X77

tree-sitter-rust 0.24.2, -typescript 0.23.2, -javascript 0.25.0, -python 0.25.0, -go 0.25.0, -java 0.23.5는 \`TAGS_QUERY\`를 낸다. tree-sitter-kotlin-sg 0.4.1은 queries/tags.scm 파일은 있지만 상수로 내지 않는다. tree-sitter-yaml 0.7.2에는 tags 질의가 없다. 질의는 문법 저장소가 고치고 GitHub 코드 탐색이 쓴다(line-finding.md X76). tags 질의는 import를 잡지 않는다(line-finding.md X77). 그래서 (2) import는 vg가 노드 종류 이름 목록으로 따로 잡아야 한다.

### X126. tags 질의는 정의에 "class", "method" 같은 종류를 붙이고, Rust의 struct는 class로 나온다
- source: https://tree-sitter.github.io/tree-sitter/4-code-navigation.html ("@role.kind capture name format", \`@definition.function\`), \`tsa places\` 결과 "FOUND engine/crates/vg-model/src/intent.rs#SpecExport class :144"

같은 자리를 ast-grep outline은 "struct"로 낸다. 두 도구 모두 impl 안 함수는 method로 낸다. 종류 이름은 판정이 아니라 결과 글에만 쓰이므로 차이가 판정을 바꾸지 않는다.

### X127. tree-sitter 문법 6개는 실행 파일을 7.08MB 키우고, Kotlin 문법 하나가 5.81MB를 더 키운다
- source: /private/tmp/claude-501/s/565479104229/scratchpad/analyzers 에서 \`cargo build --release\` 뒤 \`ls -l target/release\`: empty 339,968바이트, base(regex+aho-corasick) 1,668,496, p_rust 3,010,784, p_six 7,420,224, p_kotlin 13,232,624, p_eight 13,414,448. \`du -sh\` tree-sitter-kotlin-sg-0.4.1/src/parser.c → 32M
- basis: X78

p_rust는 tree-sitter, tree-sitter-tags, Rust 문법이다. p_six는 Rust, TypeScript와 TSX, JavaScript, Python, Go, Java다. p_kotlin은 p_six에 Kotlin을, p_eight는 거기에 YAML까지 더했다. YAML은 0.18MB다. 지금 설치된 vg 실행 파일은 11,210,512바이트다(line-finding.md X78).

### X128. ast-grep은 문법 28개를 모두 켜면 실행 파일이 46.8MB이고, 6개 언어와 YAML만 켜면 9.29MB다
- source: \`ls -l target/release/sg target/release/sg6\` → 46,816,128바이트와 9,293,360바이트 (둘 다 ast-grep-outline 포함)

빈 실행 파일과 비교하면 sg6은 8.95MB 크다. 같은 언어를 tree-sitter로 직접 넣은 p_eight에서 Kotlin을 뺀 값과 비슷하다. ast-grep 자체 코드(패턴, 규칙, outline)는 약 1.7MB를 더한다(9.29MB에서 p_six 7.42MB와 YAML 0.18MB를 뺀 값).

### X129. 두 후보 모두 깨끗한 빌드가 8초 안에 끝났고, 문법의 C 파일은 cc로 컴파일된다
- source: 후보마다 새 target 폴더로 \`cargo build --release -p <이름> --target-dir clean-<이름>\`의 걸린 시간: empty 1.3초, p_rust 5.3초, p_six 5.5초, tsa 5.6초, sg(28개) 6.3초, sg6 7.7초. \`cc --version\` → Apple clang 21.0.0
- basis: X78

engine/Cargo.lock에는 cc가 이미 있다(line-finding.md X78). 코어 18개 기계의 값이라 GitHub 러너에서는 더 걸린다. 그래도 문법 컴파일은 병렬로 돈다.

### X130. 이 저장소의 CI와 release는 모두 macOS 러너 한 종류에서만 빌드한다
- source: .github/workflows/ci.yml:18@d392b91 (\`runs-on: macos-latest\`), .github/workflows/release.yml:27@d392b91 (\`runs-on: macos-latest\`), engine/xtask/src/main.rs:379-386@d392b91 (\`pack_dist\`는 aarch64-apple-darwin에서만 돈다)

release 자산은 \`vg-aarch64-apple-darwin.tar.gz\` 하나다. 다른 플랫폼으로 교차 컴파일하지 않으므로 C 컴파일러 문제는 지금 없다. macOS 러너에는 Xcode의 clang이 있다. 나중에 Linux나 Windows 자산을 더하면 그 러너에도 C 컴파일러가 있어야 한다.

### X131. 두 후보의 의존성 트리는 engine/deny.toml의 라이선스 검사를 통과한다
- source: engine/deny.toml:6-30@d392b91을 시험 workspace에 복사하고 \`cargo deny --workspace check licenses\` → "licenses ok" (tsa, sg, sg6, p_* 모두 포함)

의존성 라이선스는 MIT, MIT OR Apache-2.0, Unlicense OR MIT, Apache-2.0, Zlib, Unicode-3.0 조합이었다. Unlicense는 허용 목록에 없지만 모두 MIT와의 선택이라 통과한다.

## 지난 스펙 자리로 시험한 사실

### X132. 지난 스펙의 #Symbol 자리 16곳에서 두 후보는 정의 15곳을 같은 줄에서 찾았고, Store는 둘 다 impl 줄만 찾았다
- source: \`tsa places <저장소> <자리 16개>\`, \`sg6 places <저장소> <자리 16개>\` (자리는 docs/specs/*/spec.html의 M 블록 data-at에서 bake/ 자리를 빼고 겹친 것을 뺀 16개, d392b91)
- basis: X7, X80, X107, X7, X107

예: engine/crates/vg-model/src/intent.rs#SpecExport는 둘 다 144줄 \`pub struct SpecExport {\`다. engine/crates/vg-store/src/intent.rs#Store는 둘 다 216줄 \`impl Store {\`만 찾았다. tags는 이것을 \`reference.implementation\`으로, outline은 노드 종류 \`impl_item\` 항목으로 낸다. 정규식(X7)과 graphify(X107)의 결과와도 같다. bake/lib/specexport.ts#exportSpec도 둘 다 41줄 \`export function exportSpec(\`에서 찾았다.

### X133. 자리가 둘인 관계 4개를 두 후보 모두 찾았다. 넷째는 import 줄에 B의 파일 이름이 없어 "B가 정의한 이름" 규칙이 필요했다
- source: \`tsa uses\`, \`sg6 uses\` (A 파일의 import 항목, 코드 속 경로, 문자열 속 경로, 호출 참조를 B의 파일 이름, B의 symbol, B가 pub으로 정의한 이름과 맞춤, d392b91)
- basis: X8, X83, X84, X83

.github/workflows/ci.yml:31과 release.yml:67은 YAML 문자열 노드 속 스크립트 경로로 잡혔다. engine/crates/vg-store/src/intent.rs는 7줄 \`use vg_model::{…, turtle, vocab};\`과 188줄 \`turtle::write_intent_item(…)\`으로 잡혔다. engine/crates/vg-verify/src/intent.rs는 2줄 \`use vg_store::{FrameVerdict, Ontology, StoredTerm};\`(FrameVerdict는 ontology.rs가 정의)과 180줄 \`ontology.check_against_frame(&triple)\` 호출로 잡혔다. 분석기도 re-export를 따라가지 않는다. 그래서 X83의 두 규칙(파일 이름, B가 정의한 이름)은 분석기를 써도 그대로 필요하다.

### X134. bake의 다섯째 관계는 at의 첫 자리 파일이 아니라 둘째 자리 파일이 import한다
- source: \`tsa uses\`, \`sg6 uses\` (bake a3bbec2), $HOME/workspace/bake/lib/node/commands/spec.ts:15@a3bbec2

bake/lib/node/commands/spec.ts:15는 \`import { renderSpecExport } from '../../specexport.ts'\`다. 거꾸로 specexport.ts는 spec.ts를 import하지 않는다. 자리 순서와 import 방향이 다른 경우다. 판정이 at의 순서를 import 방향으로 읽으면 이 관계는 Absence가 된다. 방향을 보지 않으면 Convergence다.

### X135. engine/crates의 Rust 28,282줄을 tags 방식은 140ms, outline 방식은 80ms에 처리했다
- source: \`EXT=rs tsa bench engine/crates\` → "files=71 lines=28282 bytes=959342 … best_ms=139.8", \`EXT=rs sg6 bench engine/crates\` → "… best_ms=80.1" (다섯 번 중 가장 빠른 값, 한 스레드, 파일 읽기 제외)
- basis: X79, X118, X79, X118

tags 방식은 파일마다 두 번 파싱한다. 노드를 걷는 데 한 번, tags 질의에 한 번이다. 질의를 같은 구문 트리에 직접 돌리면 한 번으로 줄일 수 있다. bake의 TypeScript·JavaScript 177개 34,164줄은 tags 방식 262ms, outline 방식 160ms였다. 정규식 정의 찾기 2~3ms와 가리기 7ms(X79, X118)보다 열 배 안팎 느리지만, 사람이 기다림을 느끼는 값은 아니다. 두 저장소 모두 구문 오류 노드가 있는 파일은 0개였다.

### X136. 두 후보 모두 같은 입력을 두 번 돌린 결과가 바이트까지 같았다
- source: \`EXT=rs tsa dumpall engine/crates | shasum\` 두 번 → 92117d739a2d 두 번, \`EXT=rs sg6 dumpall engine/crates | shasum\` 두 번 → 0b42b28b8000 두 번

dumpall은 모든 정의, import, 테스트 이름을 파일 이름 순서로 찍는다. tree-sitter 파싱에는 난수나 시각이 들어가지 않는다. 같은 판의 문법이면 같은 트리가 나온다.

### X137. 파서는 문자열과 주석의 범위를 알려 주므로, 가리기 표 없이 Rust 파일 바이트의 16.1%를 코드 밖으로 뺀다
- source: \`tsa bench\`, \`sg6 bench\`의 string_comment_bytes (노드 종류 이름에 "comment"나 "string"이 들거나 \`char_literal\`이거나 \`_scalar\`로 끝나는 노드의 바이트 합). engine/crates .rs 154,539 / 959,342바이트, bake 627,211 / 1,688,890바이트(37.1%)
- basis: X113, X114

두 후보가 같은 문법을 쓰므로 값이 같았다. engine/crates/vg-cli/tests/links.rs:130의 문자열 속 \`fn validate() {}\`는 두 후보 모두 정의로 내지 않았다. 판단 기준은 언어마다 손으로 적은 따옴표 표가 아니라 각 문법의 노드 종류다. 노드 종류 이름을 보는 규칙 한 줄은 언어와 상관없이 같다.

### X138. 환불 예제에서 두 후보는 주석으로 끈 import와 문자열 속 이름을 근거로 치지 않았다
- source: /private/tmp/claude-501/s/565479104229/scratchpad/refund-example 의 src/order.rs, src/order_commented.rs, src/refund.rs에 \`sg6 places\`, \`sg6 uses\`, \`tsa places\`

src/refund.rs#RefundRequest는 2줄 \`pub struct RefundRequest { pub amount: u64 }\`로 찾았다. 1줄 문서 주석 \`/// struct OldRefund was removed\`의 OldRefund는 "MISSING"이었다. src/order.rs → src/refund.rs는 1줄 \`use crate::refund::{RefundRequest, request_refund};\`과 8줄 \`request_refund(self, amount)\`로 잡혔다. 같은 import를 \`// use …\`로 끄고 \`log::info!("refund requested via request_refund")\`만 남긴 src/order_commented.rs는 "NONE"이었다.

### X139. 테스트 이름은 두 도구 모두 따로 주지 않아, 시험 crate가 짧은 코드로 뽑았다
- source: /private/tmp/claude-501/s/565479104229/scratchpad/analyzers/tsa/src/main.rs, sg6/src/main.rs의 \`f.tests.push\` 부분, \`bench\` 결과 tests=278(tsa)·280(sg6, Rust), 881(bake)
- basis: X138

Rust는 앞에 \`#[test]\` 같은 attribute가 붙은 함수다. TypeScript·JavaScript는 \`test(…)\`, \`it(…)\` 호출의 첫 인자 문자열이다. outline은 함수 정의를 내므로 Rust의 \`fn i3_refund_never_exceeds_payment()\`는 정의 이름으로도 찾는다(X138의 refund.rs 13줄). bake의 테스트 제목은 이미 블록 ID로 시작한다. 예는 bake/test/adapter-layout.spec.ts:57이다. 그 test 제목은 수용 기준 ID(A와 번호)와 콜론으로 시작한다.

## 사람이 말한 후보와 그 밖의 도구

### X140. GitHub의 stack-graphs는 보관 처리되었고, tree-sitter-graph는 2024-12 뒤로 판도 commit도 없다
- source: \`gh api repos/github/stack-graphs\` (archived true, 마지막 push 2025-09-09), crates.io API (stack-graphs 0.14.1, tree-sitter-stack-graphs 0.10.0, 언어별 -typescript/-python/-java/-javascript 모두 2024-12-13), \`gh api repos/tree-sitter/tree-sitter-graph\` (마지막 push 2024-12-11, 열린 이슈 26), crates.io tree-sitter-graph 0.12.0 (2024-12-11)
- basis: X87

tree-sitter-graph는 언어마다 그래프 규칙 파일(TSG)을 사람이 써야 한다. 사람이 "직접 구축용"이라고 본 그대로다. 언어별 분석기를 쓰지 않는다는 답과 맞지 않는다.

### X141. 별이 가장 많은 codegraph는 TypeScript 도구이고, 그 안의 Rust 부분은 crate로 나오지 않는다
- source: \`gh api repos/colbymchenry/codegraph\` (TypeScript, MIT, 별 79,987, 열린 이슈 341, 판 v1.6.7 2026-11-30), codegraph-kernel/Cargo.toml (\`publish = false\`, \`crate-type = ["cdylib"]\`, napi), README "codegraph init creates the local .codegraph/ directory"

Rust 부분은 Node.js가 부르는 tree-sitter 추출 kernel이다. 도구는 프로젝트마다 \`.codegraph/\` 색인을 만들어 저장하고 에이전트 설정을 고친다. vg에 넣을 라이브러리가 아니고, 코드 지도를 저장하지 않는다는 조건과도 맞지 않는다.

### X142. codegraph-rust는 내장 SurrealDB, 임베딩, LSP를 쓰는 에이전트용 서버이고, crates.io에 없고, 저장소에 LICENSE 파일이 없다
- source: \`gh api repos/Jakedismo/codegraph-rust\` (Rust, license 없음, 별 931, 마지막 push 2026-10-12, 판 없음), \`gh api repos/Jakedismo/codegraph-rust/contents/LICENSE\` → 404, Cargo.toml의 \`license = "MIT OR Apache-2.0"\`, README ("each project gets its own SurrealKV store at <project>/.codegraph/db", balanced·full 단계는 rust-analyzer 필요), crates.io codegraph-parser·codegraph-core → 없음

crates.io의 \`codegraph\`(0.2.0, 2026-02-15, Apache-2.0)는 다른 사람(anvanster)의 그래프 저장소 crate이고 저장소 주소는 404다. 사람이 말한 CGraph는 \`gh search repos\`에서 별 2개짜리 C++ 저장소(Nxtsoft/CGraph)만 나왔다.

### X143. rust-code-analysis는 MPL-2.0이고, crates.io의 마지막 판은 2023-01-13이지만 기본 브랜치는 2026-11에도 고쳐진다
- source: crates.io API (rust-code-analysis 0.0.25, 2023-01-13, MPL-2.0), \`gh api 'repos/mozilla/rust-code-analysis/commits?per_page=5'\` (2026-11-26 커밋), 기본 브랜치 Cargo.toml (\`tree-sitter = "=0.27.2"\`, Java·Kotlin·TypeScript·JavaScript·Python·Rust·Mozilla C++ 문법), src/ 파일 목록(comment_rm.rs, function.rs, metrics, spaces.rs)

목적은 코드 지표(복잡도 등)를 재는 것이다. 함수 범위와 주석 지우기는 있지만 import 뽑기 파일은 없다. crates.io에 올라 있는 판은 2023년 것이다. 새 코드를 쓰려면 git 의존성이 필요한데 engine/deny.toml은 \`unknown-git = "deny"\`다.

### X144. tree-sitter-language-pack은 문법 426개를 다루지만, 기본 설정이 처음 쓸 때 파서를 내려받는다
- source: crates.io API (tree-sitter-language-pack 2.1.0, 2026-12-08, MIT, 판 187개, 기본 feature \`dynamic-loading\`, \`download\`, 의존성 ureq·libloading·tar·zstd), crates/ts-pack-core/README.md ("Parsers are downloaded on first use and cached")

함수, 클래스, import를 뽑는 API(\`Pack::process\`)는 vg가 바라는 것과 가깝다. 그러나 파서를 네트워크에서 받아 공유 라이브러리로 연다. 실행 파일 하나, 외부 프로그램은 git 하나라는 조건과 맞지 않는다.

### X145. srgn과 difftastic은 tree-sitter를 쓰는 명령줄 도구이고, vg가 기대어 쓸 분석 API를 내지 않는다
- source: alexpovel/srgn Cargo.toml (MIT, 0.14.4 2026-11-15, rust-version 1.99.0, 문법 c, c-sharp, go, hcl, python, rust, typescript), Wilfred/difftastic Cargo.toml (\`[[bin]] name = "difft"\`, \`[lib]\` 없음, vendored_parsers)

srgn은 "grep에 언어 범위를 더한" 도구다. 문법 목록에 Java, Kotlin, JavaScript가 없다. difftastic은 실행 파일 crate이고 문법을 저장소에 직접 담는다.

### X146. semgrep은 LGPL-2.1이고 핵심이 OCaml이라 넣을 수 없다
- source: \`gh api repos/semgrep/semgrep\` (license LGPL-2.1, 열린 이슈 1,008), engine/deny.toml:1-18@d392b91

deny.toml은 LGPL만 허용하는 의존성을 실패로 본다. 외부 프로그램으로 부르는 것도 스펙의 불변 조건(외부 프로그램은 git 하나)을 깬다.

### X147. 한 언어만 정확히 읽는 Rust 파서는 많지만, 언어마다 구문 트리 모양이 달라 결국 언어별 분석기를 쓰게 된다
- source: crates.io API: syn 3.0.10 (Rust), ra_ap_syntax 0.0.370 (rust-analyzer, 판 309개, 2026-12-07), oxc_parser 0.162.0 (JavaScript·TypeScript, MIT), swc_ecma_parser 48.1.1 (Apache-2.0), ruff_python_parser 0.0.23 (MIT), rustpython-parser 0.4.0 (2024-08-06)

각 파서는 제 언어에서는 tree-sitter보다 정확하다. 그러나 정의, import, 테스트를 뽑는 코드를 언어마다 따로 써야 한다. ra_ap_syntax처럼 주마다 판이 오르는 crate도 있다.

### X148. tree-sitter는 구문 오류가 있어도 쓸 만한 트리를 내도록 만들어졌다
- source: https://tree-sitter.github.io/tree-sitter/ ("Robust enough to provide useful results even in the presence of syntax errors", "Dependency-free so that the runtime library (which is written in pure C11)")

구현 중인 코드는 컴파일되지 않는 순간이 많다. vg verify는 구현이 끝난 뒤 돌지만, 오류 노드가 생겨도 나머지 트리에서 정의와 import를 뽑을 수 있다. 오류 노드가 있는 파일은 결과 줄에 표시할 수 있다(\`has_error\`).

## 비교표

| 도구 | 만든 언어 | 라이선스 | vg에 넣기 | 관리 상태 (2026-12-10) | 언어 | 뽑는 것 | 맞음 |
|---|---|---|---|---|---|---|---|
| ast-grep (core + language + outline) | Rust | MIT | crate, 문법 feature 고름 | 0.51.3 (2026-11-16), 반년 판 11개, 이슈 44 | 28개, outline 규칙 14개 | 정의·종류, import, member. 문자열·주석은 노드로 | 높음. outline은 실험 기능 |
| tree-sitter + tree-sitter-tags + 문법 crate | Rust + C | MIT | crate, 문법 하나씩 | 0.27.2 (2026-11-07), 반년 판 7개, 이슈 109 | 문법 crate마다 | 정의·종류, 호출 참조. import는 없음 | 높음. import는 vg가 노드 종류로 |
| tree-sitter-language-pack | Rust | MIT | crate, 기본은 파서 내려받기 | 2.1.0 (2026-12-08), 판 187개 | 426개 | 함수, 클래스, import | 낮음. 네트워크와 동적 적재 |
| rust-code-analysis | Rust | MPL-2.0 | crates.io 판은 2023년 | 0.0.25 (2023-01-13), 브랜치는 활동 | 7개 + Mozilla C++ | 지표, 함수 범위, 주석 지우기 | 낮음. import 없음, git 의존성 |
| stack-graphs / tree-sitter-stack-graphs | Rust | MIT OR Apache-2.0 | crate | 보관(2025-09-09) | TS, JS, Python, Java | 이름 해석 그래프 | 없음 |
| tree-sitter-graph | Rust | MIT OR Apache-2.0 | crate | 0.12.0 (2024-12-11), 멈춤 | 규칙을 사람이 씀 | 사람이 쓴 그래프 | 없음. 직접 구축용 |
| codegraph (colbymchenry) | TypeScript (+Rust kernel) | MIT | 없음 (npm, cdylib) | v1.6.7 (2026-11-30) | 여러 언어 (README 목록) | 색인 그래프 저장 | 없음 |
| codegraph-rust (Jakedismo) | Rust | 파일 없음 | 없음 (crates.io 없음) | 판 없음, 2026-10-12 push | 11개 (parser Cargo.toml) | 그래프 + 임베딩 + LSP | 없음 |
| codegraph (crates.io, anvanster) | Rust | Apache-2.0 | crate | 0.2.0 (2026-02-15), 저장소 404 | - | 그래프 저장소 | 없음 |
| srgn | Rust | MIT | 명령줄 도구 | 0.14.4 (2026-11-15) | 7개 (Java·Kotlin·JS 없음) | 언어 범위 찾기 | 낮음 |
| difftastic | Rust | MIT | 실행 파일만 | 0.72.0 (2026-10-29) | 많음 (문법 직접 담음) | 구조 diff | 없음 |
| semgrep | OCaml | LGPL-2.1 | 없음 | 활발, 이슈 1,008 | 여러 언어 | 패턴 검사 | 없음. 라이선스 |
| syn, ra_ap_syntax | Rust | MIT OR Apache-2.0 | crate | 활발 | Rust 하나 | 정확한 Rust 구문 | 한 언어만 |
| oxc_parser, swc_ecma_parser | Rust | MIT, Apache-2.0 | crate | 활발 | JS·TS | 정확한 JS·TS 구문 | 한 언어만 |
| ruff_python_parser | Rust | MIT | crate | 0.0.23 (2026-11-19) | Python 하나 | 정확한 Python 구문 | 한 언어만 |
| graphify (analyzers.md X100-X109) | Python | Apache-2.0 | 없음 | 석 달 판 70개 | 약 40개 | 그래프 파일 | 없음 |

시험한 두 후보의 비용은 아래와 같다.

| 항목 | ast-grep outline (sg6) | tree-sitter tags (tsa, p_six) |
|---|---|---|
| 실행 파일 증가 (빈 실행 파일 대비) | 6개 언어 + YAML 8.95MB | 6개 언어 7.08MB, Kotlin 더하면 12.89MB |
| 깨끗한 빌드 | 7.7초 | 5.5초 |
| engine/crates Rust 28,282줄 | 80ms | 140ms (파싱 두 번) |
| bake TS·JS 34,164줄 | 160ms | 262ms |
| #Symbol 자리 16곳 | 15곳 정의, Store는 impl 줄 | 같음 |
| 두 자리 관계 4개 | 4개 | 4개 |
| import | 규칙이 줌, 맨 위만 (389/420) | vg가 노드 종류 목록으로 (420/420) |
| 테스트 이름 | 정의 이름 + 짧은 vg 코드 | 정의 이름 + 짧은 vg 코드 |
| 같은 입력 같은 출력 | 예 | 예 |

## 제안

정의 줄 찾기와 문자열 가리기 두 질문을 함께 고르는 제안이다. 예시는 앞 연구와 같다. 개념 지도에 "주문 → src/order.rs", "환불 요청 → src/refund.rs"가 있다. 설계 관계는 "주문 가진다 환불 요청"이다. 불변 조건 I-3은 "환불 금액은 결제 금액을 넘지 않는다"이다. I-3을 덮는 수용 기준의 check는 src/refund.rs다.

세 옵션 모두 같은 것이 있다. 줄 번호는 실행마다 새로 계산해 보여 주기만 하고 어디에도 적지 않는다(줄 번호 질문의 답). 자리는 \`path#Symbol\`로 적는다. vg는 결과를 저장하지 않는다. 분석기가 다루지 않는 언어의 파일은 #Symbol 판정을 "확인 못 함"으로 보고하고, 파일만 적은 자리는 파일이 있는지만 본다(파일만 적은 자리 질문의 답).

### 옵션1 (추천). ast-grep 라이브러리와 outline 기본 규칙을 vg-verify에 넣는다

vg가 할 일:
- vg-verify에 ast-grep-core, ast-grep-language, ast-grep-outline을 넣는다. ast-grep-language는 \`default-features = false\`로 두고 Rust, TypeScript, JavaScript, Python, Go, Java, YAML 문법 feature만 켠다. Kotlin은 5.81MB라 처음에는 켜지 않는다.
- 세 crate의 판은 \`=0.51.3\`처럼 정확히 고정한다. outline이 실험 기능이기 때문이다(X122). 언어마다 작은 예제 파일을 두고 뽑은 정의와 import를 고정값과 맞추는 테스트를 둔다. 판을 올릴 때 이 테스트가 규칙 변화를 잡는다.
- 기본 규칙은 \`---\`로 나눠 하나씩 읽는다(X124).
- 지도, at, check에 나온 파일만 한 번씩 읽고 파싱한다. 파일마다 메모리 사실표를 만든다. 정의(이름, 종류, 줄)와 import 항목은 outline에서, 코드 속 이름과 호출은 주석·문자열 밖의 identifier 잎 노드에서, 문자열 속 경로는 문자열 노드에서 얻는다.
- 판정은 지금 설계(line-finding.md 옵션1)와 같은 집합 연산이다. 자리 판정은 "그 파일 정의에 이름이 있다"다. 관계 판정은 "A의 import나 코드 속 이름이 B의 파일 이름이나 B가 정의한 이름을 담는다, 또는 A의 문자열이 B의 경로를 담는다"다(X133).
- D2를 "근거는 코드 한 줄이다. 주석과 문자열 속 이름은 근거가 아니다. 다른 파일의 경로는 문자열 속에서도 근거다"로 고친다. 이것은 파서가 판단하므로 가리기 표는 만들지 않는다.

예:
- 자리 \`src/refund.rs#RefundRequest\`는 outline 항목 \`pub struct RefundRequest { … }\`로 Convergence다. 누가 정의를 지우고 \`/// struct RefundRequest는 payment.rs로 옮겼다\` 주석만 남기면 Absence다(X138).
- "주문 가진다 환불 요청"은 src/order.rs 1줄 \`use crate::refund::{RefundRequest, request_refund};\`로 Convergence다. 이 줄을 \`// use …\`로 끄고 \`log::info!("refund requested")\`만 남기면 Absence다(X138).
- I-3은 check 파일 src/refund.rs의 테스트 함수 \`fn i3_refund_never_exceeds_payment()\`를 정의 이름으로 찾는다. 결과 줄은 "I-3 Convergence src/refund.rs fn i3_refund_never_exceeds_payment() {"다. 테스트가 통과했는지는 vg가 돌리지 않고 테스트 결과에 맡긴다(불변 조건 질문의 답).

사람이 손으로 할 일:
- 스펙 작성자: 지금과 같다. 자리를 \`path#Symbol\`로 적고 줄 번호는 적지 않는다.
- 개발자: I-3 테스트 이름을 ID 규격대로 짓는다(\`i3_…\`, TS는 \`test('I-3: …')\`). bake 테스트 제목은 이미 수용 기준 ID로 시작한다(X139).
- vg를 고치는 사람: ast-grep 판을 올릴 때 예제 테스트를 돌리고 바뀐 규칙을 확인한다.

비용:
- 실행 파일이 8.95MB 커진다(X128). 지금 vg 11.2MB가 약 20MB가 된다.
- 빌드에 C 컴파일이 들어간다. 이 저장소는 macOS 러너에서만 빌드하므로 지금 문제는 없다(X129, X130).
- engine/crates 크기 저장소 전체를 읽어도 80ms다(X135). 실제로는 지도·at·check 파일만 읽으므로 더 적다.

잃는 것:
- outline은 파일 맨 위 항목과 그 바로 아래만 본다. 함수 안 정의와 \`mod tests\` 안의 use는 정의나 import로 나오지 않는다(X123). 테스트 함수는 mod 안 함수 규칙으로 잡힌다(X138).
- re-export와 이름 해석은 하지 않는다. 같은 이름의 다른 symbol은 여전히 파일 단위로만 가른다(X122, X133).
- 실험 기능에 기댄다. 규칙이 바뀌면 판을 올릴 때 결과가 바뀔 수 있다. 그때 예제 테스트가 실패해서 알린다.
- 켜지 않은 언어(Kotlin, Swift, C# 등)의 #Symbol 자리는 "확인 못 함"이다. 켜려면 feature 한 줄을 더하고 크기를 낸다.

받치는 사실: X120, X121, X122, X123, X124, X128, X129, X130, X131, X132, X133, X135, X136, X137, X138, X139, X148

### 옵션2. tree-sitter와 문법 crate의 tags 질의를 넣고, import는 노드 종류 목록으로 잡는다

vg가 할 일:
- vg-verify에 tree-sitter, tree-sitter-tags와 문법 crate 6개(Rust, TypeScript, JavaScript, Python, Go, Java)와 YAML을 넣는다.
- 정의와 호출 참조는 각 문법 crate가 내는 \`TAGS_QUERY\`로 뽑는다. 질의는 문법 저장소가 관리한다(X125).
- import는 tags가 주지 않으므로(X125) 노드 종류 이름 목록을 vg 상수로 둔다. 시험에서는 \`use_declaration\`, \`import_statement\`, \`import_from_statement\`, \`import_declaration\`, \`import_spec\`, \`import_header\`, \`extern_crate_declaration\`과 source가 있는 \`export_statement\`였다.
- 질의는 구문 트리 하나에 직접 돌려 파싱을 한 번으로 줄인다(X135).
- 판정과 D2 변경은 옵션1과 같다.

예:
- \`src/refund.rs#RefundRequest\`는 tags의 \`definition.class\`로 Convergence다(X126).
- "주문 가진다 환불 요청"은 \`use_declaration\` 노드 1줄로 Convergence다. 함수 안 use도 잡는다.
- I-3은 tags가 낸 함수 정의 \`i3_refund_never_exceeds_payment\`로 찾는다.

사람이 손으로 할 일:
- 스펙 작성자와 개발자는 옵션1과 같다.
- vg를 고치는 사람: 언어를 더할 때 문법 crate가 tags 질의를 내는지 보고, import 노드 종류 이름을 목록에 더한다. Kotlin은 tags 질의를 상수로 내지 않아 파일을 따로 담아야 한다(X125).

비용:
- 실행 파일이 7.08MB 커진다(X127).
- 빌드 C 컴파일은 옵션1과 같다.
- 시험에서 140ms였다. 파싱을 한 번으로 줄이면 옵션1과 비슷해질 것으로 본다. 이것은 재지 않았다.

잃는 것:
- import 목록과 언어마다 다른 TAGS_QUERY 조합(TypeScript는 JavaScript 질의를 이어 붙여 썼다)을 vg가 들고 있어야 한다. 작지만 언어별 규칙이다. 사람이 원하지 않은 방향에 조금 가깝다.
- tags의 종류 이름은 struct를 class라고 낸다(X126). 결과 글만 다르고 판정은 같다.
- 문법 crate 판이 tree-sitter 판과 어긋나면 컴파일이 실패한다. ast-grep은 이 조합을 대신 맞춰 낸다.

받치는 사실: X125, X126, X127, X129, X130, X131, X132, X133, X135, X136, X137, X148

### 옵션3. 분석기를 넣지 않고, 언어 표 가리기와 정규식을 쓴다 (analyzers.md Q2 옵션1)

vg가 할 일:
- analyzers.md의 추천대로 tokei 꼴 언어 표와 규칙 셋으로 문자열과 주석을 공백으로 가린 뒤, 정의 키워드 정규식과 aho-corasick으로 찾는다.

예:
- \`src/refund.rs#RefundRequest\`는 가린 글의 \`pub struct RefundRequest\` 줄로 Convergence다.
- 주석으로 끈 \`// use crate::refund::…\`는 가린 글에서 사라져 Absence다.

사람이 손으로 할 일:
- 스펙 작성자와 개발자는 옵션1과 같다.
- vg를 고치는 사람: 언어마다 따옴표·주석 표 한 줄, 정의 키워드, Rust 글자 값이나 JS 정규식 값 같은 예외 규칙을 손으로 적고 고친다.

비용:
- 실행 파일 증가는 거의 없다. regex와 aho-corasick은 이미 있다.
- 가리기 7ms, 찾기 2~10ms다(analyzers.md X118, line-finding.md X79).

잃는 것:
- 언어 표와 예외 규칙은 vg가 손으로 쓴 언어별 분석기다. 사람이 5차 답에서 하지 않겠다고 한 일이다.
- Go의 받는 쪽이 앞에 오는 method, Python의 대입 정의처럼 키워드 목록 밖의 정의를 놓친다.
- JS 정규식 값 규칙은 휴리스틱이다. 세 저장소에서는 틀린 적이 없었지만 보장은 없다(analyzers.md X113, X114).

받치는 사실: X132, X137, analyzers.md X110-X118, line-finding.md X79

### 추천 이유

사람이 찾은 후보 중 넣을 수 있는 것은 ast-grep 하나다. codegraph 두 개는 색인을 저장하는 별도 프로그램이고(X141, X142), stack-graphs는 보관되었고, tree-sitter-graph는 직접 구축용이다(X140). ast-grep outline은 정의와 import를 언어 14개에 대해 이미 규칙으로 담고 있어, vg가 언어별 코드를 쓰지 않아도 된다(X121). 시험에서 지난 스펙 자리와 관계를 모두 맞혔고(X132, X133), 주석과 문자열 문제를 파서가 풀었다(X137, X138). 가장 큰 위험은 outline이 실험 기능이라는 점이다(X122). 정확한 판 고정과 예제 테스트로 그 위험을 판 올림 순간으로 모은다. outline이 쓸 수 없게 되더라도 같은 tree-sitter 문법을 쓰므로 옵션2로 옮기는 비용이 작다.
