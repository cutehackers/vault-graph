# 불변 조건을 지킨다는 근거는 무엇인가

스펙 게이트 1차에서 사람이 다시 연 질문(불변 조건을 어겼는지 vg가 어떻게 볼까)에 답하려고 모은 사실이다. 이 저장소는 commit d392b91에서, bake 저장소는 main commit a3bbec2에서 읽었다. 스펙 초안 spec.html은 아직 commit되지 않은 작업 트리 파일이다. 웹 문서는 2026-12-10에 읽었다. 작은 실험은 scratchpad의 임시 crate와 Go 모듈로 했다.

이 파일의 예시 ID는 스펙 블록 참조로 읽히지 않도록 `I-3`처럼 하이픈을 넣어 적는다. 실험에 쓴 실제 문자열에는 하이픈이 없었다. vg의 비교는 `-`를 무시하므로 뜻은 같다.

## 사실

### X40. 테스트는 불변 조건이 "항상" 성립함을 보이지 못하고, 깨진 경우만 보인다
- source: https://www.cs.utexas.edu/~EWD/transcriptions/EWD02xx/EWD249/EWD249.html ("On the reliability of mechanisms" 절)

Dijkstra는 "Program testing can be used to show the presence of bugs, but never to show their absence!"라고 썼다. 그래서 불변 조건의 근거는 증명이 아니다. 근거는 "이 조건이 깨지면 실패하도록 이름 붙은 검사가 있고, 이번 commit에서 그 검사가 통과했다"는 두 가지 기록이다.

### X41. Design by contract는 불변 조건을 실행 중 assertion으로 검사하고, 배포 빌드에서는 보통 끈다
- source: https://en.wikipedia.org/wiki/Design_by_contract, https://doc.rust-lang.org/std/macro.debug_assert.html

클래스 불변 조건은 "assumed on entry and guaranteed on exit"인 성질이다. 계약 검사는 주로 개발 중에 켜고 "Later at release, the contract checks are disabled to maximize performance."라고 적혀 있다. Rust의 `debug_assert!`도 최적화하지 않은 빌드에서만 돈다. assertion 줄은 코드에 남지만, 그 줄이 실제로 실패했는지는 실행해 봐야 안다.

### X42. 속성 기반 테스트도 테스트 프레임워크 안의 보통 테스트 이름으로 돈다
- source: https://raw.githubusercontent.com/HypothesisWorks/hypothesis/master/README.md, https://proptest-rs.github.io/proptest/proptest/getting-started.html

Hypothesis는 "you write tests which should pass for all inputs in whatever range you describe"라고 설명한다. proptest는 `proptest!` 블록 안에 `#[test]` 함수를 쓴다. 그래서 속성 테스트도 일반 테스트처럼 이름이 있고, 테스트 보고서에 한 줄로 나온다. 불변 조건을 표현하기에 가장 맞는 테스트 형태이지만, vg가 볼 때는 다른 테스트와 구분되지 않는다.

### X43. OpenFastTrace는 언어마다 주석 안의 태그 한 줄로 요구사항과 코드를 잇고, 언어를 분석하지 않는다
- source: https://github.com/itsallcode/openfasttrace/blob/9c9d578/doc/user_guide/reference/input_format_support.md (17-32줄, 79-110줄), doc/user_guide/reference/xml_tracing_report.md (138줄)

태그 모양은 `[ <covered-artifact-type> -> <list-of-specification-object-ids> ]`이고 예시는 `// [impl->dsn~validate-authentication-request~1]`이다. 파일 확장자로 형식을 고를 뿐이고 Rust, Go, Python, TypeScript, Java 등 20여 언어를 같은 방식으로 읽는다. 덮이지 않은 요구사항은 `UNCOVERED`로 보고한다. 코드가 요구사항 ID를 가리키는 방향이고, 스펙이 코드 줄 번호를 들고 있지 않는다.

### X44. 테스트 프레임워크마다 테스트에 요구사항 ID를 다는 자리가 이미 있다
- source: https://docs.junit.org/current/running-tests/tags.html, https://docs.junit.org/current/writing-tests/tagging-and-filtering.html, https://cucumber.io/docs/cucumber/api/ (Tags 절), https://docs.pytest.org/en/latest/how-to/mark.html

JUnit 5는 `@Tag("taxes")`를 쓴다. 태그에는 공백과 `, ( ) & | !`를 쓸 수 없다. Cucumber는 `@tag`를 Feature나 Scenario 위에 달고, Feature의 태그는 Scenario가 물려받는다. pytest는 `@pytest.mark.<name>`을 쓰고 `-m`으로 고른다. 셋 다 이 표시로 테스트를 골라 돌릴 수 있다.

### X45. 테스트 이름에 ID를 넣으면 언어마다 모양이 달라진다
- source: 실험. scratchpad에 Rust crate와 Go 모듈을 만들고 `cargo test -- --list`, `cargo test`, `go test -json ./...`을 돌렸다 (cargo 1.99.1, go 1.27.3).

