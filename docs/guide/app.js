"use strict";

const JOURNEY_STEPS = [
  {
    id: "spec",
    step: "STEP 01",
    title: "기획 · 스펙 작성",
    humanTitle: "규칙과 설계 약속 정하기",
    humanDesc: "\"결제는 항상 멱등해야 해\", \"운영 DB는 dropdb 금지\"",
    agentTitle: "구조화된 스펙·규칙 등록",
    agentDesc: "vg_intent_put · vg_state · vg_propose 호출",
    vgTitle: "근거 검증 & 미리 계산",
    vgDesc: "문서 인용·예시 자가 테스트 후 graph.idx 컴파일",
    visible: [
      "팀 규칙을 평소 말로 알려주면 즉시 적용되고, 문서에서 뽑아낸 항목은 승인 목록으로 올라옵니다.",
      "설계 결정(D), 절대 깨지면 안 되는 불변식(I), 모듈 간 관계(M)를 bake 없이도 바로 등록할 수 있습니다.",
      "승인 전에는 어떤 에이전트 제안도 작업을 막지 않습니다."
    ],
    internal: [
      "인용 문장이 실제 문서에 있는지, 규칙이 예시 명령을 정확히 막고 통과시키는지 기계적으로 검사합니다.",
      "스펙에 적힌 개념과 코드 위치를 Entity(개체)에 자동으로 이어 붙입니다.",
      "계층 관계(예: 운영 DB → DB)와 역관계를 미리 계산해 빠른 바이너리 파일(.vg/cache/graph.idx)로 묶어 둡니다."
    ],
    jumpHref: "#stage-1",
    jumpLabel: "1단계에서 자세히 보기 →"
  },
  {
    id: "code",
    step: "STEP 02",
    title: "코드 구현 중",
    humanTitle: "기능 구현 요청",
    humanDesc: "에이전트에게 코드 수정과 명령 실행을 맡김",
    agentTitle: "파일 열기 · 수정 · 명령 실행",
    agentDesc: "Read / Edit / Bash 도구 호출",
    vgTitle: "기억 주입 & 위험 명령 차단",
    vgDesc: "파일 열 때 3.6ms 기억 전달 · 명령 전 2.8ms 차단",
    visible: [
      "에이전트가 소스 파일을 열면, 이 파일이 지켜야 할 불변식·결정·관련 사실이 자동으로 전달됩니다.",
      "운영 DB를 지우는 등 규칙에 어긋난 명령은 실행되기 직전에 멈추고, 대안과 함께 한 줄로 이유를 알려줍니다.",
      "규칙이 잘못 막았다면 대화 중 \"이번만 허용\" 또는 \"예외 추가\"로 바로 풀 수 있습니다."
    ],
    internal: [
      "Bash 명령은 구문 트리(tree-sitter-bash)로 읽어 따옴표 안 문자열(echo 등)은 통과시키고, 숨겨진 위험 명령만 정확히 잡아냅니다.",
      "파라미터를 개체 계층으로 해석해 상위 종류 규칙 하나로 하위 대상을 모두 막습니다(평균 2.8ms).",
      "파일을 처음 수정하는 순간에는 놓치기 쉬운 불변식을 한 번 더 상기시켜 줍니다."
    ],
    jumpHref: "#stage-2",
    jumpLabel: "2·3단계 시뮬레이터 체험하기 →"
  },
  {
    id: "test",
    step: "STEP 03",
    title: "테스트 작성",
    humanTitle: "검증용 테스트 요청",
    humanDesc: "스펙의 불변식을 증명할 테스트 코드 작성",
    agentTitle: "테스트 파일 열기 · 작성",
    agentDesc: "tests/billing.rs 열기 및 테스트 함수 구현",
    vgTitle: "수용 기준 & 이름 규칙 안내",
    vgDesc: "A 블록이 덮는 불변식(I)과 i1_/a1_ 접두사 주입",
    visible: [
      "스펙에 연결된 테스트 파일을 열면, 어떤 불변식(I1)을 증명해야 하는지 자동으로 뜹니다.",
      "vg verify가 테스트를 바로 인식할 수 있도록 i1_... 또는 a1_... 같은 테스트 이름 규칙을 함께 안내합니다."
    ],
    internal: [
      "graph.idx의 파일 번들(bundles)에서 테스트 파일에 매달린 수용 기준(A)만 골라 3.6ms 안에 꺼냅니다.",
      "전체 메모리를 읽지 않기 때문에 프로젝트가 커져도 체감 지연이 없습니다."
    ],
    jumpHref: "#stage-3",
    jumpLabel: "3단계 테스트 파일 훅 미리보기 →"
  },
  {
    id: "verify",
    step: "STEP 04",
    title: "구현 완료 · PR 검증",
    humanTitle: "vg verify 실행 및 새 연결 정리",
    humanDesc: "스펙에 없던 연결을 한 문장으로 결정 후 PR",
    agentTitle: "검증 결과 확인 · 스펙 보강",
    agentDesc: "vg diff로 변경 요약 작성 · 필요 시 스펙 갱신",
    vgTitle: "정적 구조 검증 & 경계 감시",
    vgDesc: "ast-grep + 선택적 SCIP · JUnit 결과 · 금지 관계 실패",
    visible: [
      "vg verify가 코드와 스펙을 대조해 지켜진 약속(Convergence)과 빠진 항목(Absence)을 한눈에 보여줍니다.",
      "금지된 계층 의존(예: 검증 모듈이 빌드 모듈 호출)이 생기면 Forbidden link로 즉시 실패 처리합니다.",
      "스펙에 없던 새 연결이 생기면 대화 끝에서 \"스펙에 추가할까요, 구현 세부로 숨길까요?\"라고 한 번만 묻습니다."
    ],
    internal: [
      "다단계 re-export(pub use, export from)까지 따라가며 실제 연결을 확인합니다.",
      "JUnit XML(--test-report)을 넘기면 실패한 테스트가 이름만 맞아서 통과되는 구멍을 막습니다.",
      "index.scip 파일이 있으면 자동으로 메서드 호출과 인터페이스 구현까지 정밀 검증으로 승격합니다."
    ],
    jumpHref: "#stage-4",
    jumpLabel: "4단계 검증 시뮬레이터 보기 →"
  },
  {
    id: "maintain",
    step: "STEP 05",
    title: "배포 후 유지보수",
    humanTitle: "과거 결정 추적 · 그래프 관리",
    humanDesc: "\"이 코드 왜 이렇게 짰지?\" → vg why / vg view",
    agentTitle: "리팩터링 · 장애 분석",
    agentDesc: "vg_query로 과거 맥락 조회 후 안전하게 수정",
    vgTitle: "커밋 이력 추적 & AST 이탈 감지",
    vgDesc: "메인 브랜치 Trace 자동 기록 · 진짜 변경만 Drift 경고",
    visible: [
      "vg why 파일:줄번호를 치면 해당 줄을 감싼 함수, 커밋, 누가 어떤 스펙으로 결정했는지 바로 나옵니다.",
      "vg view --open으로 프로젝트 지식 그래프를 브라우저에서 보고, vg review open으로 수정·되돌리기할 수 있습니다.",
      "단순 줄바꿈이나 포맷팅 정리에는 가짜 경고를 띄우지 않고, 진짜 약속이 사라졌을 때만 Drift로 알려줍니다."
    ],
    internal: [
      "세션이 시작될 때 백그라운드에서 메인 브랜치 커밋을 따라가며 스펙이 지켜진 근거 줄을 Trace로 자동 축적합니다.",
      "줄 문자열이 달라져도 AST(구문 트리)로 심볼과 임포트가 살아 있는지 확인해 오탐 경고를 없앴습니다."
    ],
    jumpHref: "#glossary",
    jumpLabel: "관련 용어 한눈에 찾기 →"
  }
];

