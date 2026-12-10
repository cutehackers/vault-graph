# 줄 찾기 방법을 grep 밖에서 다시 보기

사람이 ripgrep crate를 넣을지 묻는 질문을 다시 열었다. 사람은 "grep이라는 방법에 갇히지 말고, 확인의 본질과 성능을 보고 더 나은 방법이 있는지" 보라고 했다. 그래서 줄 찾기 방법 여섯 가지를 바깥 자료와 이 저장소 측정으로 비교했다. 이 저장소는 commit d392b91의 작업 트리를 읽었고, bake 저장소는 commit a3bbec2를 읽었다. 측정은 이 Mac(Apple Silicon)에서 했다. 실험 crate는 scratchpad의 `tsbench` 폴더에 만들었고 저장소에는 넣지 않았다. 웹 문서는 2026-12-10에 읽었다.

## 확인이 지켜야 하는 것

### X70. 스펙 초안은 이 확인의 일을 "약속이 지금 코드에 있는지 보고, 근거를 코드 한 줄로 보여 주고, 깨졌으면 기본 브랜치 앞에서 멈춘다"로 적었다
- source: docs/specs/2026-12-10-spec-verification-ripgrep/spec.html:274, :278, :377 (작업 트리, 아직 commit 안 됨)

초안은 두 틀림의 값이 다르다고 가정했다. 없는 것을 있다고 보면 사람이 근거 줄을 보고 알아챈다. 있는 것을 없다고 보면 CI가 괜히 실패하고 사람이 확인을 끈다. 확인 중 띄우는 외부 프로그램은 git 하나로 정했다.

### X71. Reflexion 원 논문은 소스 모델을 따로 뽑는 도구에 맡기고, 판정은 지도를 거친 집합 연산으로 한다
- source: G. C. Murphy, D. Notkin, K. Sullivan, "Software Reflexion Models: Bridging the Gap between Source and High-Level Models", SIGSOFT FSE 1995, 2쪽, 6쪽. https://www.cs.ubc.ca/~murphy/papers/rm/reflexion_model_fse95.pdf

NetBSD 예에서 호출 관계는 Field의 상호 참조 도구(xrefdb)와 작은 awk 스크립트로 뽑았다. 뽑은 결과는 "호출하는 함수, 불리는 함수, 두 함수의 파일과 폴더" 튜플 15,000개 남짓이다. 판정은 튜플을 지도로 고수준 개체에 옮긴 뒤 교집합과 차집합으로 Convergence, Divergence, Absence를 정한다.

### X72. Reflexion 원 논문은 판정이 코드의 뜻을 모르는 "문법 수준"이라고 밝히고, 목표를 "일에 충분한" 모델로 둔다
- source: 같은 논문 8쪽("6 Discussion", "Syntactic Models")

논문은 reflexion model이 "computed without any knowledge of the intended semantics"라고 적었다. 고수준 모델과 소스 모델을 맞대는 것이 말이 되는지는 엔지니어의 책임이라고 했다. 두 사용자는 처음에 호출 관계를 쓰다가 전역 데이터 참조를 더했고, 화살표의 뜻이 "부른다"에서 "주고받는다"로 바뀌었다.

### X73. Reflexion 사례 하나는 파일 import 관계만으로 소스 모델을 만들었다
- source: 같은 논문 7쪽("System Understanding")

워싱턴 대학 컴파일러 사례는 "extracted Ada file imports relation"을 컴파일러의 통상 구조와 맞댔다. 거의 모든 개체 쌍 사이에 의미 있는 Divergence가 나왔다. 그래서 import 줄만 보는 소스 모델도 Reflexion이 받아들인 방식이다.

### X74. Reflexion 도구는 C 120만 줄을 2분 13초에 계산했고, Absence가 지도가 덜 적혀서 생겼는지 사람이 따로 조회한다
- source: 같은 논문 8~9쪽(Table 1, "Querying Reflexion Models")

Excel은 튜플 119,637개, 지도 971줄, 고수준 개체 15개였고 SPARC 20/50에서 2:13이 걸렸다. 논문은 두 번째 조회로 "absences in the computed reflexion model are the result of incompleteness in the map"인지 본다고 했다. 지도에 걸리지 않은 것을 따로 보이는 일이 판정의 일부다.

