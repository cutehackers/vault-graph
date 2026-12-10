# 언어별 분석기와 문자열 가리기

사람이 스펙 게이트 4차에서 두 가지를 물었다. 첫째는 정의 줄을 어떻게 찾을지 묻는 질문이다. "graphify의 언어별 분석기를 그대로 가져오거나 그 부분만 뽑아 다시 쓰면 어떤가, 아니면 추천안(정의 키워드 목록 + impl, 이름 경계)도 괜찮다, 먼저 이게 최선인지 확인하라." 둘째는 메모리 줄 사실표 질문이다. "추천안에 동의하지만 문자열 속 이름도 걸리는 게 걸린다. 개선할 대안이 있는가."

이 문서는 두 질문의 사실과 제안을 담는다. 이 저장소는 commit d392b91의 작업 트리를 읽었다. bake 저장소는 commit a3bbec2를 읽었다. graphify는 GitHub 기본 브랜치 v8의 commit 10e7522(2026-12-09)를 scratchpad에 얕게 받아 읽었다. graphify 실행은 scratchpad의 venv에만 graphifyy 0.9.129를 깔아 했고, 저장소 사본(scratchpad/gwork)에 돌렸다. 문자열 가리기 측정은 Python으로 짠 가리기 함수를 tree-sitter 구문 트리와 맞대어 했다. tree-sitter는 그 venv에 graphify가 깐 py-tree-sitter 0.25와 문법 패키지를 썼다. 측정 스크립트는 /private/tmp/claude-501/s/565479104229/scratchpad/scripts/mask.py 이고, Rust 시간 측정은 /private/tmp/claude-501/s/565479104229/scratchpad/maskbench 다. 저장소에는 아무것도 넣지 않았다. 웹 문서는 2026-12-10에 읽었다.

## Q1. graphify의 언어별 분석기

### X100. graphify는 Graphify-Labs가 만든 Python 도구이고, 라이선스는 Apache-2.0이며, 이 Mac에는 깔려 있지 않다
- source: https://github.com/Graphify-Labs/graphify (gh api: language Python, license Apache-2.0, default_branch v8), graphify pyproject.toml:7-13@10e7522, NOTICE@10e7522, 명령 `which graphify` → "graphify not found", `uv tool list` → graphifyy 없음

PyPI 이름은 graphifyy이고 판은 0.9.129다. 코드 폴더를 "질의할 수 있는 지식 그래프"로 바꾸는 Claude Code, Codex 같은 에이전트용 skill이다. NOTICE는 재라이선스 전에 MIT로 받은 부분이 MIT로 남는다고 적었다. 두 라이선스 모두 engine/deny.toml:6-12의 허용 목록에 있다.

### X101. graphify는 코드 파일을 모델 없이 tree-sitter로 읽고, 약 40개 언어 중 33개는 tree-sitter 문법을 쓴다
- source: graphify docs/how-it-works.md:8, :10@10e7522, README.md:552@10e7522

문서는 "Tree-sitter parses your code files and extracts classes, functions, imports, call graphs, and inline comments. This runs locally with no LLM involved."라고 적었다. 나머지 8개 언어(Dart, Apex, COBOL 등)는 자체 파서를 쓴다. 모델은 문서, PDF, 그림을 읽을 때만 부른다. 코드만 있으면 `graphify extract --code-only`가 오프라인으로 돈다.

### X102. graphify의 언어별 분석기는 질의 파일이 아니라, tree-sitter 구문 트리를 손으로 걷는 Python 함수다
- source: 명령 `find graphify -name '*.scm'` → 0개, `wc -l`: graphify/extractors/rust.py 1,284줄, extractors/engine.py 16,056줄, extract.py 15,593줄, extractors/resolution.py 6,228줄, graphify 패키지 전체 119,651줄 (@10e7522)

