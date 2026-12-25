# Cross-App Provider Migration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让用户把一张 Claude Code API 供应商卡安全地复制到全部 18 个受管目标应用，原卡和 Claude live 配置保持不变。

**Architecture:** Rust 后端负责来源提取、目标能力声明、协议/URL 策略、原生配置构建、预检和逐应用写入；React 前端只负责目标草稿、警告确认、模型选择和逐应用结果。复用 deep-link builder、现有 provider 校验与 `ProviderService::add*`，不新增数据库表或本地网关。

**Tech Stack:** Rust 1.85+ / Tauri 2 / serde_json / rusqlite；React 18 / TypeScript / TanStack Query v5 / Tailwind / Vitest。

**Spec:** `docs/superpowers/specs/2026-12-07-provider-cross-app-migration-design.md`

## Global Constraints

- 源应用第一版仅 `claude`；目标为除 `claude` 外的 18 个 `AppId`，不得把官方/OAuth/托管账号卡当作 API 卡迁移。
- 源 DB 行和源 live 文件只读；不删除、不切换、不更新源供应商。
- 不新增数据库 migration，不增加新的运行时服务或 npm/cargo 依赖，除非实现证明绝对必要并先说明。
- 所有目标写入必须经过现有校验和原子配置写入；不得覆盖已有 provider key、live 节点或其他卡片拥有的模型 ID。
- 累加应用默认 `addToLive=true`，但不得改变已有默认 provider/model；单活应用默认 `switchAfterAdd=false`，必须用 `add_without_switching`，避免首卡自动激活。
- 警告 code 必须由提交请求确认；`blockingIssues` 未解决时不得提交。API Key 不得出现在预览、日志、错误或 `Debug` 输出中。
- 动态 `!command`、`${NAME}`、`$NAME`、`{env:...}`、`{file:...}` 第一版必须替换为字面值；不得执行或绕过校验。
- 新 Tauri command 使用 camelCase 名称：`previewProviderMigration`、`commitProviderMigration`。前端通过 `src/lib/api/*` 的 typed wrapper 调用，不直接 `invoke()`。
- UI 文案加入全部 8 个 locale：`zh`、`zh-TW`、`en`、`ja`、`de`、`ko`、`ru`、`tr`；不得硬编码用户可见字符串。
- 测试继续使用临时 `HOME`/`USERPROFILE` 和真实磁盘配置形状，不得写真实用户配置。
- 遵循不可变前端状态更新、小文件/小函数、无 `console.log`；修改 `.ts/.tsx` 后运行 Prettier 和 typecheck。
- **未经用户明确要求不得 `git commit`。** 每个任务末尾只做验证检查点；计划中的任何提交命令都不是执行授权。

## Review Focus

1. **Anthropic URL 被直接用于 WorkBuddy/CodeBuddy**：会生成“保存成功但请求路径错误”的卡片；由 Task 1 的 URL/协议策略和 Task 4 的真实 WorkBuddy 往返测试覆盖。
2. **同名 provider 或全局重复模型 ID**：可能覆盖其他卡或导致整个 `models.json` 写入失败；由 Task 2/4 的 ID 与 WorkBuddy/CodeBuddy 冲突测试覆盖。
3. **首张卡片自动激活或 add 时改默认模型**：用户没要求切换却改变了目标工具；由 Task 4 的 Codex 首卡、Hermes/Kimi/Qoder 默认值测试覆盖。
4. **动态表达式和密钥泄露**：跨应用执行命令、变量展开不同或日志打印 Key；由 Task 1 的拒绝测试、Task 4 的错误脱敏测试覆盖。
5. **多目标部分失败与警告过期**：一个坏目标被误报全部成功，或预检后出现新警告仍写入；由 Task 4 的部分成功/警告重算测试和 Task 5 的结果 UI 测试覆盖。

---

### Task 1: 来源提取、协议与 URL 策略

**Files:**

- Create: `src-tauri/src/provider_migration.rs`
- Modify: `src-tauri/src/lib.rs`（在现有 provider 模块声明附近加 `pub mod provider_migration;`）
- Test: `src-tauri/src/provider_migration.rs` 内 `#[cfg(test)] mod tests`

**Interfaces:**

- Produces:

```rust
pub const MIGRATION_TARGETS: [&str; 18];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationProtocol {
    #[serde(rename = "anthropic")] Anthropic,
    #[serde(rename = "openai_chat")] OpenAiChat,
    #[serde(rename = "openai_responses")] OpenAiResponses,
    #[serde(rename = "gemini_native")] GeminiNative,
}
impl MigrationProtocol {
    pub fn as_str(self) -> &'static str; // "anthropic" | "openai_chat" | "openai_responses" | "gemini_native"
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSelectionMode { Multiple, SinglePrimary, ClaudeRoles }

pub struct ClaudeModelRoles {
    pub primary: Option<String>,
    pub opus: Option<String>,
    pub sonnet: Option<String>,
    pub fable: Option<String>,
    pub haiku: Option<String>,
    pub small_fast: Option<String>,
    pub subagent: Option<String>,
}
pub struct ModelCandidate { pub id: String, pub display_name: Option<String> }
pub struct ExtractedClaudeProvider {
    pub name: String,
    pub website_url: Option<String>,
    pub icon: Option<String>,
    pub icon_color: Option<String>,
    pub notes: Option<String>,
    pub base_url: String,
    pub api_key: String,
    pub protocol: MigrationProtocol,
    pub is_full_url: bool,
    pub roles: ClaudeModelRoles,
    pub models: Vec<ModelCandidate>,
    pub has_unmigrated_extras: bool,
}

#[derive(Default)]
pub struct MigrationTargetInput {
    pub app: String,
    pub protocol: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub models: Option<Vec<String>>,
    pub provider_key: Option<String>,
    pub add_to_live: Option<bool>,
    pub switch_after_add: Option<bool>,
    pub acknowledged_warnings: Vec<String>,
}
pub struct MigrationRequest { pub source_id: String, pub targets: Vec<MigrationTargetInput> }
pub struct MigrationIssue { pub code: String, pub detail: Option<String> }

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MigrationPlanStatus { Ready, ReadyWithWarnings, Blocked, Unsupported }

pub struct MigrationPlan {
    pub app: String,
    pub status: MigrationPlanStatus,
    pub protocols: Vec<MigrationProtocol>,
    pub protocol: Option<MigrationProtocol>,
    pub base_url: String,
    pub models: Vec<String>,
    pub model_mode: ModelSelectionMode,
    pub provider_id: Option<String>,
    pub warnings: Vec<String>,
    pub blocking_issues: Vec<MigrationIssue>,
}

pub struct MigrationResult {
    pub app: String,
    pub provider_id: Option<String>,
    pub created: bool,
    pub switched: bool,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

pub fn extract_claude_provider(provider: &Provider) -> Result<ExtractedClaudeProvider, AppError>;
pub fn detect_dynamic_reference(value: &str) -> Option<&'static str>;
pub fn normalize_model_ids(values: impl IntoIterator<Item = String>) -> Vec<String>;
pub fn url_warning_codes(source: &ExtractedClaudeProvider, target_app: &str,
                        protocol: MigrationProtocol, final_url: &str) -> Vec<&'static str>;
```

所有 IPC 类型使用 `#[serde(rename_all = "camelCase")]`；请求和响应可 `Serialize/Deserialize`。包含 `api_key` 的请求类型不要 derive `Debug`，或手写脱敏 `Debug`。

- [ ] **Step 1: 写失败的来源提取测试**

在测试模块构造 `Provider::with_id("src", "Kimi", json!({"env": {...}}), None)`，设置 `ANTHROPIC_AUTH_TOKEN`、`ANTHROPIC_BASE_URL`、primary/Opus/Sonnet/Fable/Haiku/small-fast/subagent，断言：

- URL/Key/protocol 正确；缺省 protocol 为 `Anthropic`。
- 七个角色按序收集，重复模型只保留第一次，空字符串被忽略。
- `ANTHROPIC_API_KEY` 在 `meta.apiKeyField=Some("ANTHROPIC_API_KEY")` 时被读取。
- `meta.apiFormat="openai_chat"` 映射为 `OpenAiChat`。
- 空 Key、托管 auth binding、`category="official"` 分别返回可区分错误。

- [ ] **Step 2: 运行测试并确认失败**

Run: `cargo test provider_migration::tests --lib`
Expected: 编译失败，提示 `provider_migration` 或函数不存在。

- [ ] **Step 3: 实现类型与提取函数**

按 spec 第 6 节读取 `env` 和 `meta`。不要克隆源 `meta`；`has_unmigrated_extras` 在存在自定义 Header、usage script、proxy overrides 或 custom user agent 时为 `true`。错误使用 `AppError::InvalidInput`，错误文本不得包含 Key。