### X75. 같은 저자들은 소스 모델을 문법 분석기 대신 어휘 패턴으로 뽑는 방법(LSME)을 따로 냈고, 컴파일되지 않는 코드에서도 돈다고 했다
- source: G. C. Murphy, D. Notkin, "Lightweight Lexical Source Model Extraction", ACM TOSEM 5(3):262-292, 1996, 초록. https://www.cs.ubc.ca/~murphy/papers/lsme/tosem.html

초록은 이 방법이 "tolerant in that there are few constraints on the condition of the artifacts"라고 적었다. 저자들은 C, C++, CLOS, Eiffel, TCL과 구조화 데이터에서 파일 의존, 이벤트 상호작용, 호출 그래프를 뽑았다. 문법 분석기 방식의 제약과 깨지기 쉬움을 피하는 길로 소개한다. 본문 PDF는 스캔 이미지라 읽지 못했다.

## 방법별 사실

### X76. tree-sitter의 tags 질의는 정의와 참조에 역할과 종류를 붙이고, GitHub의 검색 기반 코드 탐색이 이것을 쓴다
- source: https://tree-sitter.github.io/tree-sitter/4-code-navigation.html , https://docs.github.com/en/repositories/working-with-files/using-files/navigating-code-on-github

tags 질의는 `@definition.class`, `@definition.function`, `@reference.call`, `@reference.implementation` 같은 이름을 쓴다. tree-sitter 문서는 "A notable application of this is GitHub's support for search-based code navigation"이라고 적었다. GitHub 문서는 이 탐색이 "searches all definitions and references across a repository to find entities with a given name"라고 한다. 같은 이름의 다른 정의를 가리지 않는 이름 검색이다. GitHub 목록의 언어는 21개다.

### X77. tree-sitter 문법 crate 6개의 tags 질의 중 import를 참조로 잡는 것은 없다
- source: 명령 `grep -c -i import ~/.cargo/registry/src/*/tree-sitter-<언어>-*/queries/tags.scm` (rust 0.24.2, python 0.25.0, typescript 0.23.2, javascript 0.25.0, go 0.25.0, java 0.23.5)

rust, python, typescript, javascript, java는 import 줄이 0개다. go만 `(import_declaration (import_spec) @name)` 한 줄이 있고, 역할(definition이나 reference)이 붙지 않는다. Rust tags 질의에는 `use`, `const`, `static`도 없다. 그래서 "A가 B를 쓴다"를 tags로 보려면 import 질의를 언어마다 vg가 써야 한다.

### X78. tree-sitter와 Rust 문법 하나를 넣으면 실행 파일이 1.34MB 커지고, 문법 6개면 5.57MB 커진다
- source: scratchpad에서 `cargo build --release`(strip=true)로 세 crate를 만들고 `ls -l`로 잼. regex와 aho-corasick만 쓴 것 1,757,936바이트, 여기에 tree-sitter 0.27.2·tree-sitter-tags·tree-sitter-rust를 더한 것 3,102,320바이트, 문법 6개(rust, python, typescript/tsx, javascript, go, java)를 더한 것 7,324,896바이트

tree-sitter crate와 문법 crate는 모두 MIT다. 문법 crate는 build script가 C 파일(parser.c)을 `cc` crate로 컴파일한다. engine/Cargo.lock:205에는 `cc`가 이미 있다. 지금 설치된 vg 실행 파일은 11,210,512바이트다(`ls -l $HOME/.local/bin/vg`).

### X79. engine/crates 전체에서 tree-sitter tags는 73~92ms, 정규식 정의 찾기는 2~3ms, aho-corasick 이름 찾기는 7~10ms 걸렸다
- source: scratchpad의 측정 프로그램을 `engine/crates`에 두 번씩 돌림. 대상은 .rs 71개, 28,282줄, 959,342바이트

파일 읽기는 1.8~3.6ms였다. 정의 키워드 정규식은 2~3ms에 정의를 찾았고, 그중 네 글자 이상인 이름은 1,445개였다. 그 1,445개 이름을 aho-corasick 하나로 모든 줄에서 찾는 데 7~10ms가 걸렸고 22,659번 맞았다. tree-sitter는 파싱과 tags 질의에 73~92ms가 걸렸다. 둘 다 사람이 느끼는 시간 아래다.

