# 개념 이름을 코드에 잇는 방법

스펙 게이트 1차에서 사람이 다시 연 질문(A가 B를 쓰는지 볼 때 B의 코드 이름을 어디서 얻을까)을 다시 보려고 모았다. 바깥 자료는 논문과 도구 문서를 읽었다. 이 저장소는 commit d392b91의 작업 트리를 읽었고, bake 저장소는 commit a3bbec2를 읽었다. 읽기만 했다. 지난 스펙 수는 이번 스펙(2026-12-10-spec-verification-ripgrep)을 뺀 4개, 설계 관계 25개로 셌다.

## Reflexion 기법과 바깥 도구

### X20. Reflexion 기법은 관계마다가 아니라 고수준 개체마다 코드 쪽을 한 번 적는 지도를 따로 두고, 지도 한 줄은 파일·폴더·함수 이름에 거는 정규식이다
- source: G. C. Murphy, D. Notkin, "Reengineering with Reflexion Models: A Case Study", IEEE Computer 30(8):29-36, 1997, 30~32쪽. https://www.cs.ubc.ca/~murphy/papers/rm/rm-case-study.pdf

사용자는 고수준 모델, 소스 모델, 지도 세 가지를 따로 적는다. 컴파일러 예의 지도는 33줄이고 첫 줄은 `[ file=scanner.* mapTo=Parse ]`다. Excel 사례의 지도는 `[ file=^shtreal\.c mapTo=Sheet ]`처럼 적었고, 논문은 처음 지도를 적는 데 보통 10~30분이 걸린다고 했다.

### X21. Reflexion 지도는 작게 시작해 필요한 곳만 늘리고, 줄 순서가 있어 위쪽 줄이 먼저 맞으며, 지도에 걸리지 않은 연결은 따로 보고한다
- source: 같은 논문 31~34쪽

Excel(C 120만 줄, 약 400 파일)의 첫 지도는 170줄이었고, 다른 사용자는 10~20줄로 시작했다. 엔지니어는 함수 하나를 다른 모듈로 옮길 때 `[ function=^ExplodeMergeCells$ mapTo=Sheet ]`를 지도 맨 위에 더했다. 지도는 1,425줄까지 늘었다. 지도에 걸리지 않은 호출은 "unmapped arc" 파일에 따로 남았다(첫 모델은 호출의 61%만 요약했다).

### X22. Reflexion의 고수준 화살표 하나는 관계 이름과 상관없이 "이쪽 코드가 저쪽 코드와 어떤 연결이든 있다"로 확인한다
- source: 같은 논문 30쪽(Convergence, Divergence, Absence의 정의), 34쪽(Augmenting the source model)

엔지니어는 소스 모델에 전역 변수 참조를 더했다. 그러자 화살표의 뜻이 "부른다"에서 "주고받는다"로 바뀌었다. 논문은 엔지니어가 바뀐 모델을 읽는 데 문제가 없었다고 적었다. 그러니 설계 관계의 rel이 "가진다"든 "쓴다"든 확인은 같은 "코드 연결이 있다"로 할 수 있다.

### X23. 아키텍처 검사 도구는 개념 하나를 경로나 패키지 패턴 한 줄로 묶고, 그 이름을 여러 규칙이 다시 쓴다
- source: Sonargraph 문서 https://eclipse.hello2morrow.com/doc/standalone/content/architecture_components_artifacts.html , ArchUnit 사용자 안내 https://www.archunit.org/userguide/html/000_Index.html

Sonargraph는 `artifact Business { include "Core/**/business/**" }`처럼 적는다. DSL 파일에서 먼저 나온 패턴이 이긴다. 맞는 것이 없는 패턴은 경고를 받는다. ArchUnit은 `.layer("Service").definedBy("..service..")`로 층을 한 번 정하고 규칙에서 층 이름을 쓴다. ArchUnit의 PlantUML 검사는 그림의 상자마다 `[Some Source] <<..some.source..>>`처럼 패키지 패턴을 붙인다. 상자 이름과 코드 패턴이 그림 한 곳에 같이 있다.