const STAGE1_MODES = {
  state: {
    label: "사람이 직접 말했을 때 (vg_state)",
    steps: [
      { tag: "1. 발화", title: "개발자가 말로 규칙 전달", desc: "\"팀 규칙: database 종류에는 dropdb 금지\"", state: "lit" },
      { tag: "2. 확인", title: "발화 일치 & 예시 자가 테스트", desc: "내가 실제로 한 말인지 확인하고, 예시 명령을 직접 시험", state: "lit" },
      { tag: "3. 반영", title: "즉시 적용 (별도 승인 없음)", desc: "사람이 직접 지시했으므로 곧바로 rules.jsonl에 기록", state: "ok" },
      { tag: "4. 추론", title: "계층·관계 미리 계산", desc: "상위/하위 종류와 별칭을 미리 펼쳐서 정리", state: "lit" },
      { tag: "5. 압축", title: "빠른 조회 인덱스 갱신", desc: ".vg/cache/graph.idx 생성 (지워도 자동 복구)", state: "ok" }
    ],
    payloadTitle: "에이전트가 보내는 요청: vg_state",
    payload: `{
  "statement": "database 종류에는 dropdb를 실행하지 않는다.",
  "quote": "팀 규칙: database 종류에는 dropdb 금지",
  "rule": {
    "tool": "Bash",
    "field": "command",
    "pattern": "dropdb\\\\s+(?P<db>[^\\\\s;&|]+)",
    "constraint": "param_is_kind",
    "param": "db",
    "values": ["database"],
    "blocked_example": "dropdb billing-db",
    "allowed_example": "dropdb local-scratch",
    "alternative": "스테이징 스냅샷이나 DBA 마이그레이션 티켓을 사용하세요."
  }
}`,
    activeIdx: ["header", "gate", "route", "bundles", "memory"]
  },
  propose: {
    label: "에이전트가 문서·코드에서 뽑았을 때 (vg_propose)",
    steps: [
      { tag: "1. 분석", title: "에이전트가 초안 제출", desc: "문서·코드에서 용어·종류·관계·사실·규칙을 구조화해 제안", state: "lit" },
      { tag: "2. 검사", title: "기계적 3중 근거 검증", desc: "실제 파일 인용 여부 · 스키마(frame.toml) · 예시 자가 테스트", state: "lit" },
      { tag: "3. 대기", title: "승인 대기열에 보관", desc: "사람이 승인하기 전에는 어떤 명령도 절대 막지 않음", state: "lit" },
      { tag: "4. 승인", title: "사람 승인 & 이력 기록", desc: "대화 중 승인(vg_review) 또는 vg review approve로 확정", state: "ok" },
      { tag: "5. 압축", title: "사전 계산 후 인덱스 갱신", desc: "확정된 지식을 graph.idx로 컴파일해 즉시 활용", state: "ok" }
    ],
    payloadTitle: "에이전트가 보내는 요청: vg_propose",
    payload: `{
  "kinds": [
    { "id": "database", "label": "Database" },
    { "id": "production-database", "parent": "database" }
  ],
  "entities": [
    {
      "label": "billing-db",
      "aliases": ["billing_db", "결제 DB"],
      "kinds": ["production-database"],
      "anchors": ["src/billing.rs#BillingDb"],
      "source_path": "docs/ops.md",
      "quote": "Never run dropdb against billing-db."
    }
  ]
}`,
    activeIdx: ["header", "gate", "route", "bundles", "memory"]
  },
  intent: {
    label: "설계 스펙을 등록할 때 (vg_intent_put)",
    steps: [
      { tag: "1. 등록", title: "스펙 블록 입력", desc: "결정(D)·불변식(I)·수용 기준(A)·모듈 관계(M)를 바로 등록", state: "lit" },
      { tag: "2. 대조", title: "아키텍처 규칙(frame) 확인", desc: "M 블록이 허용된 관계인지, 금지된 방향인지 즉시 진단", state: "lit" },
      { tag: "3. 연결", title: "개체·코드 위치 자동 동기화", desc: "스펙 속 개념과 파일 경로를 entities.jsonl에 자동 연결", state: "ok" },
      { tag: "4. 저장", title: "스펙 파일 기록", desc: ".vg/ontology/intent/<spec>.json에 깔끔하게 정렬 저장", state: "lit" },
      { tag: "5. 압축", title: "파일·테스트 번들 갱신", desc: "파일을 열자마자 약속이 뜨도록 graph.idx 갱신", state: "ok" }
    ],
    payloadTitle: "에이전트가 보내는 요청: vg_intent_put",
    payload: `{
  "spec": "2026-12-15-billing",
  "blocks": [
    { "id": "D1", "kind": "D", "title": "결제 기록은 BillingDb만 사용", "at": ["src/billing.rs#BillingDb"] },
    { "id": "I1", "kind": "I", "title": "결제 처리는 항상 멱등해야 함", "at": ["src/billing.rs#charge"] },
    { "id": "A1", "kind": "A", "title": "멱등성 테스트 통과", "covers": ["I1"], "check": ["tests/billing.rs"] },
    { "id": "M1", "kind": "M", "from": "billing-service", "rel": "uses", "to": "ledger", "at": ["src/billing.rs"] }
  ]
}`,
    activeIdx: ["header", "route", "bundles", "memory"]
  }
};