- [ ] **Step 4: 写动态表达式和 URL 策略测试**

断言 `detect_dynamic_reference` 识别 `!echo hi`、`${KEY}`、`$KEY`、`{env:KEY}`、`{file:/tmp/x}`，普通 `sk-test` 与 `https://example.com/v1` 返回 `None`。

断言：

- 同协议、普通 base URL 不产生 `urlNeedsReview`。
- 协议改变且沿用含 `/anthropic`、`/v1/messages`、`/responses` 的 URL 时产生 `urlNeedsReview`。
- `is_full_url=true` 时产生 `fullUrlNeedsReview`。
- `has_unmigrated_extras=true` 时产生 `sourceExtrasNotMigrated`。
- WorkBuddy/CodeBuddy 的标准 `.../v1` 可安全补 `/chat/completions`；其他无把握路径不自动改写。

- [ ] **Step 5: 实现策略并运行本任务全部测试**

Run: `cargo test provider_migration::tests --lib`
Expected: 全部 PASS。

- [ ] **Step 6: 检查点**

运行 `cargo fmt --check`；若格式不符，只对相关 Rust 文件运行 `cargo fmt`。不要提交，除非用户明确要求。

---

### Task 2: 18 个目标能力表与单模型原生构建

**Files:**

- Modify: `src-tauri/src/deeplink/provider.rs`（抽取 ID 生成函数；开放 crate 内复用）
- Modify: `src-tauri/src/deeplink/mod.rs`
- Create: `src-tauri/src/provider_migration/targets.rs`
- Modify: `src-tauri/src/provider_migration.rs`（`mod targets; pub use targets::*;`）
- Test: `src-tauri/src/provider_migration/targets.rs` 内测试

**Interfaces:**

- Consumes: Task 1 的 `ExtractedClaudeProvider`、`MigrationProtocol`、`ModelSelectionMode`。
- Produces:

```rust
pub struct TargetCapabilities {
    pub app: &'static str,
    pub protocols: &'static [MigrationProtocol],
    pub model_mode: ModelSelectionMode,
}
pub fn capabilities_for(app: &str) -> Option<&'static TargetCapabilities>;

pub(crate) fn generate_provider_id(
    state: &AppState, app_type: &AppType, name: &str
) -> Result<String, AppError>;

pub fn build_target_provider(
    app: &AppType,
    source: &ExtractedClaudeProvider,
    provider_id: &str,
    protocol: MigrationProtocol,
    base_url: &str,
    api_key: &str,
    models: &[String],
) -> Result<Provider, AppError>;
```

`MIGRATION_TARGETS` 必须与 `capabilities_for` 的 18 个 key 完全一致；测试遍历数组防止漏项。

- [ ] **Step 1: 写能力表测试**

对 18 个目标断言 `capabilities_for` 均存在；WorkBuddy/CodeBuddy 只含 `OpenAiChat`；Gemini 只含 `GeminiNative`；Pi 含四种协议；模型模式符合 spec 7.2。再断言 `AppType::Claude` 和未知 app 返回 `None`。

- [ ] **Step 2: 运行并确认失败**

Run: `cargo test provider_migration::targets::tests --lib`
Expected: FAIL，`capabilities_for` 不存在。

- [ ] **Step 3: 实现能力表**

使用静态 slice，不使用 `_ =>` 隐藏漏项。协议映射必须与 `ApiFormat::native_value` 当前支持矩阵一致。

- [ ] **Step 4: 抽取并测试 ID 规则**

把 `import_provider_from_deeplink` 中第 109–140 行的 ID 分支抽成 `generate_provider_id`，原 deep-link 流程改为调用它。添加纯 slug 测试：中文名得到 `provider-<uuid>` 形式，DSH/Qoder 非法字符被替换，Copilot 最终 ID ≤64。现有 deep-link 测试必须保持通过。

Run: `cargo test deeplink::tests --lib`
Expected: PASS。

- [ ] **Step 5: 写 18 目标单模型构建测试**

为每个目标选择一个受支持协议和模型，调用 `build_target_provider`（`models.len()==1`），断言 `settings_config` 是预期原生形状且 `Provider.id/name/websiteUrl/icon/notes` 正确；不得带上源 `meta`。CodeBuddy 单独断言：