### X80. 이 저장소의 #Symbol 자리 18개에서 tree-sitter tags와 정의 키워드 정규식의 판정은 같았다
- source: scratchpad의 `tsat` 프로그램에 docs/specs/*/spec.html의 #Symbol 자리 18개를 넘김 (d392b91)
- basis: X7

17개는 tags가 정의(function, method, class)로 찾았다. `engine/crates/vg-store/src/intent.rs#Store`는 tags도 `reference.implementation`(216줄 `impl Store`)만 찾았다. research/measure.md X7의 정규식 결과와 같다. 지난 스펙의 자리로는 tree-sitter가 판정을 하나도 바꾸지 않는다.

### X81. 정의 키워드 정규식이 맞은 1,817줄 중 9줄만 문자열 안이었고 주석 안은 0줄이며, use 줄 420개는 모두 코드였다
- source: scratchpad 측정 프로그램. 정규식 `\b(fn|struct|enum|trait|type|const|static|mod|impl)\s+이름`이 맞은 자리를 tree-sitter 구문 트리에서 주석·문자열 노드 안인지 판정 (engine/crates, d392b91)

문자열 안 9줄 중 8줄은 테스트가 임시 파일에 쓰는 가짜 코드다. 예는 engine/crates/vg-cli/tests/links.rs:130의 `write(dir.path(), "src/refund.rs", "fn validate() {}\n");`이다. 나머지 1줄은 문서 문자열 속 "type is"다. 주석 속 이름은 research/measure.md와 스펙의 실패 블록(이름이 주석이나 문자열에만 있다)이 걱정한 것보다 드물었다.

### X82. 정의된 이름 1,461개 중 112개(7.7%)는 둘 이상의 파일에서 정의되고, src 파일 57개 중 파일 이름이 겹치는 것이 13개다
- source: X81과 같은 프로그램, `git ls-files '*.rs' | grep /src/ | xargs -n1 basename | sort | uniq -c` (engine/crates, d392b91)
- basis: X81

여러 파일이 정의하는 이름은 `tests`(17곳), `make_evidence`(9곳), `run_vg`(8곳), `run_git`(7곳) 같은 테스트 도우미가 위에 있다. 파일 이름은 `lib.rs` 5개, `intent.rs` 4개, `error.rs` 4개가 겹친다. 그래서 "파일 이름으로 B를 가리킨다"는 규칙은 `intent`라는 이름만으로 어느 crate의 intent.rs인지 모른다.

### X83. crate 사이 파일 쌍에서 import 줄이 B의 파일 이름을 담은 쌍은 10개, B가 정의한 이름을 담은 쌍은 131개이고, 둘이 겹치는 쌍은 없다
- source: REPL에서 engine/crates의 src 파일 57개마다 여러 줄 use 문을 한 줄로 합치고, 다른 crate 파일 B에 대해 use 문이 B의 crate 이름과 함께 (가) B의 파일 이름 또는 (나) B가 `pub`으로 정의한 이름을 담는지 셈 (d392b91)

예: engine/crates/vg-verify/src/intent.rs:1은 `use vg_model::{BlockKind, KindId, SpecBlock, SpecExport, TermId, Triple};`이다. `SpecExport`는 engine/crates/vg-model/src/intent.rs:144에 정의되지만 줄에 `intent`는 없다. vg-model은 engine/crates/vg-model/src/lib.rs:20에서 `pub use intent::{`로 이름을 crate 뿌리에 다시 내보낸다. 거꾸로 `use vg_model::{..., turtle, vocab};`처럼 모듈 이름을 가져오는 줄은 (나)로 잡히지 않는다. 두 규칙을 함께 써야 한다.

### X84. 지난 스펙의 자리가 둘인 관계 4개 중 import 줄로 잡히는 것은 2개이고, 나머지 2개는 YAML이 셸 스크립트 경로를 부르는 줄이다
- source: REPL에서 M 블록 data-at의 첫 파일에서 import 꼴 줄(use, import, from, mod)과 아무 줄을 각각 찾음 (d392b91)

engine/crates/vg-store/src/intent.rs:7은 모듈 이름 `turtle`로 잡힌다. engine/crates/vg-verify/src/intent.rs:2는 B가 정의한 `Ontology`로 잡힌다. .github/workflows/ci.yml:31과 .github/workflows/release.yml:67은 import 꼴이 아니고 스크립트 경로를 적은 `run:` 줄이다. import 꼴만 보면 이 둘은 Absence로 잘못 실패한다.

### X85. 이 저장소 src에는 use 없이 `crate::모듈::함수`로 바로 부르는 줄이 42개, `use …::*;` 줄이 15개 있다
- source: `rg --pcre2 -c '^(?!\s*(pub…)?use\b)(?!\s*//).*\b(?:crate|vg_[a-z]+)::[a-z_]+::' -g '!**/tests/**'`, `rg -c '^\s*use .*::\*;'` (engine/crates, d392b91)

예: engine/crates/vg-cli/src/setup.rs:417은 `let sharing = crate::sharing::find_sharing(&dir);`이다. 이런 줄은 import 꼴이 아니지만 모듈 이름 `sharing`을 담는다. `use …::*;` 줄은 이름을 담지 않고 모듈 이름만 담는다.

### X86. universal-ctags는 GPL-2.0인 외부 C 프로그램이고, 참조 태그는 기본으로 꺼져 있고 언어마다 일부만 된다
- source: https://github.com/universal-ctags/ctags , https://raw.githubusercontent.com/universal-ctags/ctags/master/man/ctags.1.rst.in , 명령 `ctags --version` → "illegal option -- -"

매뉴얼은 참조 태그를 `--extras=+r`로 켜고, "Role … is not implemented widely yet"이라고 적었다. JSON 출력은 libjansson으로 빌드했을 때만 된다. 이 Mac의 `/usr/bin/ctags`는 Xcode의 BSD ctags라 universal-ctags 옵션을 모른다. vg가 이것을 부르면 스펙 I-2(외부 프로그램은 git 하나)를 깬다.

### X87. 정밀한 색인(SCIP)은 언어마다 따로 도는 indexer가 만들고, GitHub의 stack-graphs는 2025-09-09에 보관 처리되었다
- source: https://github.com/sourcegraph/scip , https://github.com/github/stack-graphs

SCIP 저장소는 scip-java, scip-typescript, rust-analyzer, scip-clang, scip-python 같은 언어별 indexer를 적는다. stack-graphs 저장소는 "This repository was archived by the owner on Sep 9, 2025"와 "no longer supported or updated by GitHub"를 보인다. 둘 다 설계문서가 거절한 코드 맵이고 언어별 분석기다.

### X88. git grep은 작업 트리의 추적 파일, index, 또는 지정한 commit tree를 찾고, 추적하지 않는 새 파일은 `--untracked`를 줘야 찾는다
- source: https://git-scm.com/docs/git-grep , 명령 `git grep -P -n 'fn\s+import_intent\b' -- engine/crates` → engine/crates/vg-store/src/intent.rs:330 한 줄

`-w`는 단어 경계, `-f <file>`은 패턴 여러 개, `<tree>`는 checkout 없이 다른 commit을 찾는다. `-P`는 "optional compile-time dependency"라서 git 빌드에 따라 없을 수 있다. 이 Mac의 git 2.54.0(Apple Git-157)에는 있었다. 출력은 `경로:줄:글`이고 vg가 글을 잘라 읽어야 한다.

### X89. 프로세스 하나를 띄우는 값이 이 저장소 전체를 읽는 값과 비슷하다
- source: `/usr/bin/time -p sh -c 'for i in $(seq 20); do …; done'` 20번 평균 (engine/crates, d392b91)
- basis: X79

`vg --version` 4ms, `rg -c -w 'fn|struct|impl'` 8ms, `git diff --name-only d392b91~6 d392b91` 8ms, `git grep -c -w -E …` 11ms, `git grep -n -w -f <5개 패턴> d392b91~6 -- engine/crates` 10ms, `cat`으로 .rs 71개 읽기 13ms였다. X79의 프로세스 안 읽기(2~4ms)와 견주면 git grep으로 바꿔도 빨라지지 않는다.

### X90. aho-corasick은 workspace에 이미 있고, 이름이 많으면 빠른 앞거르기를 끄고 자동기계만 쓴다
- source: engine/Cargo.toml:33@d392b91, engine/crates/vg-build/Cargo.toml:16@d392b91, engine/Cargo.lock:6-7@d392b91, https://docs.rs/aho-corasick/latest/aho_corasick/
- basis: X79

engine/Cargo.lock의 aho-corasick은 1.1.5이고 라이선스는 "Unlicense OR MIT"다. MIT로 deny.toml을 통과한다. 문서는 앞거르기가 "generally only apply when the number of patterns is small (less than ~100)"이라고 적었다. X79에서 이름 1,445개로도 10ms 안이었다. vg-verify가 쓰려면 Cargo.toml에 workspace 줄 하나를 더하고, Cargo.lock은 바뀌지 않는다.

### X91. 최근 기능 PR 3개는 지난 스펙 자리 30개 중 11~14개의 파일을 바꿨다
- source: `gh pr list --state merged --limit 40 --json number,files`의 파일 목록과 docs/specs/*/spec.html의 data-at 경로를 맞춤 (d392b91, 이번 스펙 제외)