rust.py 첫 줄은 "Rust extractor. Moved verbatim from graphify/extract.py."다. 함수는 node.type을 하나씩 보며 정의, import, 호출 간선을 만든다(rust.py:668-742, :1024). Python, JS, Java 같은 언어는 공통 함수 `_extract_generic`(engine.py:9717)이 언어마다 tree-sitter 노드 종류 목록(`LanguageConfig`, extractors/models.py:15-55)을 받아 돈다. 그래서 "분석기만 쏙 뽑기"는 tree-sitter 노드 이름에 묶인 Python 코드를 Rust로 다시 쓰는 일이다.

### X103. graphify는 Python 3.11.5 이상과 tree-sitter 문법 패키지 25개를 필수로 깔고, scratch venv 크기는 118MB였다
- source: graphify pyproject.toml:13, :28-53@10e7522, 명령 `uv venv … && uv pip install graphifyy==0.9.129 && du -sh` → 118M

필수 의존성은 networkx, numpy, rapidfuzz, pyyaml과 tree-sitter 런타임 0.25, 문법 25개다. 문법과 런타임의 ABI 판이 어긋나면 "모든 파싱이 실패한다"는 주석이 pyproject.toml:21-27에 있다.

### X104. graphify는 빠르게 바뀐다: 최근 석 달 동안 판 70개, extract.py commit 100개 이상, rust.py commit 32개다
- source: `gh api 'repos/Graphify-Labs/graphify/releases?per_page=100'` (2026-09-10 이후 70개), `gh api 'repos/…/commits?path=graphify/extract.py&since=2026-09-10…&per_page=100'` → 100(한 쪽 최대치), 같은 명령 path=graphify/extractors/rust.py → 32, graphify/extractors/MIGRATION.md:33, :43@10e7522

MIGRATION.md는 extract.py를 언어 하나씩 extractors/로 옮기는 중이라고 적었다. Python, JS, Java 등이 기대는 공통 핵심은 아직 옮기지 않았다. 옮겨 온 코드를 vg가 따로 들고 있으면 이 변화를 따라갈 길이 없다.

### X105. graphify extract는 engine/crates 사본에서 3.2초에 돌았고, 결과를 훑은 폴더 안 graphify-out/graph.json에 썼으며, 두 번 돌린 결과는 바이트까지 같았다
- source: 명령 `GRAPHIFY_BACKEND=none graphify extract crates --code-only` (scratchpad 사본, d392b91), `cmp g1.json g2.json` → 0

출력은 "84 code … 2259 nodes, 7035 edges, 78 communities"였다. 모델은 부르지 않았다. 결과 파일은 graphify-out/ 아래 graph.json, manifest.json, 분석 캐시 파일 셋이다. vg가 이 명령을 부르면 스펙의 두 불변 조건(외부 프로그램은 git 하나, 확인은 아무 파일도 쓰지 않는다)을 깬다.

### X106. graph.json의 노드는 이름, 파일, "L144" 꼴 줄 번호를 갖고, 간선은 import, 호출, 포함 같은 관계와 신뢰도를 갖는다
- source: scratchpad/gwork/crates/graphify-out/graph.json을 REPL에서 셈 (d392b91)

관계는 calls 2,453개, contains 1,482개, references 1,335개, imports_from 1,239개, method 318개 등이다. 신뢰도는 EXTRACTED 6,653개, INFERRED 382개다. 간선에도 source_file과 source_location이 있어 근거 줄을 되짚을 수 있다.