```json
{
  "vendor": "<source name>",
  "url": "https://api.example.com/v1/chat/completions",
  "apiKey": "sk-test",
  "supportsToolCall": true
}
```

且 `provider_id` 必须等于所选模型 ID。

- [ ] **Step 6: 实现构建器**

对 17 个既有目标构造 `DeepLinkImportRequest { resource: "provider", app: Some(...), name, endpoint, api_key, model, api_format, ..Default::default() }`，调用 `build_provider_from_request`。在 `deeplink/mod.rs` 用 `pub(crate) use` 导出该函数、`generate_provider_id` 和后续需要的 `namespace_kimi_models`。

CodeBuddy 在 migration 模块内按 `codebuddy_config::validate_provider` 的字段要求单独构建。构建后仅复制 source 的展示字段，`category=None`、`meta=None`、`sort_index=None`、`in_failover_queue=false`；目标协议需要的 meta 由原 builder 生成。

- [ ] **Step 7: 运行测试与格式检查**

Run: `cargo test provider_migration --lib && cargo test deeplink::tests --lib`
Expected: PASS。随后 `cargo fmt --check`。

---

### Task 3: 多模型合并与 Claude Desktop 角色映射

**Files:**

- Modify: `src-tauri/src/provider_migration/targets.rs`
- Test: `src-tauri/src/provider_migration/targets.rs`

**Interfaces:**

- Consumes: `build_target_provider` 和 `ModelSelectionMode`。
- Produces: 同一 `build_target_provider` 支持 `models.len() > 1`（仅 `Multiple`），并对 `ClaudeRoles` 使用 `source.roles`。

- [ ] **Step 1: 写多模型失败测试**

用 `["m1", "m2"]` 分别构建 Pi、WorkBuddy、OpenCode、OpenClaw、Hermes、MCode、Kimi、DSH、Omp、ZCode、Qoder，断言：

- Pi/WorkBuddy/OpenClaw/Hermes/Omp/Qoder 的 `models` 数组长度为 2、顺序稳定、按 ID/model 去重。
- OpenCode/MCode/DSH/ZCode/Kimi 的 `models` 对象含两个键。
- Kimi 在 namespace 后键以 `<provider_id>/` 开头。
- Qoder 顶层 `model` 仍是第一个模型。
- `SinglePrimary` 传入两个模型返回 `InvalidInput`，不能静默截断。

- [ ] **Step 2: 运行确认失败**

Run: `cargo test provider_migration::targets::tests::multi_model --lib`
Expected: FAIL 或只生成一个模型。

- [ ] **Step 3: 实现通用模型段合并**

对每个模型复用单模型 builder，取出 `settings_config["models"]`：数组按 `id`（WorkBuddy/Pi 等）或 `model`（Qoder）去重追加；对象按 key 合并。以第一个模型的完整配置为 base，替换其 `models`。Kimi 在全部对象合并后调用 `namespace_kimi_models`。不要逐个调用 `ProviderService::add`。

- [ ] **Step 4: 写 Claude Desktop 角色测试**

构造 primary/opus/sonnet/fable/haiku 均不同的 source，断言生成配置的 `env.ANTHROPIC_MODEL` 及四个角色字段来自对应角色，缺失角色不凭空生成。再用非 Claude-safe 模型调用现有 `claude_desktop_config::validate_provider`，若需要 routes，则返回带 `claudeDesktopRoutesRequired` 的可操作错误，不生成半成品。

- [ ] **Step 5: 实现角色映射并运行全部目标测试**

在 `build_target_provider` 的 Claude Desktop 分支设置 primary/Opus/Sonnet/Haiku，并补 `ANTHROPIC_DEFAULT_FABLE_MODEL`；保留 builder 已生成的 routes/meta。运行：

`cargo test provider_migration --lib`
Expected: PASS。

---

### Task 4: 预检、逐应用提交与 IPC

**Files:**

- Create: `src-tauri/src/services/provider_migration.rs`
- Create: `src-tauri/src/commands/provider_migration.rs`
- Modify: `src-tauri/src/services/mod.rs`
- Modify: `src-tauri/src/services/provider/mod.rs`（将 `validate_provider_settings` 改为 `pub(crate)`）
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/lib.rs`（注册两个 command 并导出测试所需 service/types）
- Create: `src-tauri/tests/integration/provider_migration.rs`
- Modify: `src-tauri/tests/integration/main.rs`

**Interfaces:**

- Consumes: Task 1–3 的提取、能力、构建和 ID 函数。
- Produces:

```rust
pub fn preview(state: &AppState, request: &MigrationRequest)
    -> Result<Vec<MigrationPlan>, AppError>;
