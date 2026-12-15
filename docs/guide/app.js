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
    jumpLabel: "1단계에서 자세히 보기 →",
    artifactFlow: {
      inputTitle: "MCP / CLI 입력",
      inputDesc: "vg_state · vg_propose · vg_intent_put JSON",
      engineTitle: "vg-build → vg-reason",
      engineDesc: "인용·스키마·예시 자가 테스트 후 계층 사전 계산",
      outputs: [
        {
          kind: "git",
          badge: "Git 커밋 (팀 공유)",
          path: ".vg/ontology/frame.toml",
          summary: "종류 계층(parent)과 허용/금지 관계 스키마",
          snippet: `[[kinds]]
id = "production-database"
label = "Production Database"
parent = "database"

[[relations]]
predicate = "depends on"
from = "verify-crate"
to = "build-crate"
forbidden = true`
        },
        {
          kind: "git",
          badge: "Git 커밋 (팀 공유)",
          path: ".vg/ontology/entities.jsonl · rules.jsonl · intent/*.json",
          summary: "확정된 개체·차단 규칙·승인 스펙 원본 (줄 단위 병합)",
          snippet: `{"id":"billing-db","label":"billing-db","aliases":["billing_db"],"kinds":["production-database"],"anchors":["src/billing.rs#BillingDb"],"merged_into":null}`
        },
        {
          kind: "cache",
          badge: "개인 대기열 (미커밋)",
          path: ".vg/ontology/proposed/<id>.json",
          summary: "에이전트 제안 보관 (승인 시 judgments.jsonl 기록)",
          snippet: `{ "id": "never-dropdb", "item": { "type": "rule", "status": "waiting_human_approval" } }`
        },
        {
          kind: "cache",
          badge: "로컬 캐시 (자동 컴파일)",
          path: ".vg/cache/graph.idx",
          summary: "VGX2 80B 헤더 + gate/route/bundles/memory 4구역 바이너리",
          snippet: `[Header: 80B LE "VGX2" + fingerprint + 4 offsets]
 ├─ gate    : CompactGate (PreToolUse 2.8ms 전용)
 ├─ route   : 파일 경로 → 번들 오프셋 색인
 ├─ bundles : 파일·테스트별 Entity/Intent/Acceptance 묶음
 └─ memory  : 전체 사실·충돌·Vault 페이지`
        }
      ]
    }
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
    jumpLabel: "2·3단계 시뮬레이터 체험하기 →",
    artifactFlow: {
      inputTitle: "에이전트 훅 이벤트",
      inputDesc: "UserPromptSubmit · PreToolUse (Bash / Read / Edit)",
      engineTitle: "vg-verify (Gate & BundleReader)",
      engineDesc: "gate/bundles 구역만 seek 읽기 + tree-sitter-bash AST 판정",
      outputs: [
        {
          kind: "cache",
          badge: "개인 세션 로그",
          path: ".vg/sessions/<session_id>.jsonl",
          summary: "사용자 발화 기록 (30일 보관 · vg_state 원문 검증 근거)",
          snippet: `{"at":1765764000,"session_id":"s-01","prompt":"팀 규칙: database 종류에는 dropdb 금지"}`
        },
        {
          kind: "cache",
          badge: "개인 감사 로그",
          path: ".vg/ontology/log/verdicts.jsonl",
          summary: "모든 도구 호출의 Allow/Deny 판정 기록 (4MB 자동 회전)",
          snippet: `{"at":1765764012,"tool":"Bash","verdict":"deny","rule":"never-dropdb","input":"dropdb billing-db"}`
        },
        {
          kind: "cache",
          badge: "1회 허용 토큰",
          path: ".vg/sessions/allow-once.json",
          summary: "사용자 확인 대화창 승인 시 10분 유효 · 1회 사용 후 즉시 소멸",
          snippet: `[{"tool":"Bash","text":"dropdb billing-db","at":1765764050}]`
        },
        {
          kind: "runtime",
          badge: "런타임 출력 (에이전트 전달)",
          path: "stdout JSON (PreToolUse 응답)",
          summary: "차단 시 permissionDecision: deny / 파일 열기 시 additionalContext",
          snippet: `{
  "hookSpecificOutput": {
    "hookEventName": "PreToolUse",
    "permissionDecision": "deny",
    "permissionDecisionReason": "Rule: database 종류에는 dropdb 금지 ... Instead: 스테이징 스냅샷 사용"
  }
}`
        }
      ]
    }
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
    jumpLabel: "3단계 테스트 파일 훅 미리보기 →",
    artifactFlow: {
      inputTitle: "테스트 파일 열기 / 수정",
      inputDesc: "PreToolUse Read / Edit (tests/billing.rs)",
      engineTitle: "vg-verify (BundleReader)",
      engineDesc: "route 색인에서 A 블록 check 경로 매칭 → 해당 번들만 3.6ms 로드",
      outputs: [
        {
          kind: "cache",
          badge: "읽기 대상 (초고속)",
          path: ".vg/cache/graph.idx [route + bundles]",
          summary: "memory 구역은 읽지 않고 FileIntentBundle.acceptance만 추출",
          snippet: `FileIntentBundle {
  path: "tests/billing.rs",
  acceptance: [{ block: "A1", covers: ["I1"], prefixes: ["i1_", "a1_"] }]
}`
        },
        {
          kind: "cache",
          badge: "중복·재강조 마커",
          path: ".vg/sessions/<session_id> (accept / edit 마커)",
          summary: "이미 안내한 항목은 숨기고, 첫 Edit 시에만 수용 기준 1회 재전달",
          snippet: `accept-8a1f3c  # Read 시 1회 안내 완료
edit-4b92e0    # 첫 Edit 시 불변식·수용 기준 1회 재강조`
        },
        {
          kind: "runtime",
          badge: "런타임 출력 (에이전트 전달)",
          path: "stdout JSON (additionalContext)",
          summary: "증명해야 할 불변식(I1)과 vg verify 인식용 이름 접두사 주입",
          snippet: `[vg] Acceptance criteria checked by tests/billing.rs:
- acceptance criterion A1 (2026-12-15-billing): 멱등성 테스트 통과
  covers: I1 결제 처리는 항상 멱등해야 함
  test names: i1_..., a1_...`
        }
      ]
    }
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
    jumpLabel: "4단계 검증 시뮬레이터 보기 →",
    artifactFlow: {
      inputTitle: "vg verify & Stop 훅",
      inputDesc: "코드 + --test-report(JUnit) + 선택적 index.scip",
      engineTitle: "vg-verify (ast-grep + SCIP)",
      engineDesc: "re-export·불변식·금지 경계·새 연결 3중 소음 필터 계산",
      outputs: [
        {
          kind: "cache",
          badge: "검증 통과 증표",
          path: ".vg/cache/verified-commit",
          summary: "실패 0건 & 미커밋 코드 변경 없음일 때만 HEAD 해시 기록",
          snippet: `6674ea1a63f0...  # 이 커밋에서 Stop 훅이 새 연결 정리 질문을 허용`
        },
        {
          kind: "cache",
          badge: "새 연결 캐시",
          path: ".vg/cache/new-links.json",
          summary: "번호 매긴 새 연결 목록과 지문(fingerprint) 보관",
          snippet: `{"shown":["billing-service -> audit-log"],"internal":2,"fingerprint":"..."}`
        },
        {
          kind: "git",
          badge: "Git 커밋 (팀 공유)",
          path: ".vg/ontology/judgments.jsonl",
          summary: "사람이 한 문장으로 정한 new_link_detail / new_link_to_spec 기록",
          snippet: `{"action":"new_link_detail","target":"billing-service -> helper","by":"conversation","words":"2번은 구현 세부"}`
        },
        {
          kind: "runtime",
          badge: "CI 리포트 & 스펙 초안",
          path: "vg verify stdout · vg new-links draft",
          summary: "Convergence/Absence/Forbidden link 표 + bake용 M 블록 JSON 초안",
          snippet: `Convergence  2026-12-15-billing:I1  tests/billing.rs  fn i1_charge_is_idempotent() (보고서 통과)
Intent layer: 0 failed, 0 unchecked`
        }
      ]
    }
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
    jumpLabel: "관련 용어 한눈에 찾기 →",
    artifactFlow: {
      inputTitle: "SessionStart · vg why · vg view",
      inputDesc: "메인 브랜치 새 커밋 감지 · 브라우저 열람/수정",
      engineTitle: "vg trace record & viewer",
      engineDesc: "백그라운드 커밋 추적 · AST Drift 판정 · 30건 되돌리기 스냅샷",
      outputs: [
        {
          kind: "cache",
          badge: "로컬 추적 이력 (Git 재구축)",
          path: ".vg/ontology/trace/<spec-id>.jsonl",
          summary: "커밋마다 스펙 약속이 지켜진 파일·근거 줄·커밋 해시(TraceLink)",
          snippet: `{"item":"2026-12-15-billing:I1","place":"src/billing.rs#charge","file":"src/billing.rs","evidence_line":"pub fn charge(ledger: &Ledger) {","commit":"fbde574..."}`
        },
        {
          kind: "cache",
          badge: "추적 상태 캐시",
          path: ".vg/cache/trace-tip · trace-status · intent-links",
          summary: "마지막 기록 커밋, 백그라운드 진행 상태, Git 기반 스펙-파일 연결",
          snippet: `trace record: done, last commit 245ff0e7..., 15 commits recorded`
        },
        {
          kind: "cache",
          badge: "브라우저 뷰어 & 되돌리기",
          path: ".vg/cache/graph.html · .vg/cache/review.json",
          summary: "vg view 정적 HTML 파일 및 vg review open 최근 30건 수정 스냅샷",
          snippet: `graph.html  # 오프라인 단일 HTML 그래프 뷰어 (개체·앵커·스키마·새 연결)
review.json # 최근 30건 수정 전 스냅샷 (언제든 × 버튼으로 되돌리기)`
        }
      ]
    }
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
  { term: "Kind (타입과 계층)", cat: "core", stage: "#stage-1", desc: "개체의 타입 분류이며 상위-하위 계층(parent)을 가집니다. 예를 들어 production-database는 database의 하위 타입입니다.", meta: ".vg/ontology/frame.toml" },
  { term: "Frame & RelationSchema (스키마 · 관계 규칙)", cat: "core", stage: "#stage-1", desc: "어떤 타입 사이에 어떤 관계가 허용되는지, 어떤 방향은 금지(forbidden)인지 정의하는 아키텍처 스키마 규칙표입니다.", meta: ".vg/ontology/frame.toml" },
  { term: "merged_into (병합 리다이렉트)", cat: "core", stage: "#stage-1", desc: "두 개체를 하나로 합칠 때 옛 개체를 삭제하지 않고 새 개체를 가리키게 남겨 두어 과거 기록이 깨지지 않게 합니다.", meta: "entities.jsonl · redirects" },
  { term: "Fact / HeldFact (사실 · 보류)", cat: "core", stage: "#stage-1", desc: "근거 문장(quote)을 가진 프로젝트 사실입니다. 명령을 막지는 않고 참고 정보만 제공하며, 스키마에 어긋난 사실은 held/에 보류됩니다.", meta: "facts.jsonl · ontology/held/" },
  { term: "cache/graph.idx (압축 인덱스)", cat: "storage", stage: "#stage-1", desc: "미리 계산한 계층·규칙·파일 번들을 4개 구역(gate·route·bundles·memory)으로 나눈 바이너리 파일입니다. 지워도 자동 복구됩니다.", meta: "VGX2 80B header + postcard" },
  { term: "Solo / Team 모드", cat: "storage", stage: "#stage-1", desc: "처음 vg setup은 git status를 건드리지 않는 개인(Solo) 모드로 시작하고, 팀과 나눌 때 vg share로 공유(Team) 모드로 전환합니다.", meta: ".vg/.gitignore · vg share" },
  { term: "Rule (차단 규칙)", cat: "gate", stage: "#stage-2", desc: "도구 호출을 실제로 막을 수 있는 유일한 항목입니다. 단순 문자열뿐 아니라 개체 종류(ParamIsKind)·관계(ParamHasRelation)로도 차단합니다.", meta: ".vg/ontology/rules.jsonl" },
  { term: "tree-sitter-bash AST", cat: "gate", stage: "#stage-2", desc: "Bash 명령을 문자열 검색이 아닌 문법 구조로 읽어 따옴표 안 문구는 무시하고, sudo·파이프·bash -c 안의 실제 명령만 정확히 꺼냅니다.", meta: "vg-verify/src/bash_ast.rs" },
  { term: "allow_once / fix (오차단 복구)", cat: "gate", stage: "#stage-2", desc: "규칙이 잘못 막았을 때 사용자 확인 대화창을 거쳐 10분 내 1회만 통과시키거나(allow_once) 규칙에 예외를 추가(fix)하는 기능입니다.", meta: "vg_rule · sessions/allow-once.json" },
  { term: "Hook 4종 (Fail-Open)", cat: "gate", stage: "#stage-3", desc: "세션 시작, 질문 입력, 도구 실행 전, 답변 종료 시점에 자동으로 돕는 연결 고리입니다. Stop 훅은 기본 digest 모드로 턴을 끊지 않고 1줄 요약만 띄우며, 내부 오류가 나도 Fail-Open 원칙을 지킵니다.", meta: ".claude/settings.json · config.toml" },
  { term: "MCP 도구 6종", cat: "gate", stage: "#stage-1", desc: "코딩 에이전트가 vg와 소통하는 도구 6개: vg_propose(제안), vg_state(직접 기록), vg_intent_put(스펙), vg_query(조회), vg_review(승인·정리), vg_rule(복구).", meta: ".mcp.json · vg mcp" },
  { term: "Intent (설계 스펙: D·I·A·M)", cat: "verify", stage: "#stage-4", desc: "승인된 설계 약속입니다. 결정(D), 불변식(I), 수용 기준(A), 모듈 관계(M)로 구성되며 bake 없이도 vg intent put으로 바로 적을 수 있습니다.", meta: ".vg/ontology/intent/<spec>.json" },
  { term: "Intent Link (스펙-파일 연결)", cat: "verify", stage: "#stage-3", desc: "승인된 스펙 항목(I·D·M)을 실제 구현 파일과 이어 주는 연결입니다. 파일 열기 훅과 vg why가 이 연결을 타고 약속을 보여줍니다.", meta: ".vg/cache/intent-links" },
  { term: "Trace Link (추적 연결)", cat: "verify", stage: "#stage-4", desc: "메인 브랜치 커밋에서 스펙 약속이 실제로 지켜진 파일·근거 줄·커밋을 묶어 둔 이력입니다. 나중에 약속이 사라지면 Drift로 알려줍니다.", meta: ".vg/ontology/trace/<spec>.jsonl · vg trace show" },
  { term: "New Link / Divergence (새 연결)", cat: "verify", stage: "#stage-4", desc: "작업 중 스펙(M)에 없던 두 개념 사이에 새로 생긴 코드 연결입니다. 내부 헬퍼와 utility/shared 저우선순위 대상은 기본 자동 접고, 금지 관계 위반은 실패 처리하며, 나머지는 뷰어 그룹 일괄 버튼이나 한 문장으로 정리합니다.", meta: "vg new-links · vg review open · config.toml" },
  { term: "SCIP (Tier 2 정밀 검증)", cat: "verify", stage: "#stage-4", desc: "프로젝트에 index.scip 파일이 있으면 vg verify가 자동으로 읽어 메서드 호출·타입 참조·인터페이스 구현까지 의미 수준으로 검증합니다.", meta: "vg verify --scip · index.scip" },
  { term: "AST Drift (약속 이탈 감지)", cat: "verify", stage: "#stage-4", desc: "Trace에 기록된 근거가 코드에서 정말 사라졌는지 문법 구조(AST)로 확인합니다. 단순 포맷팅이나 줄바꿈 정리에는 가짜 경고를 띄우지 않습니다.", meta: "vg verify · vg doctor" },
  { term: "위험도 기반 자동 반영 ([review])", cat: "gate", stage: "#stage-1", desc: "config.toml에서 auto_publish_grounded_entities / auto_publish_fitting_facts를 켜면 원문 인용과 스키마에 정확히 맞는 개체·사실만 미확인(confirmed=false)으로 즉시 반영해 사후 검수할 수 있습니다. 차단 규칙(Rule)·금지 관계·타입 변경·병합은 어떤 설정에서도 반드시 사람 승인을 거칩니다.", meta: ".vg/config.toml · vg diff · vg review open" },
  { term: "pre-push 자동 검증 (--git-hooks)", cat: "verify", stage: "#stage-4", desc: "vg setup --git-hooks를 실행하면 기존 훅을 보존한 채 .git/hooks/pre-push에 vg verify 블록을 추가해, 원격 푸시 전에 스펙·금지 관계 위반을 자동으로 막아 줍니다(1회 우회: git push --no-verify).", meta: "vg setup --git-hooks · .git/hooks/pre-push" }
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