Rust 함수 이름에는 `-`를 쓸 수 없어 `i3_refund_never_exceeds_payment`처럼 적었다. `--list`는 테스트를 돌리지 않고 `tests::i3_refund_never_exceeds_payment: test`를 찍었다. Go의 `t.Run("I-3 환불은 결제를 넘지 않는다", …)`는 `"Test":"TestRefund/I-3_환불은_결제를_넘지_않는다"`로 나왔다. Go는 공백을 `_`로 바꾸고 `-`와 한글은 그대로 둔다. 그래서 ID 비교는 대소문자와 `-`, `_`를 무시해야 여러 언어에서 같게 잡힌다.

### X46. JUnit XML은 공식 규격이 없는 사실상의 공통 형식이고, 테스트 하나가 testcase 하나다
- source: https://github.com/testmoapp/junitxml

"There is no official specification for the JUnit XML file format"라고 적혀 있다. testcase 아래에 failure, error, skipped가 없으면 통과다. testcase는 name, classname을 가지고 file, line은 선택이다. properties 아래에 이름과 값을 붙일 수 있다.

### X47. 주요 테스트 도구는 모두 JUnit XML을 쓸 수 있고, 테스트를 한 번 돌리면서 같이 쓴다
- source: https://docs.pytest.org/en/latest/how-to/output.html, https://github.com/jest-community/jest-junit, https://nexte.st/docs/machine-readable/junit/, https://github.com/jstemmer/go-junit-report, https://raw.githubusercontent.com/gotestyourself/gotestsum/main/README.md, https://maven.apache.org/surefire/maven-surefire-plugin/

pytest는 `--junit-xml=path`로 쓰고 testcase에 file과 line을 넣는다. `record_property`로 testcase에 `<property name=… value=…/>`를 단다. jest-junit은 기본으로 `junit.xml`을 쓰고 file 속성은 `addFileAttribute`를 켤 때만 넣는다. cargo-nextest는 설정의 `[profile.ci.junit]`에 path를 두면 `target/nextest/ci/junit.xml`을 쓰고, testcase name은 테스트 함수 이름, classname은 테스트 바이너리 이름이다. Go는 `go test -v | go-junit-report`나 `gotestsum --junitfile`로 쓴다. Maven surefire는 기본으로 `target/surefire-reports/TEST-*.xml`을 쓴다. CI가 이미 돌리는 테스트에 옵션 하나를 더하면 보고서가 나오므로 테스트를 두 번 돌리지 않는다.

### X48. Rust 기본 테스트 실행기는 안정판에서 기계가 읽는 결과를 내지 않고, 이 저장소 CI는 그 기본 실행기를 쓴다
- source: https://doc.rust-lang.org/rustc/tests/index.html, engine/xtask/src/main.rs:47@d392b91, 명령 `which cargo-nextest` → "cargo-nextest not found"

`--format`은 pretty, terse, json만 있고 json은 `-Z unstable-options`가 있어야 한다. junit은 목록에 없다. xtask ci는 `cargo test --workspace`를 돌린다. 이 저장소가 보고서를 쓰려면 cargo-nextest를 들이거나 텍스트 출력을 읽어야 한다.

### X49. 테스트 관리 도구 Xray는 JUnit XML의 testcase 속성이나 property로 요구사항을 잇는다
- source: https://docs.getxray.app/display/XRAYCLOUD/Taking+advantage+of+JUnit+XML+reports

`<testcase … requirement="CALC-123"/>`, `<property name="requirement" value="CALC-123"/>`, `<property name="requirements" value="CALC-123,CALC-456"/>` 세 방식을 받는다. 테스트를 직접 돌리지 않고 보고서를 읽어 요구사항의 통과와 실패를 정하는 방식이 업계에 이미 있다.

### X50. JUnit 5의 예전 XML 보고서에는 태그가 들어가지 않는다
- source: https://docs.junit.org/current/advanced-topics/junit-platform-reporting.html

Open Test Reporting 형식만 "display names, tags, etc."를 담는다고 적혀 있다. 예전 XML은 Ant 시절 형식과 호환된다는 말뿐이다. 그래서 `@Tag`나 pytest marker로 단 ID는 공통 보고서에서 사라질 수 있다. 여러 도구에서 남는 공통 연결 고리는 테스트 이름이다.

### X51. JUnit XML에는 어느 commit에서 돌렸는지 적는 자리가 없다
- source: https://github.com/testmoapp/junitxml

흔한 속성은 tests, failures, errors, skipped, assertions, time, timestamp이다. commit이나 소스 해시는 없다. vg가 보고서를 읽으면, 그 보고서가 지금 HEAD에서 나왔는지는 부르는 쪽이 보장해야 한다.

### X52. bake의 check 필드는 공백 없는 파일 경로 목록과 "수동:" 글만 받는다
- source: $HOME/workspace/bake/lib/specblocks.ts:127-137@a3bbec2