const STAGE2_PRESETS = [
  { id: "direct", label: "dropdb billing-db", cmd: "dropdb billing-db" },
  { id: "quoted", label: 'echo "a; dropdb billing-db"', cmd: 'echo "a; dropdb billing-db"' },
  { id: "nested", label: "sudo bash -c 'dropdb billing_db'", cmd: "sudo env PAGER=cat bash -c 'dropdb billing_db'" },
  { id: "safe", label: "dropdb local-scratch", cmd: "dropdb local-scratch" }
];

const STAGE3_ROUTES = {
  prompt: {
    label: "1. 질문할 때 (Prompt 훅)",
    context: 'QueryContext::PromptText { text: "billing-db 스키마 바꿀 때 주의할 점?" }',
    latency: "gate + memory 섹션 조회",
    activeIdx: ["header", "gate", "memory"],
    output: `[vg] 이 질문과 관련된 프로젝트 규칙·약속·사실입니다:
- rule: database 종류에는 dropdb를 실행하지 않는다. 대안: 스테이징 스냅샷을 사용하세요.
- invariant I1 (2026-12-15-billing): 결제 처리는 항상 멱등해야 함
- decision D1 (2026-12-15-billing): 결제 기록은 BillingDb만 사용
- fact: billing-service writes to billing-db. ("The billing service writes invoices to billing-db.", docs/ops.md)`
  },
  source: {
    label: "2. 소스 파일을 열 때 (Read / Edit)",
    context: 'QueryContext::FilePath { path: "src/billing.rs", is_write: false }',
    latency: "3.6 ms (route + 해당 파일 번들만 조회)",
    activeIdx: ["header", "route", "bundles"],
    output: `[vg] 이 파일과 관련된 프로젝트 사실입니다:
- fact: billing-service writes to billing-db. ("The billing service writes invoices to billing-db.", docs/ops.md)
[vg] src/billing.rs가 지켜야 할 승인된 스펙 항목입니다. 수정할 때 깨지지 않게 유지하세요:
- invariant I1 (2026-12-15-billing): 결제 처리는 항상 멱등해야 함
- decision D1 (2026-12-15-billing): 결제 기록은 BillingDb만 사용
- design relation M1 (2026-12-15-billing): billing-service uses ledger`
  },
  test: {
    label: "3. 테스트 파일을 열 때 (A 블록 check)",
    context: 'QueryContext::FilePath { path: "tests/billing.rs", is_write: true }',
    latency: "3.6 ms (route + 해당 테스트 번들만 조회)",
    activeIdx: ["header", "route", "bundles"],
    output: `[vg] tests/billing.rs가 검증해야 할 수용 기준입니다. vg verify가 인식하도록 테스트 이름을 맞춰 주세요:
- acceptance criterion A1 (2026-12-15-billing): 멱등성 테스트 통과
  covers: I1 결제 처리는 항상 멱등해야 함
  test names: i1_..., a1_...`
  },
  why: {
    label: "4. 이유를 캐물을 때 (vg why / vg_query)",
    context: 'QueryContext::FileLine { path: "src/billing.rs", line: 3, definitions: ["BillingDb"] }',
    latency: "읽기 전용 · 모델 호출 0회",
    activeIdx: ["header", "gate", "memory"],
    output: `Definition: BillingDb
Commit: fbde574 init

이 파일에 걸린 설계 약속
Invariants
- I1 (2026-12-15-billing): 결제 처리는 항상 멱등해야 함
  source: docs/ops.md
Decisions
- D1 (2026-12-15-billing): 결제 기록은 BillingDb만 사용
  source: docs/ops.md
Facts
- billing-service writes to billing-db. (docs/ops.md)`
  }
};

