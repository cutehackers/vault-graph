# 아키텍트 리뷰: 코드 사실을 뽑는 방법 (A ast-grep, B tree-sitter tags, C 가리기 표)

Plan subagent가 2026-12-10에 쓴 리뷰다. 읽은 것: AGENTS.md, engine/ARCHITECTURE.md, 스펙, research의 line-finding.md, analyzers.md, rust-analyzers.md, 시험 crate(scratchpad/analyzers의 sg6, tsa), cargo registry의 ast-grep-core·ast-grep-outline 0.51.3, tree-sitter 0.27.2, 문법 crate 8개 소스. commit d392b91 기준.

## 결론

A를 고르되 두 가지를 바꾼다. 첫째, ast-grep에서 쓰는 것은 파서와 문법 묶음(core, language)과 정의 뽑기(outline)뿐이다. import, 코드 속 이름, 문자열 속 경로, 테스트 이름은 vg가 구문 트리를 끝까지 걸으며 노드 종류 표 하나로 뽑는다. 둘째, 이 모두를 vg-verify 안의 trait 하나 뒤에 둔다. outline이 깨지거나 멈추면 같은 문법 위에서 B(tags 질의)로 그 파일 하나만 바꾼다. C는 고르지 않는다.

## 연구 주장 확인 결과

- 맞음: 같은 입력에 같은 출력. 문자열과 주석을 파서가 가른다. outline은 맨 위 항목만 보므로 mod tests 안 use가 빠진다(389/420). 일부 언어만 켜면 기본 규칙 전체 읽기가 실패해서 --- 로 나눠 읽어야 한다. outline의 Rust 규칙에 pub use가 isExported import로 들어 있다.
- 고칠 것 1: "문법 crate 판이 tree-sitter 판과 어긋나면 컴파일이 실패한다"는 사실이 아니다. 문법 crate 8개 모두 tree-sitter-language = "0.1"에만 기대고, ABI는 실행할 때 확인한다(tree-sitter 0.27.2는 ABI 13~15, 문법은 14나 15). 어긋나면 실행 중 set_language 오류가 난다. A와 B 모두 해당한다. 골든 테스트가 꼭 필요하다.
- 고칠 것 2: ast-grep-core의 AstGrep::new(시험 crate가 쓴 lang.ast_grep(src))는 안에서 expect("Parser tree error")를 부른다. vg는 AstGrep::try_new만 써야 한다.
- 고칠 것 3: sg6는 규칙 읽기 실패를 filter_map(.ok())로 조용히 건너뛴다. 판을 올린 뒤 규칙이 깨지면 그 언어의 정의가 소리 없이 사라지고 거짓 Absence가 난다. 켜 둔 언어의 규칙 읽기 실패는 오류로 내야 한다.

## 왜 A인가

- 사람은 언어별 분석기를 손으로 쓰지 않기를 원한다. A는 정의 규칙 14개 언어를 crate가 들고 있다. B는 TAGS_QUERY가 문법마다 다르고(TypeScript는 JavaScript 질의를 이어 붙임, Kotlin은 상수로 내지 않음) vg가 맞춰야 한다. C는 따옴표·주석 표와 정의 키워드를 손으로 쓴다.
- ast-grep-language는 문법 crate 판 조합과 확장자로 언어 고르기를 대신 맞춘다. B는 vg가 문법 crate 7~8개 판을 직접 관리한다.
- 파싱은 Rust 28k줄 80ms, TS 34k줄 160ms다. 실제로는 지도·at·check 파일만 읽는다.
- 6개 언어와 YAML이 +8.95MB로 B보다 약 1.7MB 크다.
- 위험: outline은 실험 기능(0.44.0, 2026-06)이고 ast-grep은 0.x로 반년에 판을 11번 냈다. outline에는 정의만 맡겨 줄인다. 정의는 tags 질의로도 같은 줄이 나왔으므로 바꿔도 판정은 바뀌지 않는다.

## 옮길 조건

- B로: outline이 없어지거나 API가 크게 바뀌어 한 번의 판 올림으로 못 따라갈 때. ast-grep 판이 9개월 넘게 안 나오는데 필요한 문법 판이 묶음에 들어오지 않을 때. ast-grep 자체 코드 약 1.7MB가 문제될 때.
- C로: 옮기지 않는다. C 컴파일러가 없는 대상(wasm)으로 vg를 내야 할 때만 다시 본다.
- 다른 파서(syn, oxc)로: 한 언어에서 구문 오류 노드 때문에 거짓 Absence가 반복될 때 그 언어만 바꾼다.

## 설계 지침

모듈 경계
- vg-verify/src/code_facts/mod.rs에 trait과 값 타입을 둔다. vg-verify/src/code_facts/ast_grep.rs만 ast_grep crate를 쓴다.
- 판정은 FileFacts만 본다. 판정 테스트는 손으로 만든 FileFacts로 돈다.
- 파일 읽기는 호출하는 쪽이 하고, trait은 경로와 글만 받는다. 아무것도 쓰지 않는다.