`validCheck`는 "수동:" 앞을 쉼표로 나누고 항목에 공백이 없는지만 본다. `tests/refund.rs#refund_never_exceeds_payment`처럼 `#`이 붙은 항목도 공백이 없으니 통과한다. 같은 파일 127줄의 `CODE_PLACE`는 at 필드에 `#Symbol` 꼴을 이미 쓴다.

### X53. bake는 adapter 검증 명령 하나를 셸로 돌리고, 출력 글에서 통과 수만 정규식으로 센다
- source: $HOME/workspace/bake/lib/node/commands/delivery.ts:35-56@a3bbec2, delivery.ts:58-83@a3bbec2, delivery.ts:210-212@a3bbec2, $HOME/workspace/bake/lib/node/commands/adapter.ts:29-44@a3bbec2

`verify`는 `/bin/sh -c <command>`를 돌리고 sha, exit code, 통과 테스트 수를 기록한다. 테스트별 결과는 남기지 않는다. 출력 전문은 git 폴더의 `bake-verify.log`에 쓴다. handoff는 exit code가 0이고 테스트가 1개 이상이면 통과로 본다. 어느 불변 조건의 테스트가 실패했는지는 bake도 모른다.

### X54. vg는 이미 `<spec-id>:<block id>` 꼴로 코드 쪽에서 스펙 항목을 가리키는 방법을 가졌다
- source: engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md:9@d392b91, engine/crates/vg-cli/src/links.rs:19@d392b91, links.rs:194-200@d392b91, engine/ARCHITECTURE.md:197@d392b91

commit 메시지의 `Implements: 2026-12-10-refund:I-3` 줄이 항목을 그 commit이 바꾼 파일에 잇는다. 결정 0068은 이 방법이 "needs no tool"이라고 적었다. 코드가 스펙 ID를 가리키는 방향을 vg가 이미 쓰고 있고, bake 없이 돈다.