PR #57은 11개, #58은 11개, #59는 14개 자리의 파일을 바꿨다. #59는 앞선 두 스펙의 자리 9개도 건드렸다. PR #56(CI)은 자리 4개를 모두 바꿨다. 자리는 자주 바뀌는 파일에 몰린다. 그래서 바뀐 파일만 다시 보는 방식은 확인 수를 절반 남짓으로만 줄인다. 스펙이 없던 PR #20~#52는 #21과 #50의 1개씩을 빼면 자리 0개였다.

### X92. 이 저장소 CI는 main push에도 돌고 전체 history를 받지만, Intent 확인은 아직 main에서 돈 적이 없다
- source: .github/workflows/ci.yml:3-7@d392b91, .github/workflows/ci.yml:23-25@d392b91, research/code.md X1, research/concept-mapping.md X36
- basis: X1, X36

CI는 pull_request와 main push에서 돌고 `fetch-depth: 0`이다. 다른 저장소의 기본 checkout은 fetch-depth 1이라 merge-base를 못 찾을 수 있다. 지금 vg verify는 Intent layer를 읽지 않는다. 그래서 "기본 브랜치는 이미 확인했다"는 전제는 이 기능이 처음 들어가는 날 성립하지 않는다.

### X93. bake verify는 commit하지 않은 작업 트리에서도 돌고, handoff만 깨끗한 트리를 요구한다
- source: bake lib/node/commands/delivery.ts:68@a3bbec2, :186@a3bbec2, :211-212@a3bbec2