### X24. 경로를 규칙마다 직접 적는 도구는 개념 이름을 따로 두지 않고 모듈 이름이나 경로 자체를 개념으로 쓴다
- source: dependency-cruiser rules-reference https://github.com/sverweij/dependency-cruiser/blob/main/doc/rules-reference.md , import-linter contract types https://import-linter.readthedocs.io/en/v2.7/contract_types.html

dependency-cruiser 규칙은 `"from": { "path": "^src/features/" }, "to": { "path": "^src/shared/" }`처럼 정규식을 규칙마다 적는다. `^src/([^/]+)/`와 `$1`로 규칙 하나가 여러 폴더를 덮는다. import-linter는 `source_modules = mypackage.one`처럼 Python 모듈 이름을 적는다. 두 도구에는 "환불 요청" 같은 개념 이름 칸이 없다.

### X25. 경로로 개념을 알 수 없을 때 도구는 코드 안의 표시를 읽지만, 그 표시는 언어마다 다르다
- source: https://blog.hello2morrow.com/2018/04/using-annotations-or-other-criteria-for-architectural-models/ , https://docs.structurizr.com/java/component/introduction , https://livingdocumentation.github.io/livingdoc-maven-plugin/glossary.html

Sonargraph는 `include "JavaHasAnnotationValue: com.company.FunctionalModule: name: Customer"`로 Java annotation 값을 읽는다. 문서는 코드 생성기가 여러 모듈의 class를 한 package에 둘 때 이 방법이 낫다고 했다. Structurizr는 `@Controller` annotation이나 `Repository`로 끝나는 type 이름으로 component를 찾는다. Living Documentation 플러그인은 `@Glossary`가 붙은 class로 용어집을 만든다. 모두 Java나 C# 같은 언어별 분석이 필요하다.

### X26. 지도를 고칠 수 있는 사람은 지도를 고쳐 위반을 감출 수 있고, 주기적으로 찾은 위반은 대부분 고쳐지지 않았다
- source: J. Rosik, J. Buckley, M. Ali Babar, "Design Requirements for an Architecture Consistency Tool", PPIG 2009, 4~6쪽. https://www.ppig.org/files/2009-PPIG-21st-rosik.pdf

IBM에서 2년 동안 jRMTool로 넉 달마다 검사했다. 찾은 위반 대부분은 마지막 검사까지 남았다. 개발자가 위반을 지도에 넣어 감춘 일이 세 번 있었다. 저자들은 위반을 생기는 순간에 알리고, 지도와 설계를 바꾸는 권한을 나누자고 했다.

### X27. 지도를 자동으로 만드는 연구는 의존 그래프와 학습 모델을 쓴다
- source: A. Christl, R. Koschke, M.-A. Storey, WCRE 2005 89-98쪽(서지만 읽음), R. A. Bittencourt 외, WCRE 2010 163-172쪽(서지만 읽음), R. Jabeen 외, "When Does the Dependency Graph Help Code-to-Architecture Mapping?", arXiv 2610.19769, 2026 https://arxiv.org/abs/2610.19769

Christl 외는 사람이 일부 적은 지도에서 출발해 나머지 파일을 군집으로 붙인다. Bittencourt 외는 정보 검색 점수를 쓴다. Jabeen 외는 의존 그래프 위의 GCN과 GAT를 비교했다. 셋 다 코드 맵이나 학습 모델이 필요하다. vg가 지킬 선(코드 맵 없음, 모델 없음) 밖이다. Christl과 Bittencourt 논문은 본문을 읽지 못했다.

## 이 저장소와 지난 스펙