### X55. 지난 스펙의 불변 조건 17개 중 테스트가 ID를 달고 있는 경우는 하나도 없고, 맨 ID로 찾으면 테스트 데이터에 걸린다
- source: REPL에서 docs/specs/*/spec.html의 I 블록과 그것을 covers에 둔 A 블록을 읽고, check 파일마다 I 또는 A ID를 단어로 찾음 (d392b91)

2026-12-09-intent-layer-from-bake-spec에 9개, 2026-12-09-vg-file-index-and-personal-memory에 8개가 있다. 6개는 덮는 수용 기준의 check가 "수동:"뿐이다. 11개는 check 파일이 있지만 그 파일에 ID가 든 줄은 두 파일에서만 나왔다. engine/crates/vg-cli/tests/hooks.rs의 343줄 `"a3"`, 474줄의 대문자 I와 숫자 3만 든 따옴표 문자열 같은 것으로, 테스트가 쓰는 가짜 데이터다. 그래서 맨 ID 찾기는 근거가 되지 못한다. ID가 테스트 이름에 붙었는지를 가려야 한다.

### X56. 지금 초안은 check 파일이 있는지만 보고 Invariant violation을 내지 않는다
- source: docs/specs/2026-12-10-spec-verification-ripgrep/spec.html:471-472, :620-621, :722-742 (작업 트리, 아직 commit 안 됨)
- basis: X55

첫 초안의 불변 조건 결정과 그 수용 기준은 덮는 수용 기준의 check 파일이 있으면 Convergence, 없으면 Absence다. 사람이 거절한 첫 추천안이 이것이다. 파일이 있다는 사실은 그 안에 이 불변 조건을 보는 테스트가 있다는 근거가 아니다(X55).

## 제안

세 옵션 모두 vg는 테스트를 돌리지 않고, 모델을 부르지 않고, 근거는 코드 한 줄이다. 줄 번호를 사람이 적지 않는다. 예시는 같은 상황을 쓴다. 스펙 `2026-12-10-refund`에 I-3(환불 금액은 결제 금액을 넘지 않는다)이 있다. 수용 기준 A-2(환불 요청 금액이 결제 금액보다 크면 결제 금액까지만 환불한다)가 I-3을 covers에 두고 check가 `src/refund.rs`다. 주문 쪽 코드는 `src/order.rs`에 있다. bake가 매기는 실제 ID는 `I-3`, `A2`처럼 `-`가 없다. 아래 비교 규칙은 대소문자와 `-`, `_`를 무시하므로 `I-3`, `I-3`, `i3`이 모두 같다(X45).

### 옵션1 (추천): 테스트가 이름에 불변 조건 ID를 달고, vg는 그 이름이 든 줄과 테스트 보고서를 맞춘다

vg가 하는 일:
1. intent 파일에서 I-3을 covers에 둔 수용 기준과 그 check 파일을 읽는다.
2. check 파일에서 "ID 바로 뒤에 `_`나 공백이 오고, 앞은 글자나 숫자가 아닌" 줄을 찾는다. 그 줄에서 ID를 품은 단어(테스트 이름)를 꺼낸다. 따옴표 안에 ID만 있는 줄(`"I-3",`)은 뒤에 이름이 이어지지 않으므로 걸리지 않는다(X55).
3. 줄이 있으면 그 줄이 근거이고 Convergence다. 덮는 수용 기준이 없거나, check 파일에 그런 줄이 없으면 Absence다. check가 "수동:"뿐이면 확인 못 함이다.
4. `vg verify --test-report <path>`로 JUnit XML이 주어지면, 2에서 꺼낸 이름이 testcase 이름에 든 항목을 찾는다. 하나라도 failure나 error면 Invariant violation이고 실패다. 모두 통과면 Convergence이고 근거 줄 옆에 "보고서 통과"를 붙인다. 보고서에 그 이름이 없으면 Absence다.
5. 보고서가 없으면 1-3만 한다. 테스트 성패는 프로젝트의 테스트 단계가 CI를 실패시킨다.

예시: 개발자가 `src/refund.rs` 안 테스트를 `fn i3_refund_never_exceeds_payment()`로 짓는다. vg는 그 함수 줄을 찾아 `src/refund.rs:<찾은 줄>  fn i3_refund_never_exceeds_payment()`를 근거로 찍는다. CI가 `cargo nextest run --profile ci` 뒤에 `vg verify --test-report target/nextest/ci/junit.xml`을 부른다. 누가 `src/order.rs`에서 환불 상한 검사를 지워 그 테스트가 실패하면, vg는 "Invariant violation: I-3 환불 금액은 결제 금액을 넘지 않는다"와 그 testcase 이름을 찍는다. Go라면 `t.Run("I-3 환불은 결제를 넘지 않는다", …)` 줄이 근거가 되고 보고서 이름 `TestRefund/I-3_환불은_…`과 맞는다.

손으로 할 일: 스펙 작성자는 지금처럼 covers와 check만 적는다. 개발자는 불변 조건을 보는 테스트 이름에 ID를 넣는다. 보고서까지 쓰려면 CI에 JUnit 출력 옵션을 한 번 켠다. 이 저장소는 cargo-nextest를 들여야 한다(X48).

잃는 것: 테스트 이름에 ID가 붙는다. Java처럼 이름이 camelCase이고 태그가 보고서에 안 남는 언어는 `i3_…`처럼 밑줄 이름이나 display name을 써야 한다(X50). 여러 스펙이 같은 `I-3`을 쓰면, 보고서 쪽 이름이 겹칠 수 있다. check 파일로 찾는 범위를 좁히지만 보고서에는 파일 정보가 없는 도구가 있다(X47). 보고서가 어느 commit에서 나왔는지 vg가 모른다(X51). 같은 CI job에서 바로 앞 단계가 쓴 파일만 넘기는 것은 부르는 쪽의 책임이다.

근거: X40, X42, X43, X44, X45, X46, X47, X49, X54, X55.

### 옵션2: check 필드가 테스트 이름까지 가리키고, vg는 그 이름의 정의 줄과 보고서를 맞춘다

vg가 하는 일: check의 `파일#테스트이름` 항목에서 파일을 열고 그 이름이 든 정의 줄을 찾는다. 찾는 방법은 symbol 정의 줄 찾기와 같다. 줄이 있으면 Convergence, 없으면 Absence다. 보고서가 주어지면 testcase 이름이 그 이름으로 끝나는 항목의 성패로 Invariant violation을 정한다.

예시: A-2의 check가 `src/refund.rs#refund_never_exceeds_payment`다. vg는 `src/refund.rs`에서 `fn refund_never_exceeds_payment` 줄을 근거로 찍는다. 보고서의 `refund::tests::refund_never_exceeds_payment`가 실패하면 I-3이 Invariant violation이다.

손으로 할 일: 스펙 작성자가 승인 때 테스트 이름을 정해 적는다. 개발자는 그 이름을 그대로 쓴다. 이름을 바꾸면 스펙을 고치고 다시 import한다. 코드에는 ID를 달지 않는다.

잃는 것: 테스트 이름이 스펙에 묶여, 이름을 바꿀 때마다 스펙이 따라와야 한다. 줄 번호는 아니지만 사람이 맞춰 두는 값이 하나 늘어난다. jest처럼 테스트 제목에 공백이 있는 도구는 공백 없는 check 규칙(X52)에 들어가지 않는다. 스펙이 코드를 가리키는 방향이라 OpenFastTrace나 vg의 `Implements:` 줄과 방향이 반대다(X43, X54).

근거: X7(research/measure.md), X46, X47, X52.

### 옵션3: 불변 조건을 제품 코드의 assertion 한 줄로 두고, vg는 그 줄만 찾는다

vg가 하는 일: I-3의 at 파일이나 덮는 수용 기준의 check 파일에서 ID가 든 assertion 줄을 찾는다. 줄이 있으면 Convergence, 없으면 Absence다. 보고서는 읽지 않는다. Invariant violation은 내지 않는다.

예시: 개발자가 `src/refund.rs`에 `debug_assert!(refund <= paid, "I-3");`를 넣는다. vg는 이 줄을 근거로 찍는다. 실행 중 이 조건이 깨지면 panic 메시지에 "I-3"이 나오지만, vg verify는 그것을 보지 않는다.

손으로 할 일: 개발자가 불변 조건마다 제품 코드에 assertion 한 줄을 넣고 메시지에 ID를 적는다. 스펙 작성자는 할 일이 없다.

잃는 것: vg가 불변 조건이 깨졌는지 판단하지 못한다. 배포 빌드에서는 이 검사가 보통 꺼진다(X41). assertion 문법이 언어마다 달라, "assertion 줄인지"를 가리려면 언어별 패턴이 필요하다. 패턴 없이 ID만 찾으면 X55처럼 아무 줄에나 걸린다.

근거: X40, X41, X55.

## ID 규격을 정하려고 더 모은 사실

### X57. 같은 불변 조건 ID가 여러 스펙에 있고, check 파일 하나를 두 스펙이 같이 쓴다
- source: REPL에서 docs/specs/*/spec.html의 블록 ID와 data-check를 모음 (d392b91, 이 스펙 폴더는 작업 트리)