verify 기록은 `dirty: !isClean(cwd)`를 남긴다. handoff는 "working tree is not clean"이면 막고, 더러운 트리에서 돈 verify는 받지 않는다. 사람이 정한 대로 bake verify가 vg verify를 부르면, vg는 아직 add하지 않은 새 파일을 볼 수 있어야 한다.

## 제안

### 이 확인의 본질

사람에게 보장할 것은 하나다. "승인된 스펙이 코드에 있다고 한 약속이 지금 작업 트리에 있다. 판정마다 열어 볼 줄이 하나 있다. 깨진 약속이 있으면 vg verify가 1로 끝난다." Reflexion으로 말하면 이 일은 세 부분이다(X71). 코드에서 사실을 뽑는 일, 지도로 개념에 옮기는 일, 집합으로 비교하는 일이다. 지도는 이미 정했다(.vg 개념 지도). 비교는 집합 연산이라 방법을 고를 일이 없다. 고를 것은 "사실을 뽑는 방법" 하나다.

측정으로 보면 속도는 고를 기준이 아니다. 이 저장소 전체를 프로세스 안에서 읽고 찾는 데 10ms 남짓이고, 프로세스 하나를 띄우는 값과 비슷하다(X79, X89). 정밀도도 생각보다 문제가 작다. 정의 패턴이 문자열 안에서 맞은 것은 0.5%였고 주석은 없었다(X81). tree-sitter는 지난 자리 18개에서 판정을 하나도 바꾸지 않았다(X80). 실제로 판정을 틀리게 하는 것은 줄 찾기 도구가 아니라 "B를 무엇으로 찾느냐"는 규칙이었다. 파일 이름만 보면 crate 사이 연결 141쌍 중 10쌍만 잡혔다(X83). import 꼴만 보면 YAML이 스크립트를 부르는 관계 2개가 잘못 실패한다(X84). 그래서 아래 추천은 도구를 바꾸기보다 "뽑을 사실"을 바로 정하는 데 무게를 둔다.