pub fn commit(state: &AppState, request: &MigrationRequest)
    -> Result<Vec<MigrationResult>, AppError>;

#[allow(non_snake_case)]
#[tauri::command]
pub async fn previewProviderMigration(
    app: AppHandle, request: MigrationRequest
) -> Result<Vec<MigrationPlan>, String>;

#[allow(non_snake_case)]
#[tauri::command]
pub async fn commitProviderMigration(
    app: AppHandle, request: MigrationRequest
) -> Result<Vec<MigrationResult>, String>;
```

- [ ] **Step 1: 写来源只读和安全默认的集成测试**

在临时 HOME 创建 Claude 源卡和 `~/.claude/settings.json`，保存源 DB JSON 和 live 文本。提交到 Pi（`addToLive=true`）与 Codex（默认）后，断言：

- 源 DB JSON、源 live 文本逐字不变。
- Pi `models.json` 出现新节点，原 `defaultProvider/defaultModel` 不变。
- Codex 只新增 DB 卡，`is_current` 仍为 `None` 或旧值，live `config.toml` 不被新卡覆盖。
- 所有新卡 `meta` 不含源 auth/usage script。

- [ ] **Step 2: 运行并确认失败**

Run: `cargo test --test integration provider_migration`
Expected: FAIL，模块或 command 不存在。

- [ ] **Step 3: 实现 preview**

加载源卡并调用 `extract_claude_provider`。逐目标合并默认值：protocol 用第一个受支持协议，URL/Key/models 使用输入覆写或源值，`addToLive` 累加应用默认 `true`。完成：

- 协议/URL/模型数量/动态表达式/Qoder URL 限制等校验。
- `generate_provider_id`（若请求未给 `providerKey`）和 DB 重名检查。
- WorkBuddy `get_model_owners`、CodeBuddy `provider_key_exists`、Kimi/DSH/Copilot/MCode 等已有 key-exists 检查。
- 调用 `validate_provider_settings` 做非写入校验。
- 返回 warning codes、blocking issues、协议候选和模型模式；不返回 Key 或完整 settings。

`status` 规则：有 blocking → `blocked`；否则有 warning → `readyWithWarnings`；否则 `ready`；不在能力表 → `unsupported`。

- [ ] **Step 4: 实现 commit 的警告重算与逐项写入**

对每个目标重新执行 preview 解析：若出现请求 `acknowledged_warnings` 之外的新 warning，返回该目标错误 `warningsNotAcknowledged`，不写入。阻塞项同样拒绝。

写入规则：

- 非累加：始终先 `add_without_switching`；仅 `switchAfterAdd=true` 再调用 `ProviderService::switch`。
- 累加：`add(..., add_to_live.unwrap_or(true))`。
- 每个目标独立 `match` 结果，填充 `created/switched/warnings/error`；错误经 `redact_known_secrets_strict` 后再放入结果。
- 不做跨目标事务；继续执行后续目标。

- [ ] **Step 5: 写冲突、部分成功和默认值测试**

新增并运行以下测试：

- WorkBuddy 模型已被另一 owner 占用 → preview 返回冲突且 commit 不覆盖原条目。
- CodeBuddy 已存在同模型 ID → 返回冲突。
- 两个目标中一个传入非法 URL、另一个正常 → 正常方成功，失败方有独立 error。
- 预检后请求缺少 warning code → `warningsNotAcknowledged`；补齐后成功。
- 已有默认模型的 Hermes/Kimi/Qoder 执行 add/enable 后默认值不变；若任一测试失败，在对应 config/service 中做最小恢复修复。恢复失败时必须向该目标 `warnings` 写入 `defaultRestoreFailed`，不得只打日志；若原本无默认而被初始化，写入 `defaultInitialized`。
- Codex `switchAfterAdd=true` 才切换；成功后不恢复旧 current。若现有 `switch` 未把首选模型设为当前模型，调用该应用已有的默认模型 setter；该步骤失败时返回“卡片已创建，切换/模型设置失败”的独立警告。

- [ ] **Step 6: 注册 IPC 并验证**

在 `commands/mod.rs` re-export 两个 handler，在 `lib.rs` 的 `invoke_handler!` 注册，并按需 `pub use` 集成测试入口。运行：

`cargo test --test integration provider_migration`
Expected: 全部 PASS。

- [ ] **Step 7: 格式与 clippy 检查点**

Run: `cargo fmt --check && cargo clippy --lib --tests -- -D warnings`
Expected: 无新增 warning。若本机 GNU 工具链无法链接/运行测试，记录具体失败，不得声称测试通过。

---

### Task 5: 前端 typed API、状态模型与迁移对话框

**Files:**

- Create: `src/lib/api/providerMigration.ts`
- Modify: `src/lib/api/index.ts`
- Create: `src/components/providers/migration/ProviderMigrationDialog.tsx`
- Create: `src/components/providers/migration/TargetMigrationRow.tsx`
- Create: `src/components/providers/migration/types.ts`（仅 UI 草稿类型）
- Test: `tests/components/ProviderMigrationDialog.test.tsx`

**Interfaces:**

- Consumes: 后端 camelCase DTO。
- Produces:

```ts
export const providerMigrationApi: {
  preview(request: MigrationRequest): Promise<MigrationPlan[]>;
  commit(request: MigrationRequest): Promise<MigrationResult[]>;
};
```

`MigrationRequest`、`MigrationTargetInput`、`MigrationPlan`、`MigrationResult` 与 Rust DTO 字段一致；`ModelSelectionMode = "multiple" | "single_primary" | "claude_roles"`。

- [ ] **Step 1: 写 API wrapper 测试**

Mock `@tauri-apps/api/core` 的 `invoke`，调用 preview/commit，断言 command 分别为 `previewProviderMigration`、`commitProviderMigration`，参数名为 `request` 且对象不被改写。

- [ ] **Step 2: 写对话框交互测试**

Mock `providerMigrationApi.preview/commit`，返回 Pi ready、WorkBuddy readyWithWarnings、Gemini blocked。渲染并断言：

- 18 个目标均出现，使用现有应用显示名和图标。
- 只有 Pi/WorkBuddy 可勾选；Gemini 显示阻塞原因且不能提交。
- WorkBuddy 未确认警告时，commit 请求不发出；勾选确认后发出，且 `acknowledgedWarnings` 含 preview 返回的 code。
- 单主模型目标显示 `<select>`；多模型目标显示复选框；CodeBuddy 不能选两个模型。
- commit 返回一成一败时显示逐项成功/失败，不显示单一“全部成功”。

- [ ] **Step 3: 实现 API 与不可变草稿状态**

打开对话框时对 18 个目标执行一次 preview。每个 target draft 保存 `selected/protocol/baseUrl/apiKey/models/addToLive/switchAfterAdd/acknowledgedWarnings`，更新时返回新对象，不原地修改。

点击“迁移”时先对选中目标重新 preview：若出现新阻塞或未确认警告，更新 UI 并停止；否则用最新 plan 的 warning codes 和用户草稿调用 commit。API Key 输入使用 password 类型，不写入 console、toast 或持久化 store。

- [ ] **Step 4: 实现目标行与结果区**

每行包含应用名、协议 `<select>`、URL 输入、可展开 Key 覆写、模型选择、警告确认和错误详情。“获取模型”复用 `fetchModelsForConfig`，按钮失败只在该行显示错误。底部提供“写入累加式应用配置”和“单活应用设为当前”两个默认关闭/开启状态，严格按 spec：累加写入默认开，单活切换默认关。

结果区按 app 显示 `created/switched/warnings/error`；有 `defaultRestoreFailed` 等警告时使用警告样式。

- [ ] **Step 5: 添加本任务的 i18n key**

在 8 个 locale 的 `providerMigration` 对象中至少覆盖：title、subtitle、sourceReadOnly、targets、protocol、baseUrl、apiKeyOverride、models、fetchModels、confirmWarnings、addToLive、switchAfterAdd、migrate、recheck、results、created、switched、partialSuccess、warnings、blocked、unsupported。警告/阻塞 code 使用 `providerMigration.warnings.<code>` 和 `providerMigration.issues.<code>`；缺失翻译不得直接显示 code 作为最终 UI。

- [ ] **Step 6: 运行前端测试、typecheck、Prettier**

Run:

```bash
pnpm test:unit -- tests/components/ProviderMigrationDialog.test.tsx
pnpm typecheck
pnpm exec prettier --check src/lib/api/providerMigration.ts src/components/providers/migration tests/components/ProviderMigrationDialog.test.tsx
```

Expected: PASS；必要时对相关文件运行 `prettier --write`。

---

### Task 6: 卡片入口、路由模式透传与缓存刷新

**Files:**

- Modify: `src/components/providers/ProviderCardActions.tsx`
- Modify: `src/components/providers/ProviderCard.tsx`
- Modify: `src/components/providers/ProviderList.tsx`
- Modify: `src/components/providers/mode/SwitchModePanel.tsx`
- Modify: `src/App.tsx`
- Create: `src/lib/query/providerMigrationCache.ts`
- Modify: `tests/components/ProviderCardActions.test.tsx`
- Modify: `tests/integration/App.test.tsx`
- Test: `tests/lib/providerMigrationCache.test.ts`

**Interfaces:**

- Consumes: `ProviderMigrationDialog` 和 `MigrationResult[]`。
- Produces:

```ts
export async function invalidateMigratedAppCaches(
  queryClient: QueryClient,
  apps: AppId[],
): Promise<void>;
```

- [ ] **Step 1: 写菜单与回调测试**

更新 `ProviderCardActions.test.tsx`：Claude 普通卡显示 `provider.migrateToApp`（实际 key 可归入 `providerMigration.entry`），点击调用 `onMigrate`；官方/托管卡不显示或禁用。更新 App/ProviderList mock，断言回调在普通列表和 `SwitchModePanel` 路由模式均透传。

- [ ] **Step 2: 实现入口链**

在“复制”旁加入“迁移到其他应用”。仅 `activeApp==="claude"` 且来源不是托管/OAuth 时传入回调；`App` 用 `useState<Provider | null>` 保存 source，并渲染 `ProviderMigrationDialog`。关闭时清理 source 和敏感草稿。

- [ ] **Step 3: 写缓存失效测试**

mock QueryClient 和 `providersApi.updateTrayMenu`，对 `["providers","pi"]`、`["providers","workbuddy"]` 等断言 `invalidateQueries` 被调用，并验证 Pi/Hermes/ZCode/OpenClaw 的现有专项 invalidator 被调用或等效 query key 被覆盖。

- [ ] **Step 4: 实现缓存刷新**

按结果中的 app 列表失效 `["providers", app]`、当前 live state/model owners 等相关查询；复用 `refreshAdditiveLiveState`、`invalidatePiProviderCaches`、`invalidateHermesProviderCaches`、`invalidateZcodeProviderCaches`、`invalidateOpenClaw` 相关现有函数。最后调用 `providersApi.updateTrayMenu()`；tray 失败只记录非敏感 warning，不改变迁移结果。

- [ ] **Step 5: 运行测试与 typecheck**

Run:

```bash
pnpm test:unit -- tests/components/ProviderCardActions.test.tsx tests/lib/providerMigrationCache.test.ts
pnpm typecheck
```

Expected: PASS。

---

### Task 7: 全量回归与手动验收

**Files:**

- Modify only if failures require: 上述任务文件、locale JSON、测试 fixture。
- 不修改 `CHANGELOG.md`。

- [ ] **Step 1: 运行前端全量门禁**

Run: `pnpm format:check && pnpm typecheck && pnpm test:unit`
Expected: 全部 PASS，locale parity 无缺键/重复键。

- [ ] **Step 2: 运行 Rust 门禁**

Run from `src-tauri`: `cargo fmt --check && cargo clippy -- -D warnings && cargo test`
Expected: PASS。若本机工具链无法执行，改用可用的 GNU check/clippy 并明确记录 `cargo test` 未运行及原因；不能把 CI 或历史结果当成本次验证。

- [ ] **Step 3: 按 spec 做真实磁盘手动冒烟**

在测试 HOME 或隔离环境验证：Claude→Pi 默认模型不变；Claude→WorkBuddy 补 OpenAI URL 和模型冲突；CodeBuddy 单模型；Codex 默认只入库、勾选后切换；多目标中一个坏配置导致部分失败。记录每个目标的实际结果，不使用真实账号 Key。

- [ ] **Step 4: 对照 spec 自审**

逐项检查 18 个目标、8 个 locale、源只读、警告确认、默认值保护、错误脱敏和无 schema migration。发现缺口时新增对应失败测试，再修复。

- [ ] **Step 5: 交付报告**

列出变更文件、测试命令与真实结果、未验证项和已知限制（尤其是需要补 OpenAI/Gemini 端点的协议错配目标）。只有用户明确要求时才创建 commit/PR。