불변 조건 1~4번 ID는 스펙 세 개에 있다. 5, 6, 8, 9번 ID는 스펙 두 개에 있다. check 파일 10개 중 `engine/crates/vg-cli/tests/hooks.rs`는 2026-12-09-vg-file-index-and-personal-memory와 2026-12-10-file-open-intent가 함께 가리킨다. 맨 ID만으로는 테스트가 어느 스펙의 I-3인지 갈리지 않는 경우가 생긴다.

### X58. 스펙 ID는 숫자로 시작하고 `-`가 들어 있어 함수 이름에 그대로 넣지 못하고, 날짜만으로는 갈리지 않는다
- source: `ls docs/specs` (d392b91 + 작업 트리), $HOME/workspace/bake/lib/specblocks.ts:175@a3bbec2

스펙 ID는 `2026-12-09-ci-fast-release-reuse`처럼 날짜와 slug다. 2026-12-09에 스펙이 셋, 2026-12-10에 둘 있다. 날짜를 뺀 slug 길이는 16자(file-open-intent)에서 33자(vg-file-index-and-personal-memory)다. bake는 다른 스펙 항목을 `<spec-id>:I-3` 꼴로 가리킨다(`REF_BODY`). Rust, Java, Python, Go의 이름은 숫자로 시작하거나 `-`, `:`를 가질 수 없다.

### X59. bake 블록 해시는 블록 본문이 바뀌면 바뀐다
- source: $HOME/workspace/bake/lib/specblocks.ts:166-171@a3bbec2

`blockHash`는 evidence 줄을 뺀 블록 본문의 FNV-1a 해시 앞 8자다. 사람이 스펙을 보고 짐작할 수 없다. 블록 글을 고치면 값이 바뀌어 테스트 이름도 따라 고쳐야 한다.

### X60. 언어마다 테스트 이름에 정해진 접두어나 모양이 있다
- source: https://pkg.go.dev/testing, https://docs.pytest.org/en/latest/explanation/goodpractices.html, https://maven.apache.org/surefire/maven-surefire-plugin/examples/junit-platform.html, https://github.com/jest-community/jest-junit, https://docs.pytest.org/en/latest/how-to/parametrize.html

Go 테스트 함수는 `func TestXxx(*testing.T)`이고 Xxx는 소문자로 시작하지 않는다. 하위 테스트 이름은 위 이름과 `t.Run` 이름을 `/`로 잇고, 같은 이름이 겹치면 뒤에 번호를 붙인다. pytest는 `test`로 시작하는 함수를 모은다. 매개변수 테스트는 `test_eval[6*9-42]`처럼 이름 뒤 대괄호에 값이 붙고, 비ASCII 글자는 기본으로 escape된다. Maven surefire는 JUnit 5 보고서에 기본으로 메서드 이름을 쓰고, `@DisplayName`은 `usePhrasedTestCaseMethodName`을 켤 때만 쓴다. jest-junit의 기본 testcase 이름은 `"{classname} {title}"`이고, describe 제목들과 테스트 제목을 공백으로 잇는다.

### X61. vg가 쓰는 Rust regex는 앞뒤 살피기(look-around)를 못 한다
- source: https://docs.rs/regex/latest/regex/, research/code.md의 X5
- basis: X5

regex crate 문서는 "look-around and backreferences"를 지원하지 않는다고 적었다. `\p{…}` Unicode 범주는 쓸 수 있다. 그래서 경계 규칙은 정규식 하나와, 찾은 뒤 앞뒤 글자를 보는 코드 몇 줄로 나눠야 한다.

