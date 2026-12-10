# 2. 코드 읽기 계약과 ast-grep 기반 (Rust 포함)

## id

2

## title

코드 읽기 계약과 ast-grep 기반 (Rust 포함)

## goal

파일 하나에서 정의, 연결, 이름, 테스트 이름을 메모리로 뽑는 계약과 Rust 읽기를 갖춘다. 나머지 언어는 이 틀에 파일만 더하면 되게 한다.

## units

D13, D16, D21, D26, D27, D28, F14, F17, A17

## design relations

M7 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M7)
M10 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M10)
M11 (bake spec show로 읽는다: bake spec show 2026-12-10-spec-verification-ripgrep M11)

## files

- engine/Cargo.toml
- engine/Cargo.lock
- engine/crates/vg-verify/Cargo.toml
- engine/crates/vg-verify/src/lib.rs
- engine/crates/vg-verify/src/code_facts/mod.rs
- engine/crates/vg-verify/src/code_facts/ast_grep.rs
- engine/crates/vg-verify/src/code_facts/kinds.rs
- engine/crates/vg-verify/src/code_facts/lang/rust.rs
- engine/crates/vg-verify/src/code_facts/lang/ts.rs (빈 틀)
- engine/crates/vg-verify/src/code_facts/lang/js.rs (빈 틀)
- engine/crates/vg-verify/src/code_facts/lang/python.rs (빈 틀)
- engine/crates/vg-verify/src/code_facts/lang/go.rs (빈 틀)
- engine/crates/vg-verify/src/code_facts/lang/java.rs (빈 틀)
- engine/crates/vg-verify/src/code_facts/lang/yaml.rs (빈 틀)
- engine/crates/vg-verify/src/code_facts/lang/dart.rs (빈 틀)
- engine/crates/vg-verify/tests/code_facts.rs
- engine/crates/vg-verify/tests/code_facts/rust/ (예제와 기대 사실)

## blockers

없음

## checks

- engine/crates/vg-verify/tests/code_facts.rs

## done-when

- [ ] ast-grep-core, ast-grep-language, ast-grep-outline을 =0.51.3으로 고정하고 language는 default-features = false로 쓴다.
- [ ] 여덟 언어의 lang-* feature를 모두 선언하고 기본값을 여덟 언어로 둔다.
- [ ] AstGrep::try_new만 쓰고 ast_grep crate는 code_facts/ast_grep.rs에서만 쓴다.
- [ ] CodeReader trait과 FileFacts를 code_facts/mod.rs에 두고 정적 디스패치로 부른다.
- [ ] 구문 오류가 있어도 사실을 뽑고 구문 오류 표시를 단다. try_new 실패와 문법 판 불일치는 그 파일의 읽기 오류로 돌려준다.
- [ ] 공통 노드 종류 표 하나로 트리 전체를 걸어 mod tests 안의 use도 잡고, 주석과 문자열 속 이름은 세지 않는다.
- [ ] Rust 골든 테스트가 있고, 하네스는 tests/code_facts/<언어>/ 폴더를 찾아 돈다.
- [ ] engine/crates 전체의 사실 요약을 두 번 뽑으면 바이트까지 같다.
- [ ] vg-verify의 Cargo.toml에 vg-build, vg-reason, ignore, grep이 없다.