const GLOSSARY_ITEMS = [
  { term: "Entity (개체)", cat: "core", stage: "#stage-1", desc: "문서의 용어, 스펙의 개념, 실제 코드 파일·심볼(anchors), 한글·영문 별칭(aliases)을 하나로 묶는 중심 단위입니다.", meta: ".vg/ontology/entities.jsonl" },
  { term: "Kind (종류와 계층)", cat: "core", stage: "#stage-1", desc: "개체의 분류이며 상위-하위 계층을 가집니다. 예를 들어 production-database는 database의 하위 종류입니다.", meta: ".vg/ontology/frame.toml" },
  { term: "Frame & RelationSchema (틀)", cat: "core", stage: "#stage-1", desc: "어떤 종류 사이에 어떤 관계가 허용되는지, 어떤 방향은 금지(forbidden)인지 정의하는 아키텍처 규칙표입니다.", meta: ".vg/ontology/frame.toml" },
  { term: "merged_into (병합 리다이렉트)", cat: "core", stage: "#stage-1", desc: "두 개체를 하나로 합칠 때 옛 개체를 삭제하지 않고 새 개체를 가리키게 남겨 두어 과거 기록이 깨지지 않게 합니다.", meta: "entities.jsonl · redirects" },
  { term: "Fact / HeldFact (사실)", cat: "core", stage: "#stage-1", desc: "근거 문장(quote)을 가진 프로젝트 사실입니다. 명령을 막지는 않고 참고 정보만 제공하며, 틀에 어긋난 사실은 held/에 보류됩니다.", meta: "facts.jsonl · ontology/held/" },
  { term: "cache/graph.idx (압축 인덱스)", cat: "storage", stage: "#stage-1", desc: "미리 계산한 계층·규칙·파일 번들을 4개 구역(gate·route·bundles·memory)으로 나눈 바이너리 파일입니다. 지워도 자동 복구됩니다.", meta: "VGX2 80B header + postcard" },
  { term: "Solo / Team 모드", cat: "storage", stage: "#stage-1", desc: "처음 vg setup은 git status를 건드리지 않는 개인(Solo) 모드로 시작하고, 팀과 나눌 때 vg share로 공유(Team) 모드로 전환합니다.", meta: ".vg/.gitignore · vg share" },
  { term: "Rule (차단 규칙)", cat: "gate", stage: "#stage-2", desc: "도구 호출을 실제로 막을 수 있는 유일한 항목입니다. 단순 문자열뿐 아니라 개체 종류(ParamIsKind)·관계(ParamHasRelation)로도 차단합니다.", meta: ".vg/ontology/rules.jsonl" },
  { term: "tree-sitter-bash AST", cat: "gate", stage: "#stage-2", desc: "Bash 명령을 문자열 검색이 아닌 문법 구조로 읽어 따옴표 안 문구는 무시하고, sudo·파이프·bash -c 안의 실제 명령만 정확히 꺼냅니다.", meta: "vg-verify/src/bash_ast.rs" },
  { term: "allow_once / fix (오차단 복구)", cat: "gate", stage: "#stage-2", desc: "규칙이 잘못 막았을 때 사용자 확인 대화창을 거쳐 10분 내 1회만 통과시키거나(allow_once) 규칙에 예외를 추가(fix)하는 기능입니다.", meta: "vg_rule · sessions/allow-once.json" },
  { term: "Hook 4종 (Fail-Open)", cat: "gate", stage: "#stage-3", desc: "세션 시작, 질문 입력, 도구 실행 전, 답변 종료 시점에 자동으로 돕는 연결 고리입니다. 내부 오류가 나도 작업을 막지 않는 Fail-Open 원칙을 지킵니다.", meta: ".claude/settings.json" },
  { term: "MCP 도구 6종", cat: "gate", stage: "#stage-1", desc: "코딩 에이전트가 vg와 소통하는 도구 6개: vg_propose(제안), vg_state(직접 기록), vg_intent_put(스펙), vg_query(조회), vg_review(승인·정리), vg_rule(복구).", meta: ".mcp.json · vg mcp" },
  { term: "Intent (설계 스펙: D·I·A·M)", cat: "verify", stage: "#stage-4", desc: "승인된 설계 약속입니다. 결정(D), 불변식(I), 수용 기준(A), 모듈 관계(M)로 구성되며 bake 없이도 vg intent put으로 바로 적을 수 있습니다.", meta: ".vg/ontology/intent/<spec>.json" },
  { term: "Intent Link (스펙-파일 연결)", cat: "verify", stage: "#stage-3", desc: "승인된 스펙 항목(I·D·M)을 실제 구현 파일과 이어 주는 연결입니다. 파일 열기 훅과 vg why가 이 연결을 타고 약속을 보여줍니다.", meta: ".vg/cache/intent-links" },
  { term: "Trace Link (추적 연결)", cat: "verify", stage: "#stage-4", desc: "메인 브랜치 커밋에서 스펙 약속이 실제로 지켜진 파일·근거 줄·커밋을 묶어 둔 이력입니다. 나중에 약속이 사라지면 Drift로 알려줍니다.", meta: ".vg/ontology/trace/<spec>.jsonl · vg trace show" },
  { term: "New Link / Divergence (새 연결)", cat: "verify", stage: "#stage-4", desc: "작업 중 스펙(M)에 없던 두 개념 사이에 새로 생긴 코드 연결입니다. 내부 헬퍼는 접고, 금지 관계 위반은 실패 처리하며, 나머지는 한 문장으로 정리합니다.", meta: "vg new-links · cache/new-links.json" },
  { term: "SCIP (Tier 2 정밀 검증)", cat: "verify", stage: "#stage-4", desc: "프로젝트에 index.scip 파일이 있으면 vg verify가 자동으로 읽어 메서드 호출·타입 참조·인터페이스 구현까지 의미 수준으로 검증합니다.", meta: "vg verify --scip · index.scip" },
  { term: "AST Drift (약속 이탈 감지)", cat: "verify", stage: "#stage-4", desc: "Trace에 기록된 근거가 코드에서 정말 사라졌는지 문법 구조(AST)로 확인합니다. 단순 포맷팅이나 줄바꿈 정리에는 가짜 경고를 띄우지 않습니다.", meta: "vg verify · vg doctor" }
];