### X62. 아래 규격의 정규식은 시험한 규격 이름을 모두 잡고, 이 저장소 Rust 파일 74개에서는 하나도 잡지 않았다
- source: REPL에서 아래 "1. 토큰 문법"의 정규식과 조건을 JavaScript로 옮겨 시험함. 대상은 `git ls-files 'engine/crates/*/tests/*.rs' 'engine/crates/*/src/*.rs' 'engine/xtask/src/*.rs'` 74개 파일 (d392b91)
- basis: X55

잡은 예: `fn i3_refund_never_exceeds_payment()`, `def test_i3_…`, `void refundI3NeverExceedsPayment()`, `func TestI3RefundNeverExceedsPayment`, `t.Run("I-3 환불은 …")`, `it('I-3 refund …')`, Kotlin `` fun `I-3 refund …`() ``, `fn i3_i5_refund_and_ledger()`와 `void i3I5RefundAndLedger()`의 I-3과 I-5. 거른 예: `"I-3",`, `"i2"`, `as i32 as u64`, `"invariant I-3 (2026-12-10-refund): …"`, `make_block("I-3", "Refund …")`, `fn api3_call()`, `fn refund_i3x()`, `fn refund_never_exceeds_payment_i3()`, `it('i3 refund …')`. 잘못 잡은 예는 둘이다. `let v = i64_max;`는 i64로, `HTTP2I3Value`는 I-3으로 잡혔다. 둘 다 스펙에 그 ID가 있고 그 줄이 check 파일에 있을 때만 문제가 된다. 저장소 파일 74개에서는 규격 줄이 0개 나왔다. 지금은 규격을 따르는 테스트가 없다는 뜻이고, X55의 가짜 데이터 문자열도 걸리지 않았다는 뜻이다.

## ID 규격

옵션1(테스트 이름에 불변 조건 ID를 달고, JUnit XML 보고서는 있으면 읽는다)을 고른 뒤의 규격이다. 사람은 스펙의 블록 ID만 보고 테스트 이름을 정할 수 있어야 한다. vg는 언어를 분석하지 않고 줄 하나에서 이름을 찾는다.

### 1. 토큰 문법과 스펙 구분

토큰은 불변 조건의 블록 ID다. 대문자 또는 소문자 `I`, 선택으로 `-`나 `_` 하나, 숫자 순서다. 토큰 바로 뒤에는 이름이 이어져야 한다.

vg가 쓰는 정규식(look-around 없음, X61):

```
(^|[^\p{L}\p{N}]|\p{Ll}|\p{N})(I|i)[-_]?([0-9]+)([-_ ]\p{L}|\p{Lu})
```

정규식이 찾은 뒤 코드가 두 가지를 더 본다.
- 소문자 `i`이면, 앞 글자가 줄 처음이거나 글자·숫자가 아니어야 한다. 뒤는 `_`+글자이거나 대문자여야 한다. 그래서 `api3_call`, `as i32 as`가 빠진다.
- 대문자 `I`이면, 앞이 소문자나 숫자여도 된다(camelCase의 `refundI3Never`, `i3I5Refund`). 뒤는 `-`, `_`, 공백 다음 글자이거나 대문자다.
- 다음 찾기는 숫자의 마지막 글자에서 다시 시작한다. 그 숫자가 다음 토큰의 앞 글자가 될 수 있어서다. 그래서 `i3_i5_…`와 `i3I5Refund`에서 I-3과 I-5를 모두 찾는다.
- 숫자 다음 글자는 숫자가 아니다. 정규식의 `[0-9]+`가 숫자를 끝까지 먹고, 넷째 묶음이 숫자를 받지 않기 때문이다. 그래서 `i32`는 I-3이 아니다.

찾은 토큰 중 그 스펙에 있는 불변 조건 ID만 센다(`i64_max`는 스펙에 i64가 없으면 버린다, X62). 찾는 범위는 그 불변 조건을 covers에 둔 수용 기준의 check 파일뿐이다.

사람이 지킬 약속은 하나다. 테스트 이름의 첫 낱말을 ID로 한다. 언어가 요구하는 `test`, `Test` 접두어는 그 앞에 둔다. vg는 이름 가운데의 ID도 받지만, 첫 낱말로 두면 누구나 같은 이름을 짐작한다.

여러 스펙이 같은 I-3을 쓸 때 스펙을 가리키는 방법 비교(X57, X58, X59):