바뀐 파일만 다시 보는 방식은 옵션에서 뺐다. 자리는 자주 바뀌는 파일에 몰려 PR마다 37~47%를 다시 봐야 한다(X91). 아끼는 시간은 몇 ms다(X89). 대신 "기본 브랜치는 이미 확인했다"는 전제가 첫날부터 틀리다(X92). 다른 저장소의 얕은 checkout에서는 기준 commit도 없다. 불변 조건의 테스트 결과는 어느 파일이 바뀌어도 달라진다. 바뀐 파일 정보는 Divergence를 찾을 때만 쓴다(스펙 D9, D15 그대로). universal-ctags(X86)와 SCIP·stack-graphs(X87)도 뺐다. 앞의 것은 git 말고 다른 외부 프로그램을 요구하고, 뒤의 것은 거절한 코드 맵이다.

예시는 앞 연구와 같다. 개념 지도에 "주문 → src/order.rs", "환불 요청 → src/refund.rs", "결제 → src/payment.rs"가 있다. 설계 관계는 "주문 가진다 환불 요청"이다. 불변 조건 I-3은 "환불 금액은 결제 금액을 넘지 않는다"이다.

### 옵션1 (추천). 지도에 든 파일을 한 번 읽어 "줄 사실표"를 메모리에 만들고, 판정은 그 표 위의 집합 연산으로 한다

vg가 할 일:
- vg verify가 돌 때마다 지도에 든 파일, at 파일, check 파일을 작업 트리에서 한 번씩 읽는다. git에 add하지 않은 새 파일도 읽는다(X93).
- 파일마다 한 번 훑어 세 종류의 줄 사실을 만든다. 정의 줄(D13의 키워드), 연결 줄, 불변 조건 ID 줄이다. 연결 줄은 import 꼴 줄(D15의 목록)과 `모듈::` 경로를 담은 줄과 다른 파일의 경로를 담은 줄이다(X84, X85).
- 이름 찾기는 aho-corasick 하나로 한다. 찾는 이름은 개념마다 "파일 이름(확장자 뺀 것), 그 파일들이 정의한 이름, 경로"다(X83). 둘 이상의 개념이 정의하는 이름은 관계 근거로 쓰지 않는다(X82).
- 사실표는 메모리에만 두고 버린다. 파일을 쓰지 않으니 스펙 I-4와 코드 맵을 두지 않는다는 결정을 지킨다.
- 판정은 Reflexion 집합 연산이다. 관계 "A rel B"는 A 파일들의 연결 줄 중 B의 이름이나 경로를 담은 줄이 있으면 Convergence이고, 없으면 Absence다. #Symbol 자리는 그 파일의 정의 줄로 본다. 불변 조건은 invariant-evidence.md 옵션1의 테스트 이름 줄로 본다.
- 매번 모든 항목을 본다. Divergence만 merge-base부터 HEAD까지 더한 줄에서 찾는다.
- 의존성은 이미 workspace에 있는 regex와 aho-corasick뿐이다(X90). 외부 프로그램은 git 하나다.

예:
- 한 번 훑은 사실표에 `src/order.rs:3 연결 use crate::refund::RefundRequest;`가 들어간다. 이 줄은 "환불 요청"의 파일 이름 `refund`와 정의 이름 `RefundRequest`를 모두 담는다. 이 관계은 이 줄을 근거로 Convergence다.
- 누가 `src/lib.rs`에서 `pub use refund::RefundRequest;`로 다시 내보내고 order.rs를 `use crate::RefundRequest;`로 바꿨다고 하자. 파일 이름 규칙만으로는 Absence가 된다. 정의 이름 규칙이 있어 Convergence가 유지된다(X83).
- order.rs가 use 없이 `crate::refund::cap(amount)`처럼 바로 부르면 `모듈::` 경로 줄로 Convergence다(X85).
- 테스트 `fn i3_refund_never_exceeds_payment()`가 tests/refund.rs에 있으면 같은 훑기에서 I-3의 ID 줄로 잡힌다. JUnit 보고서가 주어지면 통과 여부를 붙인다.
- 개발자가 src/refund.rs에 `use crate::payment::Payment;`를 더했고 "환불 요청 → 결제" 관계가 스펙에 없으면, 그 더한 줄이 Divergence로 나온다.

사람이 손으로 할 일:
- 스펙 작성자는 지금 정한 대로 개념 지도에 개념마다 한 줄을 적는다. 줄 번호는 적지 않는다.
- 개발자는 새로 할 일이 없다. 파일을 옮기면 지도 한 줄을 고친다.
- 근거 줄이 엉뚱하면(같은 이름의 다른 것, 문자열 속 코드) 사람이 출력에서 보고 판단한다.

