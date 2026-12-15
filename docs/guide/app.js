"use strict";

const STAGE1_MODES = {
  state: {
    label: "사람이 직접 말함 (vg_state)",
    steps: [
      { tag: "1. 발화", title: "사용자 직접 지시", desc: "\"팀 규칙: database 종류에는 dropdb 금지\"", state: "lit" },
      { tag: "2. 검증", title: "세션 발화 일치 & 자가 테스트", desc: "sessions/에서 원문 quote 확인 + 예시 차단/허용 실행", state: "lit" },
      { tag: "3. 승인", title: "즉시 게시 (승인 불필요)", desc: "사람이 직접 말했으므로 바로 rules.jsonl에 기록", state: "ok" },
      { tag: "4. 추론", title: "순수 Rust 사전 추론", desc: "계층 전이·역관계·별칭 맵을 미리 계산", state: "lit" },
      { tag: "5. 컴파일", title: "cache/graph.idx 갱신", desc: "4개 섹션 바이너리 스냅샷 생성 (C 의존성 0)", state: "ok" }
    ],
    payloadTitle: "MCP 호출: vg_state",
    payload: `{
  "statement": "Never run dropdb against a database entity.",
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
    "alternative": "스테이징 스냅샷을 사용하세요."
  }
}`,
    activeIdx: ["header", "gate", "route", "bundles", "memory"]
  },
  propose: {
    label: "에이전트가 문서·코드에서 추출 (vg_propose)",
    steps: [
      { tag: "1. 추출", title: "코딩 에이전트 분석", desc: "문서·코드에서 개체·종류·관계·사실·규칙 JSON 제출", state: "lit" },
      { tag: "2. 게이트", title: "기계적 3중 검증", desc: "파일 인용 확인 · frame.toml 검사 · 규칙 자가 테스트", state: "lit" },
      { tag: "3. 대기열", title: "proposed/ 보관 (차단 안 함)", desc: "사람 승인 전에는 어떤 규칙도 도구 호출을 막지 않음", state: "lit" },
      { tag: "4. 승인", title: "사람 승인 + judgments.jsonl", desc: "vg_review 또는 vg review approve로 원본 반영", state: "ok" },
      { tag: "5. 컴파일", title: "사전 추론 & graph.idx", desc: "계층·역관계·리다이렉트를 바이너리 인덱스로 컴파일", state: "ok" }
    ],
    payloadTitle: "MCP 호출: vg_propose",
    payload: `{
  "kinds": [
    { "id": "database", "label": "Database" },
    { "id": "production-database", "parent": "database" }
  ],
  "entities": [
    {
      "label": "billing-db",
      "aliases": ["billing_db"],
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
    label: "설계 스펙 등록 (vg_intent_put)",
    steps: [
      { tag: "1. 입력", title: "경량 스펙 또는 bake JSON", desc: "D(결정)·I(불변식)·A(수용 기준)·M(설계 관계) 기록", state: "lit" },
      { tag: "2. 프레임", title: "M 블록 frame.toml 대조", desc: "허용·금지·역방향 관계 스키마 즉시 진단", state: "lit" },
      { tag: "3. 환류", title: "Entity·코드 앵커 자동 동기화", desc: "M의 from/to와 at 경로를 entities.jsonl에 자동 보강", state: "ok" },
      { tag: "4. 저장", title: "intent/<spec>.json 기록", desc: "블록 ID 기준 결정론적 정렬 저장", state: "lit" },
      { tag: "5. 컴파일", title: "파일·테스트 번들 갱신", desc: "파일 열기 훅이 즉시 I/D/A를 전달하도록 graph.idx 갱신", state: "ok" }
    ],
    payloadTitle: "MCP 호출: vg_intent_put",
    payload: `{
  "spec": "2026-12-15-billing",
  "blocks": [
    { "id": "D1", "kind": "D", "title": "BillingDb로만 기록", "at": ["src/billing.rs#BillingDb"] },
    { "id": "I1", "kind": "I", "title": "결제는 멱등해야 함", "at": ["src/billing.rs#charge"] },
    { "id": "A1", "kind": "A", "title": "멱등성 테스트", "covers": ["I1"], "check": ["tests/billing.rs"] },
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
    label: "1. Prompt 훅 (사용자 질문)",
    context: 'QueryContext::PromptText { text: "billing-db 스키마 바꿀 때 주의할 점?" }',
    latency: "gate + memory 로드",
    activeIdx: ["header", "gate", "memory"],
    output: `[vg] What the project knows that relates to this prompt:
- rule: Never run dropdb against a database entity. Instead: 스테이징 스냅샷을 사용하세요.
- invariant I1 (2026-12-15-billing): 결제는 멱등해야 함
- decision D1 (2026-12-15-billing): BillingDb로만 기록
- fact: billing-service writes to billing-db. ("The billing service writes invoices to billing-db.", docs/ops.md)`
  },
  source: {
    label: "2. 소스 파일 열기 (Read / Edit)",
    context: 'QueryContext::FilePath { path: "src/billing.rs", is_write: false }',
    latency: "3.6 ms (route + bundles만 로드)",
    activeIdx: ["header", "route", "bundles"],
    output: `[vg] What the project knows about this file:
- fact: billing-service writes to billing-db. ("The billing service writes invoices to billing-db.", docs/ops.md)
[vg] Approved spec items that src/billing.rs implements. Keep them true when you change it:
- invariant I1 (2026-12-15-billing): 결제는 멱등해야 함
- decision D1 (2026-12-15-billing): BillingDb로만 기록
- design relation M1 (2026-12-15-billing): billing-service uses ledger`
  },
  test: {
    label: "3. 테스트 파일 열기 (A 블록 check)",
    context: 'QueryContext::FilePath { path: "tests/billing.rs", is_write: true }',
    latency: "3.6 ms (route + bundles만 로드)",
    activeIdx: ["header", "route", "bundles"],
    output: `[vg] Acceptance criteria checked by tests/billing.rs. Name tests so \`vg verify\` recognizes them:
- acceptance criterion A1 (2026-12-15-billing): 멱등성 테스트
  covers: I1 결제는 멱등해야 함
  test names: i1_..., a1_...`
  },
  why: {
    label: "4. vg why file:line / MCP vg_query",
    context: 'QueryContext::FileLine { path: "src/billing.rs", line: 3, definitions: ["BillingDb"] }',
    latency: "읽기 전용 (모델 0회)",
    activeIdx: ["header", "gate", "memory"],
    output: `Definition: BillingDb
Commit: fbde574 init

Other promises of this file
Invariants
- I1 (2026-12-15-billing): 결제는 멱등해야 함
  source: docs/ops.md
Decisions
- D1 (2026-12-15-billing): BillingDb로만 기록
  source: docs/ops.md
Facts
- billing-service writes to billing-db. (docs/ops.md)`
  }
};

const GLOSSARY_ITEMS = [
  { term: "Entity (개체)", cat: "core", stage: "#stage-1", desc: "문서 용어, 스펙 개념, 코드 파일/심볼(anchors), 별칭(aliases)이 하나로 수렴하는 프로젝트의 단일 노드입니다.", meta: ".vg/ontology/entities.jsonl" },
  { term: "Kind (종류 & 계층)", cat: "core", stage: "#stage-1", desc: "개체의 분류이며 parent 계층을 가집니다. 예: production-database < database.", meta: ".vg/ontology/frame.toml" },
  { term: "Frame & RelationSchema", cat: "core", stage: "#stage-1", desc: "종류 간 허용/금지(forbidden) 관계와 역관계(inverse)를 정의하는 온톨로지 스키마입니다.", meta: ".vg/ontology/frame.toml" },
  { term: "merged_into (묘비)", cat: "core", stage: "#stage-1", desc: "개체 병합 시 옛 개체를 지우지 않고 새 개체 ID를 가리키는 리다이렉트로 남겨 과거 참조를 보존합니다.", meta: "entities.jsonl · GateSection::redirects" },
  { term: "Fact / HeldFact", cat: "core", stage: "#stage-1", desc: "근거 문장(quote)을 가진 프로젝트 사실입니다. 절대 명령을 차단하지 않으며, 틀에 어긋난 사실은 held/에 보관됩니다.", meta: "facts.jsonl · ontology/held/" },
  { term: "cache/graph.idx", cat: "storage", stage: "#stage-1", desc: "사전 추론 결과를 gate·route·bundles·memory 4개 섹션으로 압축한 순수 Rust 바이너리 인덱스입니다. 지워도 자동 재컴파일됩니다.", meta: "VGX2 80B header + postcard" },
  { term: "Solo / Team 모드", cat: "storage", stage: "#stage-1", desc: "vg setup은 git status가 깨끗한 Solo 모드로 시작하고, vg share로 팀 공유 파일(.vg/ontology/, .claude/settings.json, .mcp.json)을 커밋하는 Team 모드로 전환합니다.", meta: ".vg/.gitignore · vg share" },
  { term: "Rule (ParamIsKind / ParamHasRelation)", cat: "gate", stage: "#stage-2", desc: "도구 호출을 실제로 차단하는 유일한 항목입니다. 단순 문자열뿐 아니라 개체의 사전 추론된 계층과 관계로 차단합니다.", meta: ".vg/ontology/rules.jsonl" },
  { term: "tree-sitter-bash AST", cat: "gate", stage: "#stage-2", desc: "Bash 명령을 정규식이 아닌 구문 트리로 해석해 따옴표 안 문자열 오탐을 없애고 sudo·파이프·bash -c 내부 명령까지 추출합니다.", meta: "vg-verify/src/bash_ast.rs" },
  { term: "allow_once / fix", cat: "gate", stage: "#stage-2", desc: "오차단 시 사용자 확인 대화창(MCP elicitation)을 거쳐 10분 내 1회 통과시키거나 규칙에 예외(exception)를 추가하는 복구 경로입니다.", meta: "vg_rule · sessions/allow-once.json" },
  { term: "Hook 4종 (Fail-Open)", cat: "gate", stage: "#stage-3", desc: "SessionStart, Prompt, PreToolUse, Stop 시점에 자동 실행됩니다. 내부 오류 시 작업을 막지 않고 1회 경고하는 Fail-Open 원칙을 따릅니다.", meta: ".claude/settings.json" },
  { term: "MCP 도구 6종", cat: "gate", stage: "#stage-1", desc: "코딩 에이전트가 호출하는 표준 도구: vg_propose, vg_state, vg_intent_put, vg_query, vg_review, vg_rule.", meta: ".mcp.json · vg mcp" },
  { term: "Intent (D · I · A · M)", cat: "verify", stage: "#stage-4", desc: "승인된 설계 스펙 블록: 결정(D), 불변식(I), 수용 기준(A), 설계 관계(M). bake 없이도 vg intent put으로 직접 등록할 수 있습니다.", meta: ".vg/ontology/intent/<spec>.json" },
  { term: "Intent Link (스펙-파일 연결)", cat: "verify", stage: "#stage-3", desc: "승인된 스펙 항목(I·D·M)을 실제 구현 파일과 이어 주는 연결입니다. at 위치, work 기록, 커밋 트레일러(Implements:)에서 계산해 파일 열기 훅과 vg why에 전달합니다.", meta: ".vg/cache/intent-links" },
  { term: "Trace Link (추적 연결)", cat: "verify", stage: "#stage-4", desc: "메인(기록) 브랜치 커밋에서 스펙 약속이 실제로 지켜진 파일·근거 줄·커밋 해시를 묶어 둔 연결입니다. 이후 코드가 바뀌어 근거가 사라지면 Drift로 감지합니다.", meta: ".vg/ontology/trace/<spec>.jsonl · vg trace show" },
  { term: "New Link / Divergence (새 연결)", cat: "verify", stage: "#stage-4", desc: "브랜치 변경 중 스펙(M 블록)에 없는 두 개념 사이에 새로 생긴 코드 연결(import/참조)입니다. 내부 헬퍼는 접고, 금지 관계 위반은 Forbidden link(Fail)로 격상하며, 나머지는 1문장으로 정리합니다.", meta: "vg new-links · cache/new-links.json · judgments.jsonl" },
  { term: "SCIP (Tier 2 정밀 검증)", cat: "verify", stage: "#stage-4", desc: "index.scip 파일이 있으면 순수 Rust 디코더가 자동 승격해 메서드 호출·타입 참조·트레이트 구현까지 의미 수준으로 검증합니다.", meta: "vg verify --scip · index.scip" },
  { term: "AST Drift (약속 이탈 감지)", cat: "verify", stage: "#stage-4", desc: "Trace Link의 근거 줄이 파일에서 사라졌는지 AST 심볼 정의·임포트 기준으로 판정합니다. 단순 포맷팅·줄바꿈 리팩터링에는 가짜 경고를 내지 않습니다.", meta: "vg verify · vg doctor" }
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
    { key: "header", name: "Header", sub: "80B VGX2" },
    { key: "gate", name: "gate", sub: "규칙·계층 (2.8ms)" },
    { key: "route", name: "route", sub: "경로 라우팅" },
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
      note: "따옴표 내부 문자열은 실행 명령이 아니므로 tree-sitter-bash AST가 무시함"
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
      note: nested ? "sudo/env 래퍼 해제 후 bash -c 인라인 스크립트 내부 명령 추출" : "실행 명령 시작 위치에서 dropdb 및 대상 파라미터(db) 추출"
    };
  }
  return {
    extracted: unwrapped.split(/\s+/)[0] || "(빈 명령)",
    arg: null,
    note: "등록된 규칙 패턴(dropdb)과 일치하는 실행 명령 없음"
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
      createEl("div", { class: "chain-chips" },
        createEl("span", { class: "chip accent" }, `추출 명령: ${parsed.extracted}`),
        parsed.arg ? createEl("span", { class: "chip purple" }, `파라미터 db = ${parsed.arg}`) : null
      ),
      createEl("p", { style: "margin:6px 0 0;font-size:0.83rem;color:var(--text-muted)" }, parsed.note)
    );

    if (isBillingDb) {
      chainBox.replaceChildren(
        createEl("div", { class: "chain-chips" },
          createEl("span", { class: "chip" }, parsed.arg),
          createEl("span", {}, "→"),
          createEl("span", { class: "chip accent" }, "Entity #billing-db"),
          createEl("span", {}, "→"),
          createEl("span", { class: "chip purple" }, "production-database"),
          createEl("span", {}, "→"),
          createEl("span", { class: "chip bad" }, "database (규칙 대상)")
        )
      );
    } else if (parsed.arg) {
      chainBox.replaceChildren(
        createEl("div", { class: "chain-chips" },
          createEl("span", { class: "chip" }, parsed.arg),
          createEl("span", {}, "→"),
          createEl("span", { class: "chip ok" }, "database 종류 개체 아님 (매칭 없음)")
        )
      );
    } else {
      chainBox.replaceChildren(
        createEl("div", { class: "chain-chips" },
          createEl("span", { class: "chip ok" }, "규칙 평가 대상 없음 -> 즉시 통과")
        )
      );
    }

    verdictBox.className = `verdict-card ${isBlocked ? "deny" : "allow"}`;
    verdictBox.replaceChildren(
      createEl(
        "div",
        { class: "verdict-head" },
        createEl("span", { class: `verdict-badge ${isBlocked ? "deny" : "allow"}` }, isBlocked ? "DENY (실행 차단)" : "ALLOW (통과)"),
        createEl("span", { class: "chip" }, "실측 중앙값 2.8 ms · LLM 0회")
      ),
      createEl(
        "p",
        { style: "margin:0;font-size:0.86rem" },
        isBlocked
          ? "규칙 위반: Never run dropdb against a database entity. 대안: 스테이징 스냅샷을 사용하세요. (복구: 사용자 확인 후 vg_rule allow_once 또는 fix)"
          : isBillingDb && allowOnceToggle.checked
            ? "allow-once.json의 1회 허용 토큰을 소비하고 통과시켰습니다. 다음 실행부터는 다시 차단됩니다."
            : "위반된 규칙이 없어 아무 메시지 없이 조용히 통과합니다."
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
        item: "M1: billing-service -> ledger (re-export)",
        check: "Tier 1 다단계 barrel re-export 추적",
        status: "Convergence",
        tone: "ok",
        evidence: "src/billing.rs -> pub use via src/lib.rs"
      },
      {
        item: "M2: store.read_intent_layer() 메서드 호출",
        check: hasScip ? "Tier 2 index.scip 의미 참조 승격" : "Tier 1 직접 import만 분석",
        status: hasScip ? "Convergence" : "Unchecked",
        tone: hasScip ? "ok" : "warn",
        evidence: hasScip ? "SCIP reference occurrence 일치" : "index.scip 없음 (Tier 1 폴백)"
      },
      {
        item: "I1: i1_charge_is_idempotent()",
        check: junit === "none" ? "테스트 이름만 매칭" : `JUnit XML 보고서 대조 (${junit})`,
        status: junit === "fail" ? "Invariant violation" : "Convergence",
        tone: junit === "fail" ? "bad" : "ok",
        evidence:
          junit === "pass"
            ? "tests/billing.rs (보고서 통과)"
            : junit === "fail"
              ? "tests/billing.rs (테스트 실패 -> CI exit 1)"
              : "tests/billing.rs (이름만 확인; --test-report 없음)"
      },
      {
        item: "금지 관계: verify-crate -> build-crate",
        check: "frame.toml forbidden = true 경계 위반",
        status: hasScip ? "Forbidden link (Fail)" : "Forbidden link (Fail)",
        tone: "bad",
        evidence: "detail 숨김 불가 · 즉시 exit 1 실패 격상"
      },
      {
        item: "Trace: 줄바꿈 포맷팅 리팩터링",
        check: "AST 심볼 정의·임포트 기반 Drift 판정",
        status: "Alive (가짜 Drift 0건)",
        tone: "ok",
        evidence: "줄 문자열이 달라도 AST 심볼이 살아 있으면 Alive"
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
    summary.textContent = `요약: ${fails} failed, ${unchecked} unchecked · ${hasScip ? "Tier 2 SCIP 활성" : "Tier 1 ast-grep (0-setup)"}`;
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
    ["core", "온톨로지 코어"],
    ["storage", "저장 · 인덱스"],
    ["gate", "실시간 게이트 · 훅"],
    ["verify", "검증 · 추적"]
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
  initStage1();
  initStage2();
  initStage3();
  initStage4();
  initGlossary();
});