### X107. 지난 스펙의 #Symbol 자리 16곳(measure.md X7이 센 18개에서 겹친 자리를 뺀 수)에서 graphify가 준 줄은 정의 키워드 정규식이 찾은 줄과 모두 같았다
- source: graph.json 노드를 docs/specs/*/spec.html의 data-at #Symbol 자리와 맞춤, 같은 파일에 첫 초안의 정의 키워드 정규식을 돌림 (d392b91)
- basis: X7, X80

예: engine/crates/vg-model/src/intent.rs#SpecExport는 둘 다 144줄이다. engine/crates/vg-store/src/intent.rs#Store는 graphify도 216줄 `impl Store`에 노드를 두었다. find_term, print_report, measure, init, Store는 graphify도 다른 파일에 같은 이름 노드를 따로 두었다. 같은 이름 문제는 graphify도 파일 단위로만 푼다.

### X108. graphify는 다시 내보낸 이름을 정의한 파일까지 따라가 import 간선을 잇는다
- source: graph.json에서 source_file과 source_location으로 간선을 고름 (d392b91)
- basis: X83

engine/crates/vg-verify/src/intent.rs:1의 `use vg_model::{…, SpecExport, …}`는 vg_model_src_intent_specexport 노드로 이어진다. vg-model/src/lib.rs:20의 `pub use intent::{`를 따라간 것이다. 정규식은 이 줄에 파일 이름 intent가 없어 정의 이름 규칙으로만 잡는다(X83). 같은 줄의 KindId는 vg_verify_src_intent_rs_kindid라는, 자기 파일 아래 임시 노드로 이어졌다. 따라가기는 휴리스틱이고 틀릴 수도 있다.

### X109. graphify는 문자열 속 가짜 코드로 노드를 만들지 않았다
- source: graph.json에서 label에 validate가 든 노드를 찾음 → vg-build/src/filter.rs:271의 validate_rule() 하나 (d392b91)
- basis: X81, X108

engine/crates/vg-cli/tests/links.rs:130은 `write(dir.path(), "src/refund.rs", "fn validate() {}\n");`다. 정의 키워드 정규식은 이 줄에서 validate 정의를 찾는다(X81). graphify는 구문 트리를 쓰므로 이 문자열을 정의로 보지 않는다. Q1에서 graphify가 정규식보다 나은 점은 이것과 X108 둘이다.

## Q2. 문자열과 주석 속 이름

### X110. tokei의 languages.json은 언어 333개마다 줄 주석, 여러 줄 주석, 중첩 여부, 따옴표, 원문 따옴표, 문서 따옴표를 적은 표다
- source: https://github.com/XAMPPRocky/tokei/blob/master/languages.json (commit c14f744), tokei Cargo.toml의 `license = "MIT OR Apache-2.0"`

필드는 line_comment, multi_line_comments, nested, quotes, verbatim_quotes, doc_quotes 등이다. Rust 항목은 줄 주석 `//`, 중첩되는 `/* */`, 따옴표 `"`, 원문 따옴표 `r#"…"#`를 적는다. Rust의 글자 값(`'x'`)과 수명(`'a`)은 표에 없다. Python 항목은 `#`, 홑따옴표와 겹따옴표, 문서 따옴표 `"""`와 `'''`를 적는다.

### X111. scc의 languages.json은 언어 379개를 같은 꼴로 적고, 따옴표마다 escape 무시 여부와 문서 문자열 여부를 단다
- source: https://github.com/boyter/scc/blob/master/languages.json (commit 9af761b), gh api repos/boyter/scc → license MIT

Rust 항목은 `r"`부터 `r########"`까지와 `br…"`, `b'`를 따옴표로 적는다. Python 항목은 `r'`, `f"""` 같은 접두어 꼴도 적는다. 두 표 모두 JS 정규식 값(`/…/`)과 문자열 안 코드(`${…}`, f-string의 `{…}`)는 다루지 않는다. 두 도구는 줄 수를 세려고 이 표를 쓴다.

### X112. tokei 표만으로 가리면, 이 저장소에서 진짜 코드 줄을 잘못 지운다
- source: scratchpad/scripts/variant.py (Rust 표를 tokei처럼 `"`, `#"`만 두고 JS 정규식 규칙을 뺀 가리기), 대상은 이 저장소 engine/ 아래 .rs와 .js 86개 (d392b91), bake 저장소 .ts/.js 178개 (a3bbec2)

이 저장소에서 진짜 코드인 정의 줄 140개, import 줄 4개, `모듈::` 경로 줄 35개, 이름 자리 870개가 지워졌다. 원인은 `out.push('"');`(engine/crates/vg-model/src/turtle.rs:12) 같은 글자 값이다. 표는 `'"'`의 `"`를 문자열 시작으로 읽는다. engine/crates에 `'"'`는 11번 나온다. bake에서도 정의 줄 190개와 이름 자리 873개가 잘못 지워졌다.

### X113. 표에 작은 규칙 셋을 더한 가리기는, 이 저장소에서 문자열과 주석 속 정의 줄 124개를 모두 지우고 진짜 코드는 하나도 지우지 않았다
- source: scratchpad/scripts/mask.py를 engine/ 아래 .rs와 .js 86개, 36,490줄에 돌리고 자리마다 tree-sitter 구문 트리의 문자열·주석 노드와 맞댐 (d392b91)

규칙 셋은 이렇다. (1) Rust에서 `'` 다음 두 글자 뒤가 `'`이거나 `\`가 오면 글자 값이고 아니면 수명이다. `r#"…"#`는 같은 수의 `#`까지 간다. (2) JS에서 `/` 앞이 연산자나 여는 괄호면 정규식 값이다. (3) JS 템플릿의 `${…}`와 Python f-string의 `{…}`는 코드로 남긴다. 정의 키워드 줄 6,319개 중 문자열 속 50개와 주석 속 74개가 지워졌다. import 꼴 줄 578개 중 지워진 2개, `모듈::` 경로 1,702개 중 지워진 8개는 모두 주석 속이었다. 정의된 이름 2,733개가 나온 자리 52,073개 중 문자열 속은 9,740개(18.7%), 주석 속은 726개(1.4%)였다. 가리기는 그중 문자열 3개만 놓쳤고 코드 자리는 하나도 지우지 않았다. 가리기와 tree-sitter가 다르게 본 글자는 1,247,438개 중 458개다.

### X114. bake 저장소의 TypeScript와 Python 저장소인 graphify에서도 가리기는 진짜 코드 자리를 하나도 지우지 않았다
- source: X113과 같은 스크립트를 bake .ts/.js/.mjs 178개 34,519줄(a3bbec2)과 graphify graphify/·tests/ .py 839개 322,235줄(10e7522)에 돌림. 두 구문 트리 모두 오류 노드가 없었다.
- basis: X113

bake는 정의 키워드 줄 7,841개 중 152개(문자열 106, 주석 46)가 코드 밖이었고, 가리기는 152개를 지웠다. 이름 자리 86,976개 중 문자열 속은 29.3%, 주석 속은 15.6%였고, 가리기가 놓친 문자열 자리는 148개다. graphify는 이름 자리 200,643개 중 문자열 27.3%, 주석 10.2%였고 놓친 자리는 76개다. 세 저장소 모두 "가리기가 코드를 지웠다"는 0개다.

### X115. Python 저장소에서는 정의 키워드 줄의 44.5%가 문서 문자열과 주석 속 영어 문장이다
- source: X114의 graphify 측정. 예: graphify/__main__.py:779 "file" -- every command this function touches", __main__.py:393 "… call every export as a function and fail on it" (@10e7522)
- basis: X81, X114

정의 키워드 줄 29,125개 중 12,953개가 코드 밖이다(문자열 11,125, 주석 1,828). 대부분 docstring 안의 "function", "type", "class" 같은 영어 낱말이다. import 꼴 줄 7,491개 중 357개도 "from the graph's own location"처럼 docstring 줄이 from으로 시작한 것이다. 그래서 이 저장소의 0.5%(X81)는 일반적인 값이 아니다. Rust 코드에 주석을 두지 않는 이 저장소의 규칙(AGENTS.md:33) 덕이 크다.

### X116. 가린 글에서도 지난 스펙의 #Symbol 자리 16곳과 import 꼴 연결 줄은 그대로 찾지만, 문자열 속 파일 경로는 사라진다
- source: scratchpad/scripts/places.py (d392b91)
- basis: X84, X107

16곳 모두 가리기 전과 같은 줄이 나왔다. engine/crates/vg-store/src/intent.rs:7의 turtle과 engine/crates/vg-verify/src/intent.rs:2의 Ontology도 그대로다. .github/workflows/ci.yml:31과 release.yml:67의 스크립트 경로도 따옴표 밖이라 남는다. 그러나 engine/crates/vg-cli/src/viewer.rs:23 `include_str!("../viewer/panels.js")`의 경로는 문자열이라 지워진다. 파일 경로는 원래 글에서 찾아야 한다.

### X117. 가리기는 수명, 원문 문자열, 중첩 주석, 세 따옴표, 템플릿 값, 정규식 값을 의도대로 다룬다
- source: scratchpad/scripts/places.py의 cases (가린 결과를 공백으로 찍음)

`fn get<'a>(s: &'a str) -> &'a Refund { let c = 'x'; … refund_cap(s) }`에서는 `'x'`만 지워지고 수명과 refund_cap은 남는다. `r#"fn validate() { "quoted" }"#`는 통째로 지워진다. `/* outer /* inner */ still fn hidden() */ fn shown() {}`에서는 shown만 남는다. `` `function fake() ${refundCap(a)} ` ``에서는 refundCap만 남는다. `const r = /'/g; function afterRegex() {}`에서 afterRegex가 남는다. YAML의 `# 주석`은 지우고 `http://x/#frag`의 `#`는 앞이 공백이 아니라 남긴다.

### X118. 표준 라이브러리만 쓴 Rust 가리기는 engine/ 아래 1,251,928바이트를 7.0ms에 가린다
- source: scratchpad/maskbench (`cargo build --release`, 의존성 없음, 대상은 X113과 같은 .rs·.js 86개), 20번 중 가장 빠른 값 `files=86 bytes=1251928 best_us=7031`
- basis: X79, X113

최적화하지 않은 바이트 비교 코드다. line-finding.md X79의 파일 읽기 2~4ms, 정규식 2~3ms와 더하면 전체가 20ms 아래다. 사람이 느끼는 시간이 아니다.

### X119. 주석 속 코드는 지워진 코드인 경우가 있다
- source: engine/vendor/reasonable/src/tests.rs:1@d392b91, engine/vendor/reasonable/src/reasoner.rs:734@d392b91, 스펙 초안의 근거 결정 (docs/specs/2026-12-10-spec-verification-ripgrep/spec.html:505, 작업 트리)
- basis: X70

tests.rs:1은 `//use crate::manager::{Manager, TripleUpdate};`이다. 주석으로 끈 import 줄이다. reasoner.rs:734는 문서 예제 속 `/// # use reasonable::reasoner::Reasoner;`다. 스펙 초안의 근거 결정은 "주석이나 문자열 속 이름도 줄로 친다"고 적었다. 그대로 두면 코드를 지우고 주석으로 남긴 연결이 Convergence가 된다. 스펙 초안이 "비싼 틀림"으로 본 것은 거꾸로 "있는 것을 없다고 보는" 쪽이었다(X70).

## 제안

### 비교의 결론

graphify에서 가져올 만한 것은 두 가지였다. 하나는 문자열과 주석 속 이름을 무시하는 성질이다(X109). 다른 하나는 다시 내보낸 이름을 정의한 파일까지 따라가는 기능이다(X108). 앞의 것은 언어 표와 규칙 셋으로 같은 결과를 얻었다. 세 저장소에서 진짜 코드 자리를 하나도 지우지 않았다(X113, X114). 뒤의 것은 이미 "B가 정의한 이름" 규칙으로 잡힌다(X83). 정의 줄 판정은 16곳 모두 같았다(X107).

graphify 코드를 가져오는 길은 셋인데 모두 한계를 넘는다. Python 함수를 Rust로 옮기는 일은 언어별 분석기를 새로 쓰는 일이다(X102). Rust 하나만 1,284줄이고, 원본은 석 달에 판 70개로 바뀐다(X104). 문법 하나마다 실행 파일이 1.34MB 커진다(X78). graphify를 프로그램으로 부르는 길은 Python 3.11과 118MB 환경이 필요하다(X103). 결과 파일도 써서 I2와 I4를 깬다(X105). 남은 길은 사용자가 이미 만든 graph.json을 읽는 것이다. 이것은 Q1 옵션3에 적었다.

예시는 앞 연구와 같다. 개념 지도에 "주문 → src/order.rs", "환불 요청 → src/refund.rs", "결제 → src/payment.rs"가 있다. 설계 관계는 "주문 가진다 환불 요청"이다. 불변 조건 I-3은 "환불 금액은 결제 금액을 넘지 않는다"이다.

### Q1 (정의 줄 찾기)

#### Q1 옵션1 (추천). graphify를 가져오지 않고, 정의 키워드 목록 + impl + 이름 경계를 Q2의 가린 글에 적용한다

vg가 할 일:
- 첫 초안 그대로 정의 키워드(fn, struct, enum, trait, type, impl, const, static, mod, class, def, function, func, interface, let, var) 다음 이름을 이름 경계로 찾는다.
- 찾는 글은 원래 글이 아니라 Q2 옵션1로 문자열과 주석을 공백으로 바꾼 글이다. 줄 번호와 열은 그대로다. 근거로 찍는 줄은 원래 글이다.
- 키워드 목록은 vg 코드 안의 상수 하나다. 언어를 늘릴 때 키워드를 더한다.

예:
- 자리 `src/refund.rs#RefundRequest`는 `pub struct RefundRequest {` 줄로 Convergence다.
- 누가 RefundRequest 정의를 지우고 src/refund.rs에 `/// struct RefundRequest 는 payment.rs로 옮겼다` 같은 문서 주석만 남겼다고 하자. 원래 글에서는 이 주석 줄이 정의 줄로 잡혀 Convergence가 된다. 가린 글에서는 찾지 못해 Absence가 된다.

사람이 손으로 할 일: 스펙 작성자와 개발자는 없다. 자리는 지금처럼 `path#Symbol`로 적고 줄 번호는 적지 않는다.

잃는 것:
- 목록 밖의 정의 꼴을 놓친다. Go의 `func (r *Refund) Cap()`처럼 받는 쪽이 앞에 오는 method와 Python의 `validate = make_validator()` 같은 대입 정의가 그렇다. 그때는 Absence가 나고, 사람이 근거 없음을 보고 자리를 고친다.
- graphify처럼 다시 내보낸 이름을 정의 파일까지 따라가지 않는다. 관계 확인은 "B가 정의한 이름" 규칙에 맡긴다(X83).

받치는 사실: X7, X78, X80, X83, X102, X103, X104, X105, X107, X109, X113, X114, X116

#### Q1 옵션2. tree-sitter를 직접 넣고, graphify의 노드 종류 목록만 참고해 정의 노드를 고른다

vg가 할 일:
- tree-sitter 런타임과 문법 crate를 언어마다 넣는다.
- 언어마다 "정의로 칠 노드 종류" 목록을 vg 상수로 둔다. graphify의 `LanguageConfig`(class_types, function_types, import_types)를 읽고 옮겨 적는다. 코드는 가져오지 않고 목록만 적는다. Apache-2.0이라 출처를 남기면 된다.
- 문법이 없는 언어는 옵션1로 찾는다.

예:
- `src/refund.rs#RefundRequest`는 struct_item 노드의 이름으로 Convergence다.
- Go method `func (r *Refund) Cap()`도 method_declaration 노드로 찾는다.

사람이 손으로 할 일: 스펙 작성자와 개발자는 없다. vg를 고치는 사람은 tree-sitter 판과 문법 판을 맞추고, 문법이 노드 이름을 바꾸면 목록을 고친다(X103의 ABI 주석).

잃는 것:
- 실행 파일이 문법 하나에 1.34MB, 여섯 개에 5.57MB 커지고 C 컴파일이 빌드에 들어간다(X78).
- 스펙 비목표인 언어별 분석기를 들인다.
- 지난 자리 16곳에서 판정은 하나도 바뀌지 않는다(X80, X107). 얻는 것은 목록 밖 정의 꼴뿐이다.

받치는 사실: X78, X80, X101, X102, X103, X107

#### Q1 옵션3. 옵션1로 판정하고, 사용자의 graphify-out/graph.json이 있으면 참고 줄로만 덧붙인다

vg가 할 일:
- 옵션1로 판정한다. 판정은 graph.json에 기대지 않는다.
- 저장소에 graphify-out/graph.json이 있으면 읽기만 한다. Absence가 난 자리에 "graphify는 이 이름을 파일:줄에서 봤다"는 참고 줄을 단다.
- graphify를 부르지도, 파일을 쓰지도 않는다.

예:
- `src/order.rs`가 `use crate::RefundRequest;`만 쓰고 정의 이름 규칙에도 안 걸린 경우, graph.json의 imports_from 간선이 src/refund.rs의 RefundRequest를 가리키면 그 사실을 참고로 보인다. 판정은 Absence 그대로다.

사람이 손으로 할 일: graphify를 쓰는 사람은 graph.json을 최신으로 유지해야 참고가 맞다.

잃는 것:
- graph.json이 다른 commit에서 만들어졌을 수 있어 참고가 틀릴 수 있다. 같은 저장소 상태에서 같은 출력이라는 I3가 graph.json 유무에 따라 달라진다.
- vg 출력에 특정 도구 이름이 들어간다. 사람이 원하지 않은 "한 도구에 묶임"의 작은 형태다.

받치는 사실: X100, X105, X106, X108

### Q2 (문자열과 주석 속 이름)

#### Q2 옵션1 (추천). 언어 표와 작은 규칙 셋으로 문자열과 주석을 공백으로 가린 뒤 이름과 정의를 찾고, 주석은 근거로 치지 않는다

vg가 할 일:
- vg-verify 안에 언어 표를 상수로 둔다. 표의 꼴은 tokei의 languages.json을 따른다(확장자, 줄 주석, 여러 줄 주석과 중첩 여부, 따옴표와 escape, 원문 따옴표). 처음에는 Rust, Python, JS/TS, Go, 셸/YAML/TOML 다섯 줄이면 이 저장소와 bake를 덮는다.
- 표만으로 틀리는 세 곳은 규칙으로 다룬다(X112). Rust의 글자 값과 수명, JS 정규식 값, 템플릿과 f-string 안 코드다.
- 파일을 읽을 때 같은 길이의 "가린 글"을 한 번 만든다. 줄바꿈은 남긴다. 정의 줄, `use`·`import` 꼴 줄, `모듈::` 경로 줄, 이름 찾기(aho-corasick)는 가린 글에서 한다.
- 다른 파일의 경로 찾기는 원래 글에서 한다. 경로는 보통 문자열 안에 있다(X116).
- 근거로 찍는 줄은 언제나 원래 글이다.
- 표에 없는 확장자는 가리지 않는다. 결과 줄에 "가리지 않음"을 붙여, 사람이 그 근거를 더 의심하게 한다.
- D2를 고친다. "근거는 코드 한 줄이다. 주석과 문자열 속 이름은 근거가 아니다. 단 다른 파일의 경로는 문자열 속에서도 근거다."

예:
- src/order.rs에 `log::info!("refund requested")`만 있고 refund 모듈을 쓰는 줄은 없다고 하자. 이 줄은 `log::` 경로가 있어 연결 줄이고 파일 이름 refund를 담는다. 그래서 지금 설계는 주문 → 환불 요청을 Convergence로 본다. 가린 글에서는 그 이름이 사라져 Absence다.
- 개발자가 `use crate::refund::RefundRequest;`를 `// use crate::refund::RefundRequest;`로 끄고 코드를 지웠다면 Absence다. 지금 D2로는 Convergence다(X119).
- I-3 테스트 `fn i3_refund_never_exceeds_payment()`는 코드라 그대로 잡힌다. 주석 `// I-3`만 있으면 근거가 아니다.
- `const RECEIPT: &str = include_str!("../templates/refund.txt");`는 경로가 원래 글에서 잡혀 연결 근거가 된다.

사람이 손으로 할 일: 스펙 작성자와 개발자는 없다. vg를 고치는 사람이 새 언어에 표 한 줄을 더한다.

잃는 것:
- 문자열로만 이어지는 연결은 경로가 아니면 못 본다. 예를 들어 `registry.get("refund")`처럼 이름 문자열로 부르는 연결이다. 원래도 동적 호출은 못 보았다.
- 이 저장소처럼 코드에 주석이 없는 곳에서는 얻는 것이 작다. 정의 줄은 0.5%만 달라진다(X81). 이름 자리로 보면 18.7%가 문자열 속이다(X113). 문서 주석이 많은 Python과 TS 저장소에서는 크다(X114, X115).
- 표와 규칙이 틀리면 진짜 코드를 지워 Absence가 날 수 있다. 세 저장소에서는 0개였지만, JS 정규식 값 규칙은 휴리스틱이다.

받치는 사실: X70, X81, X110, X111, X112, X113, X114, X115, X116, X117, X118, X119

#### Q2 옵션2. 가리지 않고, 근거 줄에 "문자열 속" 또는 "주석 속" 표시만 단다

vg가 할 일:
- 옵션1의 가리기를 똑같이 돌리되 판정에는 쓰지 않는다. 근거 자리가 가려질 자리이면 결과 줄에 표시를 붙인다.
- D2는 지금대로 둔다.

예:
- 주문 → 환불 요청이 `log::info!("refund requested")` 한 줄로 Convergence가 되고, 결과에 "(문자열 속)"이 붙는다. 사람이 보고 판단한다.

사람이 손으로 할 일: 리뷰하는 사람이 표시가 붙은 Convergence를 하나씩 본다.

잃는 것:
- 틀린 통과가 여전히 통과다. 확인이 1로 끝나지 않으니 사람이 보지 않으면 지나간다.
- 주석으로 끈 연결도 통과다(X119).

받치는 사실: X70, X113, X119

#### Q2 옵션3. tree-sitter로 문자열과 주석 노드만 찾아 가린다

vg가 할 일:
- 문법이 있는 언어는 tree-sitter 구문 트리의 문자열·주석 노드로 가린다. 찾기는 옵션1처럼 정규식과 aho-corasick으로 한다.
- 문법이 없는 언어는 옵션1의 표로 가린다.

예: 옵션1과 결과가 같다. 세 저장소에서 옵션1이 다르게 본 글자는 0.04%, 1.4%, 0.4%였다(X113, X114).

사람이 손으로 할 일: vg를 고치는 사람이 문법 판을 맞춘다.

잃는 것:
- 문법 하나에 1.34MB, C 컴파일(X78).
- 문법이 없는 언어를 위해 결국 옵션1의 표도 있어야 한다.

받치는 사실: X78, X113, X114, X118

### 주석을 근거로 칠지

치지 않는 쪽을 추천한다. 주석으로 끈 import와 문서 예제 속 import는 지금 코드가 쓰는 연결이 아니다(X119). 이 저장소는 코드에 주석을 두지 않으므로(AGENTS.md:33) 잃는 근거가 거의 없다. import 꼴 줄 578개 중 주석 속은 2개였고 둘 다 vendor 코드였다(X113). 주석을 치면 "약속이 지워졌는데 통과"가 생긴다. 이것은 사람이 근거 줄을 보고서야 알 수 있는 틀림이다.