잃는 것:
- 주석과 문자열 속 이름도 근거가 된다. 이 저장소에서는 정의 패턴 0.5%였다(X81).
- `use …::*;`로 가져온 이름은 그 줄에 이름이 없다. 모듈 이름만 잡힌다(X85).
- 동적 호출, 설정 파일 속 문자열 이름, 매크로가 만든 연결은 못 본다.
- 연결 줄의 꼴 목록(import 꼴, `::` 경로, 경로 문자열)은 언어 지식이 조금 든다. 언어마다 파서를 두지는 않지만, 새 언어의 import 꼴이 목록 밖이면 그 관계는 Absence가 된다.

받치는 사실: X70, X71, X72, X73, X75, X79, X80, X81, X82, X83, X84, X85, X89, X90, X91, X92, X93

### 옵션2. 판정은 옵션1과 같고, 줄 찾기를 git grep에 맡긴다

vg가 할 일:
- vg는 `git grep -n -w --untracked -f <이름 목록> -- <지도 경로들>`을 부르고 `경로:줄:글` 출력을 잘라 사실표를 만든다.
- 확인 중 띄우는 프로그램은 여전히 git 하나다. 파일 목록과 .gitignore 처리는 git이 한다.
- 원하면 `git grep … <merge-base>`로 checkout 없이 기준 commit의 사실표도 만든다. 그러면 Divergence를 "기준에 없고 HEAD에 있는 연결"로 셀 수 있다(X88).

예:
- `git grep -n -w -e RefundRequest -e refund -- src/order.rs`가 `src/order.rs:3:use crate::refund::RefundRequest;`를 돌려준다. 이 관계은 그 줄로 Convergence다.
- 개발자가 아직 add하지 않은 새 파일 `src/refund/cap.rs`는 `--untracked`가 없으면 보이지 않는다.

사람이 손으로 할 일: 옵션1과 같다.

잃는 것:
- 빨라지지 않는다. git grep 한 번이 10ms 남짓이라 프로세스 안 읽기보다 느리거나 비슷하다(X89).
- git의 출력 글 모양과 빌드 옵션(`-P`가 있는지)에 기댄다(X88). 파일 이름에 `:`가 들어가면 `-z`로 따로 처리해야 한다.
- `--untracked`를 빼먹으면 bake verify의 더러운 트리에서 새 파일을 못 본다(X93).
- git 저장소가 아니면 확인 전체가 돌지 못한다. 지금 초안은 그때도 Divergence 말고는 돈다(F4).

받치는 사실: X79, X88, X89, X93

### 옵션3. 정의 줄은 tree-sitter tags로 찾고, 연결 줄은 옵션1처럼 찾는다

vg가 할 일:
- tree-sitter와 문법 crate를 언어마다 넣는다. #Symbol 자리는 tags 질의의 `@definition.*`으로 찾는다. 주석과 문자열 속 이름은 빠진다.
- 문법이 없는 언어의 파일은 옵션1의 정규식으로 찾는다.
- 연결은 tags 질의가 import를 잡지 않으므로(X77) 옵션1과 같은 줄 찾기로 한다.

예:
- src/refund.rs#validate는 tags의 `definition.function` 줄로 Convergence다. 테스트 파일 문자열 `"fn validate() {}"`는 근거가 되지 않는다.
- 이 관계과 I-3은 옵션1과 똑같이 확인한다.

사람이 손으로 할 일:
- 스펙 작성자와 개발자는 옵션1과 같다.
- vg를 유지하는 사람은 언어를 늘릴 때마다 문법 crate를 더하고, tree-sitter 판과 문법 판을 맞춘다.

잃는 것:
- 실행 파일이 문법 하나에 1.34MB, 여섯 개에 5.57MB 커진다(X78). C 컴파일이 빌드에 들어간다.
- 스펙이 비목표로 둔 "언어별 분석기"를 들이는 셈이다. 문법과 질의가 언어마다 다르다(X76, X77).
- 지난 자리 18개에서는 판정이 하나도 바뀌지 않았다(X80). 얻는 정밀도는 문자열 속 정의 0.5%를 빼는 정도다(X81).
- 시간은 10ms 남짓에서 80~90ms로 는다. 사람이 느끼지는 못한다(X79).

받치는 사실: X76, X77, X78, X79, X80, X81