### X28. 지난 설계 관계 25개에 나온 개념 이름은 36개이고, 둘 이상의 관계에 나오는 개념은 6개, 두 스펙에 나오는 개념은 2개다
- source: REPL에서 docs/specs/*/spec.html의 M 블록 data-from, data-to를 읽어 셈 (d392b91)

"Intent 항목"은 관계 5개와 스펙 2개에 나온다. "스펙 내보내기"도 스펙 2개에 나온다. 나머지 4개(스펙 블록, frame 보고, pathIndex, sharingState)는 한 스펙 안에서 2~4번 나온다. 개념마다 코드 자리를 한 번 적으면 이 반복은 한 줄로 줄어든다.

### X29. to 개념을 어느 스펙의 from에서 찾아도 25개 중 8개만 이름을 얻고, 개념 36개 중 16개는 어느 관계의 from도 아니라서 코드 자리가 한 번도 붙지 않았다
- source: REPL에서 M 블록의 to 값이 스펙 4개 어느 M 블록의 from과 같은지 셈 (d392b91)
- basis: X9

같은 스펙 안으로 좁히면 6개다(research/measure.md X9). 코드 자리가 없는 16개는 "engine 경로", "main CI 실행", "작업 기록", "기본 브랜치 commit" 같은 것이다.

### X30. at의 #Symbol 20개 중 16개는 함수 이름이고 타입 이름은 4개라서, at은 개념이 사는 곳보다 관계를 하는 함수를 가리킨다
- source: REPL에서 M 블록 data-at의 # 뒤 이름이 대문자로 시작하는지 셈 (d392b91), engine/crates/vg-store/src/intent.rs:26-34@d392b91

타입 4개는 SpecExport, IntentPlaces, Store, WorkRecord다. "Intent 항목"이 from인 관계의 at은 `import_intent`, `write_intent_item`이다. 그런데 Intent 항목을 담는 타입은 `IntentEntry`다. 그래서 다른 관계의 at으로 to 개념의 코드 이름을 얻으면 함수 이름이 나온다.

### X31. 영어 식별자 꼴로 적은 개념 이름도 코드에 그대로 나오지 않는다
- source: REPL에서 영문 식별자 꼴 개념 14개를 원래 꼴, snake_case, PascalCase로 `grep -rlwE` 함 (engine/crates의 .rs, d392b91)

pathIndex, sharingState, termBundle 같은 구체 이름 10개는 어느 꼴로도 없었다. 맞은 4개는 frame, term, project, registration 같은 일반 단어다. 그런 단어는 어느 파일에나 있어 근거가 못 된다.

### X32. vg는 이미 설계 관계의 from과 to를 용어(term)의 이름과 별칭으로 맞추고, 비슷한 이름 맞추기는 만들지 않았다
- source: engine/crates/vg-verify/src/intent.rs:136-142@d392b91, engine/crates/vg-store/src/ontology.rs:37-39@d392b91, engine/crates/vg-model/src/item.rs:47-55@d392b91, engine/ARCHITECTURE.md:182@d392b91, engine/ARCHITECTURE.md:380@d392b91

`find_term`은 용어의 이름과 별칭(`aliases`)을 접어서 같은지 본다. 맞는 용어가 없으면 그 관계는 `unchecked`다. 용어에는 코드 경로 칸이 없다.

### X33. 용어는 모델이 문서에서 뽑아 .vg/ontology/terms.ttl에 두고, solo mode에서는 .vg 전체가 git에 들어가지 않으며, 파일 hook은 파일 경로에 든 용어 이름으로 기억을 찾는다
- source: engine/ARCHITECTURE.md:125@d392b91, engine/ARCHITECTURE.md:324@d392b91, engine/docs/decisions/0066-solo-mode-and-team-mode.md:7-8@d392b91, engine/docs/decisions/0065-file-hook-reads-a-path-index.md:9@d392b91

용어 파일은 `vg build`가 모델을 불러 만든다. 그래서 용어가 없는 프로젝트는 별칭을 붙일 곳도 없다. 용어에 `refund` 같은 별칭을 더하면 `src/refund.rs`를 여는 순간 파일 hook이 그 용어의 기억도 보여 준다.

### X34. 4단계가 관찰하는 연결은 "블록 → 파일"이고, 개념 → 파일이 아니다
- source: engine/crates/vg-cli/src/links.rs:72-96@d392b91, engine/crates/vg-cli/src/links.rs:190-214@d392b91, engine/crates/vg-cli/src/links.rs:335-384@d392b91, engine/docs/decisions/0068-spec-items-reach-the-file-that-implements-them.md:8-11@d392b91, engine/crates/vg-verify/src/intent_places.rs:15@d392b91

`Implements:` 줄은 그 commit이 바꾼 파일 모두에 블록을 잇는다. 그래서 설계 관계 "주문 가진다 환불 요청"을 구현한 commit은 주문 파일과 환불 파일을 구분 없이 잇는다. 연결은 기본 브랜치 history에서 다시 만들고 cache에만 둔다. 이름 바꿈은 연결을 따라 옮긴다. 파일 hook은 이 연결 중 불변 조건(I)과 결정(D)만 보여 준다.

### X35. 이 저장소에는 지금 관찰 연결의 재료가 없다
- source: `git log --format=%H -i --grep='^implements:' | wc -l` → 0, `git log --oneline | wc -l` → 618, `git ls-files | grep -c '^\.vg/'` → 0 (d392b91)

commit 618개 중 `Implements:` 줄을 가진 것이 없다. .vg가 commit되지 않아 작업 기록도 history에 없다. 그래서 관찰만으로 개념의 코드 자리를 채우는 방법은 이 저장소에서 아직 아무것도 내지 못한다.

### X36. GitHub Actions checkout의 기본 fetch-depth는 1이고, 이 저장소 CI는 0으로 전체 history를 받는다
- source: https://github.com/actions/checkout (README의 fetch-depth 설명), .github/workflows/ci.yml:23-25@d392b91

history에서 이름 바꿈을 읽는 확인은 기본 설정의 다른 저장소 CI에서 commit 하나만 본다. 그런 CI에서는 이름 바꿈 힌트가 나오지 않는다.

### X37. bake는 설계 관계의 from과 to에 파일 꼴 값을 넣으면 오류를 낸다
- source: bake lib/specblocks.ts:119-120@a3bbec2, bake lib/specblocks.ts:613@a3bbec2

오류 글은 "개념 이름이 아니다: … (코드 자리는 at에 적는다)"다. 그래서 코드 이름은 from과 to가 아닌 다른 곳에 있어야 한다.

### X38. 스펙의 용어 풀이에는 3~12개 항목만 있고, 지난 관계의 from 25개 중 4개, to 25개 중 3개만 같은 스펙의 용어 풀이에 있다
- source: REPL에서 각 spec.html의 `<section data-role="glossary">` 안 `<dt>`를 읽어 M 블록의 from, to가 든 항목이 있는지 셈 (d392b91)

용어 풀이는 사람이 읽는 설명이다. 설계 관계의 개념을 모두 담지 않는다. 형식도 bake의 스펙 HTML이다.

## 제안

세 옵션 모두 줄 번호를 적지 않는다. 세 옵션 모두 확인 중에 모델을 부르지 않는다. 근거는 늘 코드 한 줄이다. 관찰만으로 개념의 코드 자리를 채우는 옵션은 넣지 않았다. 관찰 연결은 개념이 아니라 블록을 파일에 잇는다(X34). 이 저장소에는 그 재료가 아직 없다(X35).

예시는 같다. 스펙에 설계 관계 "주문 가진다(`has`) 환불 요청"이 있다. 불변 조건 I-3은 "환불 금액은 결제 금액을 넘지 않는다"이다. 코드는 `src/order.rs`와 `src/refund.rs`다.

### 옵션1 (추천). 개념마다 코드 자리를 한 번 적는 프로젝트 지도 파일을 둔다

vg가 할 일:
- vg는 `.vg/concepts` 한 파일을 읽는다. 한 줄은 개념 이름 하나와 경로 패턴 하나 이상이다. 경로 패턴은 .gitignore 꼴이고 파일이나 폴더를 가리킨다. 한 파일은 먼저 맞은 줄의 개념에 속한다.
- 패턴에 맞는 파일이 하나도 없는 개념 줄은 Absence다. 근거는 지도 파일의 그 줄이다. git이 그 파일의 이름 바꿈을 보았으면 새 경로를 함께 보여 준다.
- 설계 관계 "A rel B"는 rel과 상관없이 같은 방법으로 확인한다(X22). A 파일들에서 import 꼴 줄(D15의 목록) 중 B의 이름이 이름 경계로 든 줄을 찾는다. B의 이름은 B 파일의 확장자를 뗀 이름이고, mod.rs나 index.ts면 폴더 이름이다(첫 초안의 규칙). 줄이 있으면 Convergence, 없으면 Absence다.
- A나 B가 지도에 없으면 그 관계는 "확인 못 함"이고 수만 센다. Reflexion의 지도에 걸리지 않은 연결 보고와 같다(X21).
- 새 연결 찾기는 at 파일 대신 지도에 든 파일을 본다. 개념 A 파일에 더한 import 줄이 개념 C의 이름을 담고 A→C 관계가 어느 승인된 스펙에도 없으면 Divergence다.
- at은 그대로 둔다. #Symbol이 있는 at은 지금처럼 정의 줄로 확인한다(D13). at의 순서는 아무 뜻도 갖지 않는다. 첫 초안의 "첫 자리가 뒤 자리를 쓴다" 규칙은 이 옵션이 대신한다.

예:
```
# .vg/concepts
주문        src/order.rs
환불 요청    src/refund.rs
결제        src/payment/
```
- `src/order.rs:3`이 `use crate::refund::RefundRequest;`이면 이 관계은 그 줄로 Convergence다.
- 누가 `src/refund.rs`를 `src/billing/refund.rs`로 옮기면 지도의 "환불 요청" 줄이 Absence가 된다. 출력에는 git이 본 새 경로가 같이 나온다. 사람은 지도 한 줄을 고친다. 환불 요청을 쓰는 스펙이 몇 개든 스펙은 고치지 않는다.
- I-3을 지키려고 개발자가 `src/refund.rs`에 `use crate::payment::Payment;`를 더했다고 하자. "환불 요청 → 결제" 관계가 스펙에 없으면 이 줄이 Divergence로 나온다. 스펙 작성자는 6단계에서 그 관계를 스펙에 더할지 정한다. I-3은 관계가 아니라서 이 지도로 확인하지 않는다. I-3은 불변 조건 확인이 다룬다.

사람이 손으로 할 일:
- 스펙 작성자는 새 개념이 처음 나올 때 지도에 한 줄을 더한다. 지난 스펙 4개라면 개념 36개다(X28). 폴더 패턴을 쓰면 줄이 줄어든다.
- 개발자는 파일이나 폴더를 옮길 때 그 개념 줄을 고친다. vg verify가 그 줄을 Absence로 알려 준다.
- 스펙의 at은 적지 않아도 된다. at이 있으면 symbol 확인을 더 받는다.

잃는 것:
- vg에 새 파일 형식이 하나 는다. 다른 저장소가 이 형식에 기댄다.
- 지도를 고치면 위반을 감출 수 있다(X26). 지도 파일의 변경은 pull request diff에 보이지만, vg가 따로 막지는 않는다.
- 한 파일에 두 개념이 살면 먼저 맞은 개념 하나만 갖는다. 그 두 개념 사이의 관계는 같은 파일 안 관계라서 F7처럼 다뤄야 한다.
- 같은 모듈 안 호출과 import 꼴이 아닌 연결은 보지 못한다(R4와 같다).
- solo mode에서는 지도도 intent 파일처럼 git에 없어 CI가 못 본다(X33).
- 이름 바꿈 힌트는 전체 history가 있어야 나온다(X36).

받치는 사실: X20, X21, X22, X23, X28, X29, X30, X31, X34, X37

### 옵션2. 용어(term)에 코드 이름을 별칭으로 붙인다

vg가 할 일:
- vg는 지금처럼 from과 to를 용어의 이름과 별칭으로 찾는다(X32).
- B 용어의 별칭 중 코드 식별자 꼴(공백 없는 ASCII)을 B의 코드 이름으로 쓴다.
- A 쪽 파일은 지금처럼 그 관계의 at 첫 자리에서 얻는다. 그 파일에서 B의 코드 이름이 이름 경계로 든 줄을 찾는다.
- 새 연결 찾기는 더한 import 줄에 어떤 용어의 코드 별칭이 들었는지로 개념을 알아낸다.

예:
- 사람은 화면 편집기에서 용어 "환불 요청"에 별칭 `refund`와 `RefundRequest`를 더한다.
- 이 관계의 at이 `src/order.rs`이면 `src/order.rs:3 use crate::refund::RefundRequest;`로 Convergence다.
- `src/refund.rs`를 다른 폴더로 옮겨도 이름이 그대로면 아무것도 고치지 않는다. 대신 모듈 이름을 `refund`에서 `refunds`로 바꾸면 별칭을 고쳐야 한다.
- I-3은 이 옵션에서도 확인 대상이 아니다. 대신 별칭 `refund`가 생기면 `src/refund.rs`를 열 때 파일 hook이 "환불 요청"의 기억을 보여 준다(X33).

사람이 손으로 할 일:
- 프로젝트가 `vg build`로 용어를 먼저 만들어야 한다. 그 단계에서 모델을 부른다.
- 사람은 개념마다 코드 별칭을 한 번 붙인다.
- 스펙 작성자는 관계마다 A 쪽 at을 지금처럼 적는다.

잃는 것:
- 용어가 없거나 kind가 없는 프로젝트는 아무것도 확인하지 못한다.
- 문서 속 다른 이름과 코드 이름이 같은 별칭 목록에 섞인다. `refund` 같은 짧은 별칭은 기억 찾기와 파일 hook에도 걸린다.
- A 쪽 파일은 여전히 관계마다 at으로 적어야 한다. 파일을 옮기면 그 파일을 적은 스펙마다 at을 고친다.
- solo mode에서는 terms.ttl이 git에 없어 CI가 못 본다(X33).

받치는 사실: X31, X32, X33, X22

### 옵션3. 스펙마다 용어 풀이에 개념의 코드 자리를 적는다

vg가 할 일:
- bake가 용어 풀이 항목의 코드 자리(예: `<dt data-at="src/refund.rs">환불 요청</dt>`)를 스펙 내보내기 JSON에 넣는다. vg는 그것을 intent 파일에 옮긴다.
- 확인은 옵션1과 같다. 다만 지도는 그 스펙 안에서만 쓴다.

예:
- 스펙 용어 풀이에 "주문 → src/order.rs", "환불 요청 → src/refund.rs"를 적는다. 이 관계은 `src/order.rs:3`의 import 줄로 Convergence다.
- `src/refund.rs`를 옮기면 "환불 요청"을 적은 스펙마다 용어 풀이를 고쳐야 한다.
- I-3은 이 옵션에서도 확인 대상이 아니다.

사람이 손으로 할 일:
- 스펙 작성자는 스펙마다 관계에 나오는 개념을 모두 용어 풀이에 적는다. 지금 용어 풀이는 그중 일부만 담는다(X38).
- 파일을 옮기는 개발자는 승인된 스펙 여러 개를 고친다.

잃는 것:
- vg와 bake를 같이 바꿔야 한다. 다른 스펙 도구는 같은 칸을 따로 만들어야 한다. 사람이 원하지 않은 "bake에 묶임"이 커진다(X37).
- 같은 개념을 스펙마다 다시 적는다(X28).
- 승인된 스펙을 코드 이동 때문에 고쳐야 한다.

받치는 사실: X28, X37, X38