| 방법 | 예 (Rust) | 짐작하기 | 겹침 막기 | 잃는 것 |
|---|---|---|---|---|
| 맨 ID + check 파일 범위 (추천) | `i3_refund_never_exceeds_payment` | ID만 보면 된다 | check 파일로 범위를 좁힌다. 남는 겹침은 vg가 짚는다 | 겹치면 이름을 고쳐야 한다 |
| 날짜 빼고 slug + ID | `refund_i3_…` | 스펙 폴더 이름을 보면 된다 | 거의 막는다. 날짜만 다른 같은 slug는 못 막는다 | 이름이 16-33자 길어진다 |
| 스펙 ID 전체 + ID | `t2026_12_10_refund_i3_…` | 짐작은 되지만 접두어가 필요하다 | 막는다 | 숫자로 시작하지 못해 꾸밈이 들고 이름이 가장 길다 |
| 블록 해시 앞자리 | `h3f9a01c2_…` | 짐작할 수 없다 | 막는다 | 블록 글을 고치면 바뀐다 |
| 날짜만 | `d20261210_i3_…` | 짐작은 된다 | 같은 날 스펙이 여럿이라 못 막는다 | 이름이 길어지는데 겹침도 남는다 |

추천은 맨 ID다. 스펙 하나의 불변 조건은 보통 그 스펙의 check 파일 안에서만 찾는다. 그래서 다른 스펙의 I-3과 섞이는 경우는 두 스펙이 같은 check 파일을 쓸 때뿐이다. 지금 저장소에서 이런 파일은 hooks.rs 하나다(X57). 그 경우 vg가 "겹침"을 찍고, 사람은 테스트 이름 앞에 slug를 붙인다(`vg_file_index_and_personal_memory_i3_…`). slug가 붙은 이름도 같은 토큰 문법에 걸린다(`_i3_`). vg는 slug 낱말이 토큰 앞에 있는지만 더 본다. 그래서 문법은 하나로 남는다.

### 2. 언어별 모양