trait 모양

    pub trait CodeReader {
        fn find_language(&self, path: &Path) -> LanguageSupport;
        fn read_facts(&self, path: &Path, source: &str) -> Result<FileFacts, CodeReadError>;
    }
    pub enum LanguageSupport { Compiled(LanguageName), NotCompiled(LanguageName), Unknown }
    pub struct FileFacts {
        pub definitions: Vec<Definition>,
        pub links: Vec<Link>,
        pub code_names: Vec<NameAt>,
        pub tests: Vec<NameAt>,
        pub has_syntax_error: bool,
    }

- 줄은 0부터 센 번호로만 들고, 결과 글을 만들 때 그 줄의 글을 꺼낸다. 줄 번호는 출력하지 않는다.
- 정적 디스패치로 구현 하나만 둔다.

노드 종류 표(언어마다가 아니라 하나)
- import: use_declaration, extern_crate_declaration, import_statement, import_from_statement, import_declaration, import_spec, import_header, source가 있는 export_statement. 트리 전체를 걸으므로 mod tests 안 use도 잡는다(420/420).
- 가림: 종류 이름에 comment나 string이 들거나, char_literal이거나, _scalar로 끝나는 노드. 이 안의 이름은 세지 않고 경로 모양 글만 StringPath로 낸다. YAML run: | 블록은 block_scalar다.
- 테스트 이름: Rust는 test attribute가 붙은 function_item, TS·JS는 test/it 호출의 첫 문자열, Python은 test_로 시작하는 함수, Go는 Test로 시작하는 함수, Java는 @Test 메서드. 이 부분만 언어를 아는 작은 규약 표이고 골든 테스트로 묶는다.
- re-export는 따라가지 않는다. 다시 내보낸 이름은 그 파일이 지도에 있을 때만 근거다.

판 고정과 판 올림
- workspace에 ast-grep-core, ast-grep-language(default-features = false, 고른 feature), ast-grep-outline을 =0.51.3으로 고정한다. 문법 crate와 tree-sitter는 Cargo.lock이 고정한다.
- 판 올림은 PR 하나로만 하고 골든 테스트 차이를 사람이 본다. 결정 기록에 outline은 정의만, 실험 기능, 바꿀 조건을 적는다.
- deny.toml은 그대로 통과한다.

골든 테스트
- vg-verify/tests/code_facts/<언어>/에 정의, 맨 위 use, 중첩 use, 주석으로 끈 import, 문자열 속 이름, 문자열 속 경로, 테스트 함수를 담은 예제와 정렬된 기대 사실을 둔다.
- 켜 둔 언어마다 outline 규칙이 하나 이상 읽혔는지 확인한다.
- engine/crates 전체 사실 요약을 두 번 뽑아 같은지 보는 결정성 테스트를 둔다.

실패 행동
- 모르는 확장자나 이 빌드에 없는 언어의 #Symbol 자리는 확인 못 함이고, 결과 줄에 언어 이름을 적는다. 파일만 적은 자리는 있는지만 본다.
- try_new 실패나 ABI 오류는 CodeReadError로 받아 그 자리만 확인 못 함으로 세고 실행을 멈추지 않는다.
- 구문 오류 노드가 있으면 나머지 트리에서 뽑고, 그 파일의 Absence에 구문 오류가 있다고 함께 적는다.

빌드
- release는 macOS 러너 하나라 C 컴파일 문제는 없다. 다른 러너를 더하면 그 러너의 cc만 있으면 된다.

## 언어 묶음과 단계

추천은 Rust, TypeScript/TSX, JavaScript, Python, Go, Java, YAML이다(약 +9MB, vg 11.2MB에서 약 20MB).
- 빠진 언어는 조용히 확인 못 함이 되어 검증이 약해진다. 실패보다 나쁜 결과다. 사용자 저장소는 이 여섯 언어가 대부분이다.
- Rust와 TS/JS만 넣으면 몇 MB를 아끼지만 Python과 Go 사용자를 처음부터 막는다.
- Kotlin(+5.8MB, fork 문법)은 뺀다. 요청이 오면 feature 하나로 켠다. Swift, C#도 같다.

단계: 1) Rust, TS/TSX/JS, YAML로 trait, 골든 테스트, 판정을 만들고 이 저장소와 bake로 써 본다. 2) 같은 릴리스 안에서 Python, Go, Java 골든 테스트를 더해 켠다. 3) 그 뒤 언어 추가는 feature 한 줄, 테스트 이름 규약 한 줄, 골든 폴더 하나다. feature는 vg-verify에 lang-rust 식으로 두고 기본값은 여섯 언어와 YAML이다. release는 늘 기본 묶음으로 빌드한다.