function createEl(tag, attrs, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs || {})) {
    if (key === "class") el.className = value;
    else if (key === "on") {
      for (const [ev, fn] of Object.entries(value)) el.addEventListener(ev, fn);
    } else if (value !== null && value !== false) {
      el.setAttribute(key, String(value));
    }
  }
  for (const child of children.flat()) {
    if (child !== null && child !== false && child !== undefined) el.append(child);
  }
  return el;
}

function renderIndexBar(containerId, activeKeys) {
  const box = document.getElementById(containerId);
  if (!box) return;
  const segments = [
    { key: "header", name: "Header", sub: "80B 헤더" },
    { key: "gate", name: "gate", sub: "규칙·계층 (2.8ms)" },
    { key: "route", name: "route", sub: "파일 경로 색인" },
    { key: "bundles", name: "bundles", sub: "파일·테스트 번들" },
    { key: "memory", name: "memory", sub: "전체 사실·Vault" }
  ];
  box.replaceChildren(
    ...segments.map((seg) => {
      const isOn = activeKeys.includes(seg.key);
      return createEl(
        "div",
        { class: `idx-seg ${isOn ? "active" : "muted"}` },
        createEl("strong", {}, seg.name),
        createEl("span", {}, seg.sub)
      );
    })
  );
}

function initJourney() {
  const board = document.getElementById("journey-board");
  const detail = document.getElementById("journey-detail");
  if (!board || !detail) return;
  let activeId = JOURNEY_STEPS[0].id;

  function selectStep(id) {
    activeId = id;
    render();
  }

  function render() {
    const cells = [createEl("div", { class: "journey-lane-head" }, "개발 단계")];
    for (const item of JOURNEY_STEPS) {
      cells.push(
        createEl(
          "button",
          {
            type: "button",
            class: `journey-col-head${item.id === activeId ? " active" : ""}`,
            on: { click: () => selectStep(item.id) }
          },
          createEl("span", { class: "j-step" }, item.step),
          createEl("strong", {}, item.title)
        )
      );
    }

    const lanes = [
      { label: "👤 개발자 (나)", titleKey: "humanTitle", descKey: "humanDesc", extra: "" },
      { label: "🤖 코딩 에이전트", titleKey: "agentTitle", descKey: "agentDesc", extra: "" },
      { label: "🛡️ vg 엔진", titleKey: "vgTitle", descKey: "vgDesc", extra: " vg-cell" }
    ];

    for (const lane of lanes) {
      cells.push(createEl("div", { class: "journey-lane-head" }, lane.label));
      for (const item of JOURNEY_STEPS) {
        const isOn = item.id === activeId;
        cells.push(
          createEl(
            "div",
            {
              class: `journey-cell${lane.extra}${isOn ? " active" : " dim"}`,
              on: { click: () => selectStep(item.id) }
            },
            createEl("strong", {}, item[lane.titleKey]),
            item[lane.descKey]
          )
        );
      }
    }

    board.replaceChildren(...cells);

    const current = JOURNEY_STEPS.find((item) => item.id === activeId) || JOURNEY_STEPS[0];
    detail.replaceChildren(
      createEl(
        "div",
        { class: "journey-detail-card" },
        createEl(
          "h4",
          {},
          createEl("span", {}, `${current.title} — 내 화면에서 체감되는 변화`),
          createEl("span", { class: "chip accent" }, current.step)
        ),
        createEl("ul", {}, ...current.visible.map((line) => createEl("li", {}, line)))
      ),
      createEl(
        "div",
        { class: "journey-detail-card" },
        createEl(
          "h4",
          {},
          createEl("span", {}, "그 순간 vg 내부에서 돌아가는 일"),
          createEl("span", { class: "chip ok" }, "자동 · 결정론적")
        ),
        createEl("ul", {}, ...current.internal.map((line) => createEl("li", {}, line))),
        createEl("a", { class: "journey-jump", href: current.jumpHref }, current.jumpLabel)
      )
    );
  }

  render();
}