| 경우 | 코드 줄 예 | 보고서의 testcase 이름 |
|---|---|---|
| Rust 함수 (src 안 테스트) | `fn i3_refund_never_exceeds_payment() {` | cargo-nextest: `refund::tests::i3_refund_never_exceeds_payment` |
| Rust 함수 (`tests/refund.rs`) | `fn i3_refund_never_exceeds_payment() {` | cargo-nextest: `i3_refund_never_exceeds_payment` (classname은 바이너리 이름) |
| Python 함수 | `def test_i3_refund_never_exceeds_payment():` | pytest: `test_i3_refund_never_exceeds_payment` |
| pytest 매개변수 | `@pytest.mark.parametrize("asked", [150, 100])` 아래 `def test_i3_refund_caps(asked):` | `test_i3_refund_caps[150]`, `test_i3_refund_caps[100]` |
| Java 메서드 | `@Test void i3RefundNeverExceedsPayment() {` | surefire 기본: `i3RefundNeverExceedsPayment` |
| Kotlin 메서드 | `@Test fun i3RefundNeverExceedsPayment() {` 또는 `` @Test fun `I-3 refund never exceeds payment`() { `` | 메서드 이름 그대로 |
| JS/TS 메서드 이름 | `function i3RefundNeverExceedsPayment() {` | 실행기가 정한다. 제목을 쓰면 아래 jest 행 |
| Go 테스트 함수 | `func TestI3RefundNeverExceedsPayment(t *testing.T) {` | `TestI3RefundNeverExceedsPayment` |
| Go 하위 테스트 | `t.Run("I-3 환불은 결제를 넘지 않는다", func(t *testing.T) {` (`TestRefund` 안) | `TestRefund/I3_환불은_결제를_넘지_않는다` |
| jest / vitest 제목 | `test('I-3 refund never exceeds payment', () => {` (`describe('refund')` 안) | jest-junit 기본: `refund I-3 refund never exceeds payment` |

몇 가지를 덧붙인다.
- 제목 문자열에서는 대문자 `I`를 쓴다. 소문자 `i3 refund`는 영어 낱말과 가리기 어려워 받지 않는다.
- pytest 매개변수에서는 ID를 함수 이름에 둔다. 대괄호 안 값은 경우마다 다르고, 비ASCII 글자는 escape되기 때문이다(X60).
- JUnit 5의 `@Tag("I-3")`와 `@DisplayName`은 보고서에 남지 않을 수 있다(X50, X60). 그래서 메서드 이름에 둔다.
- Go 표에서 `I-3` 대신 `I-3`을 써도 된다. Go가 공백을 `_`로 바꾸는 것은 실험으로 확인했다(X45).
- vitest의 junit 이름 모양과 Kotlin 백틱 이름이 보고서에 나오는 모양은 직접 확인하지 않았다.

### 3. 접는 규칙과 경계 규칙

코드 줄에서 테스트 이름 꺼내기:
- 토큰이 따옴표(`"`, `'`, `` ` ``) 안에 있으면 그 따옴표 안 글 전체가 이름이다.
- 따옴표 밖이면 토큰을 품은 글자·숫자·`_` 이어짐 전체가 이름이다(`test_i3_refund_caps`, `refundI3NeverExceedsPayment`).

보고서 이름과 맞출 때 접기:
1. testcase 이름 끝의 `[…]`(pytest 매개변수), `(…)`(JVM 메서드 인자), `#숫자`(Go 겹친 하위 테스트)를 뗀다.
2. 양쪽에서 글자와 숫자만 남기고, 소문자로 바꾼다. 그러면 대소문자, `-`, `_`, 공백, `::`, `/`, `.`의 차이가 모두 사라진다.
3. 접은 testcase 이름이 접은 코드 이름으로 끝나면 같은 테스트로 본다. 접은 `refund::tests::i3_refund_never_exceeds_payment`는 `refundtestsi3refundneverexceedspayment`이고, 이것이 `i3refundneverexceedspayment`로 끝난다. jest의 describe 앞말과 Go의 부모 테스트 이름도 같은 방법으로 넘어간다.

잘못 걸리는 경우를 막는 경계(X55, X62):
- 토큰 뒤에 이름이 이어지지 않으면 받지 않는다. 그래서 `"I-3",`, `"i2"`, `I-3 (`는 걸리지 않는다.
- 소문자 `i`는 앞이 낱말 경계일 때만 받는다. 그래서 `api3_`가 빠진다.
- 숫자는 끝까지 읽는다. 그래서 `i32`, `i30`은 I-3이 아니다.
- 그 스펙에 없는 ID는 버린다.
- check 파일 밖은 보지 않는다.
- 가짜 데이터 문자열이 `"I-3 Refund never exceeds"`처럼 이름 모양이면 여전히 걸린다. 그런 줄은 보고서가 있으면 맞는 testcase가 없어 "보고서에 없음"으로 드러난다.

### 4. 한 테스트가 둘을 덮을 때, 여럿이 하나를 덮을 때

- 한 테스트가 I-3과 I-5를 덮으면 이름에 둘을 잇는다(`i3_i5_refund_and_ledger`, `i3I5RefundAndLedger`, `"I-3 I-5 환불과 장부"`). 같은 줄이 두 불변 조건의 근거가 된다. 그 testcase가 실패하면 I-3과 I-5가 모두 Invariant violation이다.
- 테스트 여러 개가 I-3을 덮으면, 찾은 줄이 모두 I-3의 근거다. 출력에는 첫 줄 하나를 찍고 "외 n개"를 붙인다. 첫 줄은 check 필드에 적힌 파일 순서, 그 안의 줄 순서로 정한다. 같은 입력이면 같은 줄이 나온다.
- 보고서가 있으면, 맞는 testcase 중 하나라도 failure나 error면 Invariant violation이다. 실패한 testcase 이름을 모두 찍는다.
- 맞는 testcase가 모두 통과면 Convergence다.
- 근거 줄은 있는데 보고서에 맞는 testcase가 하나도 없으면 Absence("보고서에 없음")다.
- 일부만 보고서에 없으면 결과는 바꾸지 않고, 빠진 이름을 알림으로 찍는다.
- testcase 하나가 두 스펙의 같은 ID 근거와 모두 맞으면 "겹침"이다. 두 불변 조건 모두 확인 못 함이 되고, slug를 붙이라는 안내가 나온다.

### 5. 규격을 어긴 이름의 보고

규격에 맞는 줄이 하나도 없어서 그 불변 조건이 Absence일 때만, vg는 느슨한 찾기를 한 번 더 한다. 느슨한 찾기 정규식은 다음과 같다.

```
(^|[^\p{L}\p{N}])(I|i)[-_ ]?([0-9]+)($|[^\p{N}])
```

이 정규식으로 check 파일에서 그 ID가 든 줄을 찾는다. 찾으면 Absence 줄 아래에 "규격 밖 이름 후보"로 최대 3줄을 찍는다. 각 줄에 `파일:줄`과 까닭 하나를 붙인다. 까닭은 셋 중 하나다.
- "ID 뒤에 이름이 이어지지 않음": `testI3()`, `"I-3"`
- "ID 뒤에 글자가 바로 붙음": `refund_i3x`
- "제목에서 소문자 i": `it('i3 refund …')`

결과는 여전히 Absence이고 exit code도 같다. 규격 밖 후보를 Convergence로 올리지 않는다. 그래서 가짜 데이터 문자열(X55)이 통과로 바뀌지 않는다. 후보 줄은 고칠 자리를 알려 주는 용도일 뿐이다. 규격에 맞는 줄이 하나라도 있으면 느슨한 찾기를 하지 않는다. 그래서 테스트 데이터가 많은 파일에서도 출력이 늘지 않는다.

예시: `src/refund.rs`에 `fn refund_never_exceeds_payment_i3()`만 있다고 하자. `_i3` 앞은 `_`라서 경계가 맞다. 하지만 뒤가 `()`라서 이름이 이어지지 않는다. 그래서 규격에 맞지 않고, vg는 다음처럼 찍는다.

```
Absence  I-3 환불 금액은 결제 금액을 넘지 않는다
  규격 밖 이름 후보 src/refund.rs:<줄>  fn refund_never_exceeds_payment_i3()  (ID 뒤에 이름이 이어지지 않음)
```

이름을 `i3_refund_never_exceeds_payment`로 바꾸면 Convergence가 된다.