const SVG_NS = "http://www.w3.org/2000/svg";

function createSvg(tag, attrs, ...children) {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [key, value] of Object.entries(attrs || {})) {
    if (key === "on") {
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

function truncateText(text, max) {
  return text.length > max ? `${text.slice(0, max - 1)}…` : text;
}

function pickEdgeLabel(kind, path) {
  if (kind === "runtime") return "stdout";
  if (path.includes("graph.idx")) return path.includes("[") ? "seek read" : "compile";
  if (path.includes("log/") || path.includes("judgments") || path.includes("sessions/")) return "append";
  if (kind === "git") return "write";
  return "cache";
}

function buildArtifactDiagramSvg(flow, activeIndex, onSelect) {
  const count = flow.outputs.length;
  const nodeH = 58;
  const gap = 14;
  const topPad = 46;
  const bottomPad = 24;
  const totalH = Math.max(250, topPad + count * nodeH + (count - 1) * gap + bottomPad);
  const midY = topPad + (count * nodeH + (count - 1) * gap) / 2;

  const defs = createSvg(
    "defs",
    {},
    createSvg(
      "marker",
      { id: "arr-muted", viewBox: "0 0 10 10", refX: 8.5, refY: 5, markerWidth: 6.5, markerHeight: 6.5, orient: "auto-start-reverse" },
      createSvg("path", { d: "M 0 1 L 10 5 L 0 9 z", fill: "var(--border-strong)" })
    ),
    createSvg(
      "marker",
      { id: "arr-active", viewBox: "0 0 10 10", refX: 8.5, refY: 5, markerWidth: 7, markerHeight: 7, orient: "auto-start-reverse" },
      createSvg("path", { d: "M 0 1 L 10 5 L 0 9 z", fill: "var(--accent)" })
    )
  );

  const zones = [
    createSvg("rect", { class: "svg-zone", x: 14, y: 12, width: 202, height: totalH - 24, rx: 12 }),
    createSvg("text", { class: "svg-zone-label", x: 26, y: 31 }, "1. TRIGGER / INPUT"),
    createSvg("rect", { class: "svg-zone", x: 266, y: 12, width: 222, height: totalH - 24, rx: 12 }),
    createSvg("text", { class: "svg-zone-label", x: 278, y: 31 }, "2. vg ENGINE"),
    createSvg("rect", { class: "svg-zone", x: 562, y: 12, width: 404, height: totalH - 24, rx: 12 }),
    createSvg("text", { class: "svg-zone-label", x: 574, y: 31 }, "3. GENERATED ARTIFACTS (클릭해 미리보기)")
  ];

  const inY = midY - 40;
  const inputBox = createSvg(
    "g",
    {},
    createSvg("rect", { class: "svg-box", x: 26, y: inY, width: 178, height: 80, rx: 10 }),
    createSvg("text", { class: "svg-title", x: 38, y: inY + 28 }, truncateText(flow.inputTitle, 20)),
    createSvg("text", { class: "svg-sub", x: 38, y: inY + 49 }, truncateText(flow.inputDesc, 26)),
    createSvg("text", { class: "svg-sub", x: 38, y: inY + 66 }, "이벤트 · 요청 전달")
  );

  const engY = midY - 46;
  const engineBox = createSvg(
    "g",
    {},
    createSvg("rect", { class: "svg-box-engine", x: 278, y: engY, width: 198, height: 92, rx: 10 }),
    createSvg("text", { class: "svg-title", x: 292, y: engY + 29 }, truncateText(flow.engineTitle, 22)),
    createSvg("text", { class: "svg-sub", x: 292, y: engY + 51 }, truncateText(flow.engineDesc, 26)),
    createSvg("text", { class: "svg-sub", x: 292, y: engY + 71 }, "순수 Rust · 결정론적 처리")
  );

  const inToEng = createSvg("path", {
    class: "svg-edge active",
    d: `M 204 ${midY} L 272 ${midY}`,
    "marker-end": "url(#arr-active)"
  });

  const edges = [];
  const nodes = [];

  flow.outputs.forEach((out, idx) => {
    const y = topPad + idx * (nodeH + gap);
    const cy = y + nodeH / 2;
    const isOn = idx === activeIndex;
    const sx = 476;
    const tx = 574;
    const c1x = sx + 48;
    const c2x = tx - 44;
    const d = `M ${sx} ${midY} C ${c1x} ${midY}, ${c2x} ${cy}, ${tx - 5} ${cy}`;

    edges.push(
      createSvg("path", {
        class: `svg-edge${isOn ? " active" : ""}`,
        d,
        "marker-end": isOn ? "url(#arr-active)" : "url(#arr-muted)"
      })
    );

    const lx = 524;
    const ly = midY + (cy - midY) * 0.72;
    const labelText = pickEdgeLabel(out.kind, out.path);
    edges.push(
      createSvg("rect", { class: "svg-edge-label-bg", x: lx - 24, y: ly - 9, width: 48, height: 15, rx: 4 }),
      createSvg("text", { class: `svg-edge-label${isOn ? " active" : ""}`, x: lx, y: ly + 2, "text-anchor": "middle" }, labelText)
    );

    const barClass = out.kind === "git" ? "svg-bar-git" : out.kind === "runtime" ? "svg-bar-runtime" : "svg-bar-cache";
    nodes.push(
      createSvg(
        "g",
        {
          class: `svg-node-group${isOn ? " active" : ""}`,
          on: { click: () => onSelect(idx) }
        },
        createSvg("rect", { class: "svg-artifact-box", x: tx, y, width: 380, height: nodeH, rx: 9 }),
        createSvg("rect", { class: barClass, x: tx, y, width: 6, height: nodeH, rx: 3 }),
        createSvg("text", { class: "svg-path", x: tx + 16, y: y + 23 }, truncateText(out.path, 44)),
        createSvg("text", { class: "svg-sub", x: tx + 16, y: y + 43 }, truncateText(out.summary, 42))
      )
    );
  });

  return createSvg(
    "svg",
    { class: "artifact-svg", viewBox: `0 0 980 ${totalH}`, role: "img", "aria-label": "vg 단계별 중간 생성물 아키텍처 다이어그램" },
    defs,
    ...zones,
    inToEng,
    ...edges,
    inputBox,
    engineBox,
    ...nodes
  );
}

function initJourney() {
  const board = document.getElementById("journey-board");
  const detail = document.getElementById("journey-detail");
  const artifactsBox = document.getElementById("journey-artifacts");
  if (!board || !detail || !artifactsBox) return;
  let activeId = JOURNEY_STEPS[0].id;
  let activeArtifactIndex = 0;

  function selectStep(id) {
    activeId = id;
    activeArtifactIndex = 0;
    render();
  }

  function renderArtifacts(current) {
    const flow = current.artifactFlow;
    if (!flow) return;
    const selected = flow.outputs[activeArtifactIndex] || flow.outputs[0];

    const header = createEl(
      "div",
      { class: "artifact-header" },
      createEl("h4", {}, `${current.step} (${current.title}) — vg 엔진 중간 생성물 아키텍처 다이어그램`),
      createEl(
        "div",
        { class: "artifact-legend" },
        createEl("span", { class: "chip ok" }, "Git 커밋 (팀 공유)"),
        createEl("span", { class: "chip accent" }, "로컬 캐시 · 로그 (미커밋)"),
        createEl("span", { class: "chip purple" }, "런타임 출력 (에이전트 전달)")
      )
    );

    const svgWrap = createEl(
      "div",
      { class: "artifact-svg-wrap" },
      buildArtifactDiagramSvg(flow, activeArtifactIndex, (idx) => {
        activeArtifactIndex = idx;
        renderArtifacts(current);
      })
    );

    const badgeTone = selected.kind === "git" ? "ok" : selected.kind === "runtime" ? "purple" : "accent";
    const preview = createEl(
      "div",
      { class: "artifact-preview" },
      createEl(
        "div",
        { class: "artifact-preview-head" },
        createEl("span", {}, createEl("strong", {}, "선택한 생성물 실제 내용 미리보기: "), createEl("code", {}, selected.path)),
        createEl("span", { class: `chip ${badgeTone}` }, selected.badge)
      ),
      createEl("pre", { class: "code-block" }, selected.snippet)
    );

    artifactsBox.replaceChildren(header, svgWrap, preview);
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
    renderArtifacts(current);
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