function initStage1() {
  const tabs = document.getElementById("s1-tabs");
  const track = document.getElementById("s1-track");
  const title = document.getElementById("s1-payload-title");
  const code = document.getElementById("s1-payload");
  let current = "state";

  function render() {
    const mode = STAGE1_MODES[current];
    tabs.replaceChildren(
      ...Object.entries(STAGE1_MODES).map(([key, item]) =>
        createEl(
          "button",
          {
            class: `tab-btn${key === current ? " active" : ""}`,
            on: {
              click: () => {
                current = key;
                render();
              }
            }
          },
          item.label
        )
      )
    );
    track.replaceChildren(
      ...mode.steps.map((step) =>
        createEl(
          "div",
          { class: `pipe-node ${step.state}` },
          createEl("div", { class: "pipe-tag" }, step.tag),
          createEl("h4", {}, step.title),
          createEl("p", {}, step.desc)
        )
      )
    );
    title.textContent = mode.payloadTitle;
    code.textContent = mode.payload;
    renderIndexBar("s1-idx", mode.activeIdx);
  }

  render();
}

function parseSimulatedCommand(raw) {
  const trimmed = raw.trim();
  const quotedOnly =
    /^(echo|printf|grep|rg|git\s+commit)\b/i.test(trimmed) &&
    !/[;&|]\s*dropdb\b/i.test(trimmed.replace(/"[^"]*"|'[^']*'/g, ""));
  if (quotedOnly) {
    return {
      extracted: trimmed.split(/\s+/)[0],
      arg: null,
      note: "따옴표 안에 적힌 글자는 실제 실행 명령이 아니므로 문법 분석기(AST)가 그대로 통과시킵니다."
    };
  }
  const nested = trimmed.match(/(?:bash|sh)\s+-c\s+['"]([^'"]+)['"]/i);
  const effective = nested ? nested[1] : trimmed;
  const unwrapped = effective.replace(/^(?:(?:sudo|env|command|exec|nohup|time)\s+|[A-Z_][A-Z0-9_]*=\S+\s+)+/i, "");
  const dropMatch = unwrapped.match(/\bdropdb\s+([^\s;&|'"]+)/i);
  if (dropMatch) {
    return {
      extracted: `dropdb ${dropMatch[1]}`,
      arg: dropMatch[1],
      note: nested
        ? "sudo·env 같은 앞단 명령을 벗겨낸 뒤 bash -c 안에 숨은 실제 명령까지 찾아냈습니다."
        : "실행되는 명령어 자리에서 dropdb와 대상 DB 이름(db)을 정확히 뽑아냈습니다."
    };
  }
  return {
    extracted: unwrapped.split(/\s+/)[0] || "(빈 명령)",
    arg: null,
    note: "등록된 차단 규칙(dropdb)에 걸리는 명령이 없습니다."
  };
}

function initStage2() {
  const presetsBox = document.getElementById("s2-presets");
  const input = document.getElementById("s2-input");
  const allowOnceToggle = document.getElementById("s2-allow-once");
  const astBox = document.getElementById("s2-ast");
  const chainBox = document.getElementById("s2-chain");
  const verdictBox = document.getElementById("s2-verdict");

  const ENTITY_ALIASES = new Set(["billing-db", "billing_db", "src/billing.rs#billingdb"]);

  function evaluate() {
    const parsed = parseSimulatedCommand(input.value);
    const folded = (parsed.arg || "").toLowerCase();
    const isBillingDb = ENTITY_ALIASES.has(folded);
    const isBlocked = isBillingDb && !allowOnceToggle.checked;

    astBox.replaceChildren(
      createEl(
        "div",
        { class: "chain-chips" },
        createEl("span", { class: "chip accent" }, `찾아낸 명령: ${parsed.extracted}`),
        parsed.arg ? createEl("span", { class: "chip purple" }, `대상 파라미터 db = ${parsed.arg}`) : null
      ),
      createEl("p", { style: "margin:6px 0 0;font-size:0.83rem;color:var(--text-muted)" }, parsed.note)
    );

    if (isBillingDb) {
      chainBox.replaceChildren(
        createEl(
          "div",
          { class: "chain-chips" },
          createEl("span", { class: "chip" }, parsed.arg),
          createEl("span", {}, "→"),
          createEl("span", { class: "chip accent" }, "개체 billing-db"),
          createEl("span", {}, "→"),
          createEl("span", { class: "chip purple" }, "production-database"),
          createEl("span", {}, "→"),
          createEl("span", { class: "chip bad" }, "database (차단 대상 종류)")
        )
      );
    } else if (parsed.arg) {
      chainBox.replaceChildren(
        createEl(
          "div",
          { class: "chain-chips" },
          createEl("span", { class: "chip" }, parsed.arg),
          createEl("span", {}, "→"),
          createEl("span", { class: "chip ok" }, "database 종류로 등록된 개체가 아님")
        )
      );
    } else {
      chainBox.replaceChildren(
        createEl(
          "div",
          { class: "chain-chips" },
          createEl("span", { class: "chip ok" }, "규칙 검사 대상이 없어 바로 통과")
        )
      );
    }

    verdictBox.className = `verdict-card ${isBlocked ? "deny" : "allow"}`;
    verdictBox.replaceChildren(
      createEl(
        "div",
        { class: "verdict-head" },
        createEl("span", { class: `verdict-badge ${isBlocked ? "deny" : "allow"}` }, isBlocked ? "DENY (실행 직전 차단)" : "ALLOW (정상 통과)"),
        createEl("span", { class: "chip" }, "실측 중앙값 2.8 ms · 모델 호출 0회")
      ),
      createEl(
        "p",
        { style: "margin:0;font-size:0.86rem" },
        isBlocked
          ? "규칙 위반: database 종류에는 dropdb를 실행하지 않는다. 대안: 스테이징 스냅샷이나 DBA 마이그레이션 티켓을 사용하세요. (오차단이라면 \"이번만 허용\" 또는 \"예외 추가\"로 바로 복구)"
          : isBillingDb && allowOnceToggle.checked
            ? "1회 허용 토큰(allow-once)을 사용해 이번 한 번만 통과시켰습니다. 다음에 같은 명령을 다시 실행하면 원래대로 차단됩니다."
            : "어긴 규칙이 없으므로 화면에 불필요한 메시지를 띄우지 않고 조용히 통과합니다."
      )
    );
    renderIndexBar("s2-idx", ["header", "gate"]);
  }

  presetsBox.replaceChildren(
    ...STAGE2_PRESETS.map((preset) =>
      createEl(
        "button",
        {
          class: "tab-btn",
          on: {
            click: () => {
              input.value = preset.cmd;
              evaluate();
            }
          }
        },
        preset.label
      )
    )
  );

  input.value = STAGE2_PRESETS[0].cmd;
  input.addEventListener("input", evaluate);
  allowOnceToggle.addEventListener("change", evaluate);
  evaluate();
}

function initStage3() {
  const tabs = document.getElementById("s3-tabs");
  const ctxEl = document.getElementById("s3-context");
  const latEl = document.getElementById("s3-latency");
  const outEl = document.getElementById("s3-output");
  let current = "source";

  function render() {
    const item = STAGE3_ROUTES[current];
    tabs.replaceChildren(
      ...Object.entries(STAGE3_ROUTES).map(([key, route]) =>
        createEl(
          "button",
          {
            class: `tab-btn${key === current ? " active" : ""}`,
            on: {
              click: () => {
                current = key;
                render();
              }
            }
          },
          route.label
        )
      )
    );
    ctxEl.textContent = item.context;
    latEl.textContent = item.latency;
    outEl.textContent = item.output;
    renderIndexBar("s3-idx", item.activeIdx);
  }

  render();
}

function initStage4() {
  const scipToggle = document.getElementById("s4-scip");
  const junitSelect = document.getElementById("s4-junit");
  const tbody = document.getElementById("s4-tbody");
  const summary = document.getElementById("s4-summary");

  function render() {
    const hasScip = scipToggle.checked;
    const junit = junitSelect.value;

    const rows = [
      {
        item: "M1: billing-service → ledger (중간 re-export 경유)",
        check: "기본 내장 ast-grep이 다단계 re-export까지 추적",
        status: "Convergence (지켜짐)",
        tone: "ok",
        evidence: "src/billing.rs → pub use via src/lib.rs"
      },
      {
        item: "M2: store.read_intent_layer() 메서드 호출",
        check: hasScip ? "Tier 2 index.scip로 메서드 호출까지 자동 검증" : "기본 Tier 1은 직접 import 위주로 분석",
        status: hasScip ? "Convergence (지켜짐)" : "Unchecked (미확인)",
        tone: hasScip ? "ok" : "warn",
        evidence: hasScip ? "SCIP 참조 위치 일치" : "index.scip 없음 (안전하게 Tier 1 유지)"
      },
      {
        item: "I1: i1_charge_is_idempotent()",
        check: junit === "none" ? "테스트 이름만 확인" : `JUnit 테스트 보고서 대조 (${junit})`,
        status: junit === "fail" ? "Invariant violation (실패)" : "Convergence (지켜짐)",
        tone: junit === "fail" ? "bad" : "ok",
        evidence:
          junit === "pass"
            ? "tests/billing.rs (보고서 통과)"
            : junit === "fail"
              ? "tests/billing.rs (테스트 실패 → CI 중단)"
              : "tests/billing.rs (이름만 확인; --test-report 없음)"
      },
      {
        item: "금지된 계층 연결: verify-crate → build-crate",
        check: "frame.toml에 금지(forbidden)로 선언된 의존 방향",
        status: "Forbidden link (즉시 실패)",
        tone: "bad",
        evidence: "구현 세부로 숨길 수 없음 · CI exit 1"
      },
      {
        item: "Trace: 줄바꿈·포맷팅 리팩터링",
        check: "AST(문법 구조) 기준으로 약속 유지 여부 판정",
        status: "Alive (가짜 경고 0건)",
        tone: "ok",
        evidence: "줄 모양이 바뀌어도 심볼·임포트가 살아 있으면 정상 유지"
      }
    ];

    tbody.replaceChildren(
      ...rows.map((row) =>
        createEl(
          "tr",
          {},
          createEl("td", {}, createEl("strong", {}, row.item)),
          createEl("td", {}, row.check),
          createEl("td", {}, createEl("span", { class: `chip ${row.tone}` }, row.status)),
          createEl("td", {}, createEl("code", {}, row.evidence))
        )
      )
    );

    const fails = rows.filter((row) => row.tone === "bad").length;
    const unchecked = rows.filter((row) => row.tone === "warn").length;
    summary.textContent = `결과 요약: 실패 ${fails}건 · 미확인 ${unchecked}건 · ${hasScip ? "Tier 2 SCIP 켜짐" : "Tier 1 기본 모드"}`;
  }

  scipToggle.addEventListener("change", render);
  junitSelect.addEventListener("change", render);
  render();
}

function initGlossary() {
  const search = document.getElementById("glossary-search");
  const filterTabs = document.getElementById("glossary-tabs");
  const grid = document.getElementById("glossary-grid");
  const categories = [
    ["all", "전체"],
    ["core", "지식 · 온톨로지"],
    ["storage", "저장 · 인덱스"],
    ["gate", "실시간 차단 · 훅"],
    ["verify", "검증 · 연결 · 추적"]
  ];
  let activeCat = "all";

  function render() {
    const q = search.value.trim().toLowerCase();
    filterTabs.replaceChildren(
      ...categories.map(([key, label]) =>
        createEl(
          "button",
          {
            class: `tab-btn${key === activeCat ? " active" : ""}`,
            on: {
              click: () => {
                activeCat = key;
                render();
              }
            }
          },
          label
        )
      )
    );

    const matched = GLOSSARY_ITEMS.filter((item) => {
      if (activeCat !== "all" && item.cat !== activeCat) return false;
      if (!q) return true;
      return (
        item.term.toLowerCase().includes(q) ||
        item.desc.toLowerCase().includes(q) ||
        item.meta.toLowerCase().includes(q)
      );
    });

    grid.replaceChildren(
      ...matched.map((item) =>
        createEl(
          "article",
          { class: "glossary-card" },
          createEl(
            "div",
            { class: "glossary-top" },
            createEl("span", { class: "glossary-term" }, item.term),
            createEl("a", { class: "chip accent", href: item.stage, style: "text-decoration:none" }, item.stage.replace("#stage-", "") + "단계")
          ),
          createEl("p", { class: "glossary-desc" }, item.desc),
          createEl("div", { class: "glossary-meta" }, item.meta)
        )
      )
    );
  }

  search.addEventListener("input", render);
  render();
}

function initThemeAndNav() {
  const btn = document.getElementById("theme-toggle");
  const saved = localStorage.getItem("vg-guide-theme");
  const initial = saved || (window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");

  function applyTheme(theme) {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("vg-guide-theme", theme);
    btn.textContent = theme === "light" ? "다크 모드" : "라이트 모드";
  }

  btn.addEventListener("click", () => {
    applyTheme(document.documentElement.dataset.theme === "light" ? "dark" : "light");
  });
  applyTheme(initial);

  const navLinks = [...document.querySelectorAll(".nav-links a")];
  const sections = navLinks.map((a) => document.querySelector(a.getAttribute("href"))).filter(Boolean);

  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        navLinks.forEach((link) => {
          link.classList.toggle("active", link.getAttribute("href") === `#${entry.target.id}`);
        });
      }
    },
    { rootMargin: "-25% 0px -65% 0px" }
  );

  sections.forEach((sec) => observer.observe(sec));
}

document.addEventListener("DOMContentLoaded", () => {
  initThemeAndNav();
  initJourney();
  initStage1();
  initStage2();
  initStage3();
  initStage4();
  initGlossary();
});
