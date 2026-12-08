# Claude 供应商跨应用迁移 — 设计文档

- **日期：** 2026-12-07
- **状态：** Draft（等待用户审阅）
- **作者：** brainstorming session
- **设计路径：** `docs/superpowers/specs/2026-12-07-provider-cross-app-migration-design.md`

## 1. 概述

用户从 Claude Code 的一张供应商卡片发起“迁移到其他应用”，把该供应商的连接信息复制为一个或多个目标应用中的**独立新卡片**。原 Claude 卡片、Claude 当前供应商和 live 配置均不改变。

目标不是持续同步，也不是删除或移动原卡片，而是在用户切换 CLI 工具时，避免重复填写名称、URL、Key 和模型。第一版覆盖除 Claude Code 自身外的 **18 个可接收自定义 API 供应商的应用**，但不假设同一份 Anthropic 配置可以被所有应用直接使用。

参考 `F:\workspace\freellmapi-reference` 的 agent setup 思路：按应用生成配置、写入前预览、只维护自己的供应商条目、保留其他配置。但不照搬其“所有工具统一指向自家网关”的架构，也不引入其在线模型目录、`auto` 模型或 profile 体系。

## 2. 目标与非目标

### 2.1 目标

- Claude Code 普通 API 供应商可作为唯一来源。
- 一次选择多个目标应用；目标矩阵覆盖：
  `claude-desktop`、`codex`、`gemini`、`grokbuild`、`opencode`、`openclaw`、`hermes`、`pi`、`mcode`、`kimi`、`dsh`、`agy`、`omp`、`copilot`、`workbuddy`、`codebuddy`、`zcode`、`qoder`。
- 写入前显示每个目标的协议、URL、模型、将创建的卡片数、警告和阻塞项。
- 能自动映射的字段自动带出；协议或 URL 不兼容时，允许用户在对话框中修改目标 URL、协议、Key 和模型，而不是静默猜测。
- 目标卡片与源卡片之后完全独立，不建立持续同步关系。
- 默认不改变目标应用已有当前供应商或默认模型；单活应用只有用户明确勾选“迁移后设为当前供应商”才切换。
- 多目标写入逐项返回结果；一个目标失败不回滚或掩盖其他目标的成功。
- 不覆盖目标应用已有供应商、原生节点或属于其他卡片的模型 ID。

### 2.2 非目标

- 不批量迁移全部 Claude 卡片；第一版一次只迁移一张。
- 不迁移 MCP、Skills、提示词、会话、用量脚本、自定义端点、故障转移队列、计费倍率、代理请求覆写、通用配置片段。
- 不迁移 Claude 官方登录、OAuth、Copilot/GitHub 账号及其他托管身份卡片。
- 不做双向同步、后续更新传播、迁移关系持久化或“再次迁移时更新旧副本”。
- 不扩展 CC Switch 本地代理去支持 Pi/WorkBuddy 等新应用，不采用统一本地网关方案。
- 不自动请求上游 `/models`；只有用户点击“获取模型”时才发起请求。
- 不新增数据库表，不提升 schema 版本。

## 3. 已确认的决定

| 编号 | 决定                                                                                         |
| ---- | -------------------------------------------------------------------------------------------- |
| D1   | 采用方案 A：提取并转换连接信息，生成目标应用自己的独立卡片；不采用本地网关或扩展统一供应商。 |
| D2   | 原 Claude 卡片保留，不删除、不移除、不修改源 live 配置。                                     |
| D3   | 目的是换工具时沿用同一家服务，不是多应用持续共享。                                           |
| D4   | 第一版同时支持上述 18 个目标，而不是只做 Pi/WorkBuddy。                                      |
| D5   | 累加式目标默认写入供应商列表，但不得抢占已有默认模型；用户可选择只保存卡片。                 |
| D6   | 单活式目标默认只入库，不切换；提供逐目标或统一的“迁移后设为当前供应商”勾选项，默认关闭。     |
| D7   | 协议不兼容时走“预检 + 用户补全”，不做 host/path 的激进猜测。                                 |
| D8   | 未切换时保护已有默认 provider/model；用户明确切换后以新卡和首选模型为准，不恢复旧默认。      |
| D9   | 不确定但可使用的 URL/协议属于“必须确认的警告”，不是只能靠修改字段解除的硬阻塞。              |
| D10  | 单主模型目标只迁移用户选中的一个模型，不静默截断多模型列表；Claude Desktop 按角色映射。      |
| D11  | 第一版不复制未替换的动态 Key/URL 表达式，避免跨应用执行命令或误用不同的变量展开规则。        |

## 4. 方案比较

### 选择：配置投影与预检

从源卡片提取规范化连接信息，通过每个目标应用的适配器生成原生 `settingsConfig`，复用现有供应商校验、ID 规则和落库路径。

- 优点：目标配置可脱离 CC Switch 独立使用；无新的运行时依赖；风险局限在新增转换层。
- 代价：不同目标仍需适配；Anthropic-only 服务迁移到 Gemini/WorkBuddy/CodeBuddy 等目标时需要补 URL、Key 或模型。

### 未选：本地代理网关

目标统一指向 CC Switch，由代理完成协议转换和故障转移。该方案需要把 Pi/WorkBuddy 等纳入代理路由、端口生命周期和认证体系，超出本次“复制供应商”的范围。

### 未选：扩展统一供应商

现有 Universal Provider 只有 Claude/Codex/Gemini，且定位是持续同步。扩展到 18 个应用会引入长期映射、更新传播和删除语义，不适合一次性迁移。

## 5. 用户流程与界面

### 5.1 入口

仅在 `activeApp === "claude"` 的普通供应商卡片“⋯”菜单中显示“迁移到其他应用”，位置在“复制”附近。官方/托管账号卡不显示，或以禁用项说明原因。

回调链：

`ProviderCardActions` → `ProviderCard` → `ProviderList` / `SortableProviderCard` → `App`；路由模式的 `SwitchModePanel` 也必须透传同一回调。

### 5.2 对话框

新增独立的 `ProviderMigrationDialog`，不要复用 `AddProviderDialog` 的“选择预设 → 编辑”流程，也不要伪造 `initialData` 进入编辑模式；现有表单会把它当成更新已有卡片。

文本示意：

```text
迁移「Kimi for Coding」                 原供应商和 Claude 当前配置保持不变

连接信息  https://api.example.com/anthropic   Anthropic Messages
模型      kimi-k3.1-pro, kimi-k2.7-code        [获取模型]

目标应用
┌────────────────────────────────────────────────────────────┐
│ ☑ Pi          Anthropic Messages  [URL]  2 个模型  可迁移   │
│ ☑ WorkBuddy   OpenAI Chat         [URL]  2 个模型  需确认   │
│ ☐ Gemini      Gemini Native       [URL]  1 个模型  缺少地址 │
│ ☐ CodeBuddy   OpenAI Chat         [URL]  1 个模型  仅支持一个│
│ ...                                                         │
└────────────────────────────────────────────────────────────┘

☑ 写入累加式应用的配置（不改变已有默认模型）
☐ 单活应用创建后切换为当前供应商（默认关闭）

[取消]                              [预检并迁移 2 个应用]
```

每个目标行展示：

- 应用图标、名称、协议选择。
- 可编辑 URL；需要不同凭据时可展开 API Key 覆写输入框，默认使用源 Key。
- 模型选择：`multiple` 目标可多选；`single-primary` 目标只允许选一个；Claude Desktop 显示模型角色映射摘要。
- 状态：`ready`、`readyWithWarnings`、`blocked`、`unsupported`。
- 警告：协议可能不匹配、URL 路径不确定、模型 ID 需确认、该目标会使用 CC Switch 现有路由、源自定义 Header 未携带等。存在警告时，目标行必须提供“我确认上述警告”勾选，提交时回传对应 warning code。
- 阻塞原因：缺少 URL/Key/模型、动态表达式未替换、协议不被目标支持、模型 ID 冲突、保留 ID 冲突、目标原生配置无法安全解析。阻塞项未解决前不能提交该目标。

“获取模型”是用户主动操作，复用 `fetch_models_for_config`，按目标 URL、Key 和协议请求；失败只显示错误，不清空用户已填模型。

### 5.3 结果

提交后显示逐应用结果：

- 成功：显示新卡片名称/ID；若选择切换且切换失败，明确显示“卡片已创建，但切换失败”；若有默认值恢复/初始化等警告，也要在该应用结果中展开。
- 失败：显示可操作的应用错误，不暴露 API Key。
- 部分成功：汇总“成功 N 个、失败 M 个”，不得只显示一个全局成功 toast。

关闭对话框后刷新所有已尝试应用的供应商查询、目标原生状态、模型归属和托盘菜单。

## 6. 源信息提取

新增后端规范化模型，例如 `MigratableProvider`：

```text
name, websiteUrl, icon, iconColor, notes
baseUrl, apiKey, sourceProtocol
models: [{ id, displayName?, roles[] }]
```

Claude Code 提取规则：

1. 从 `settingsConfig.env.ANTHROPIC_BASE_URL` 读取 URL。
2. 按 `meta.apiKeyField` 读取 `ANTHROPIC_AUTH_TOKEN` 或 `ANTHROPIC_API_KEY`；缺省优先前者。
3. `meta.apiFormat` 映射为 `anthropic`（缺省）、`openai_chat`、`openai_responses`、`gemini_native`。
4. 按固定顺序收集非空模型并按 ID 去重：
   `ANTHROPIC_MODEL`、`ANTHROPIC_DEFAULT_OPUS_MODEL`、`ANTHROPIC_DEFAULT_SONNET_MODEL`、`ANTHROPIC_DEFAULT_FABLE_MODEL`、`ANTHROPIC_DEFAULT_HAIKU_MODEL`、`ANTHROPIC_SMALL_FAST_MODEL`、`CLAUDE_CODE_SUBAGENT_MODEL`。
5. 对应的 `*_MODEL_NAME`（含 Opus/Sonnet/Fable/Haiku）可作为显示名；没有则使用模型 ID。
6. 不执行 Key/URL 中的命令或表达式，也不解析 `!command`。第一版对可识别的动态引用（`!command`、`${NAME}`、`$NAME`、`{env:...}`、`{file:...}` 等）采取保守策略：源值命中时作为硬阻塞，不自动复制；用户必须在目标行覆写为字面值。不得通过绕过 deep link 校验把这些值写入目标。若没有可复制的 Key 或检测到托管身份，同样阻止迁移。
7. 不复制源 `meta`。目标只写入自己需要的 `apiFormat`、`apiKeyField` 等字段，避免把 usage script、auth binding、路由覆写和代理设置带到另一应用。

## 7. 目标适配矩阵

现有 `deeplink/provider.rs::build_provider_from_request` 已覆盖除 CodeBuddy 外的 17 个目标，应抽取/复用其协议映射、默认值和 ID 规则，而不是在前端重写一套 JSON 模板。迁移服务可以构造规范化导入请求，再对多模型和目标特有字段做后处理。

| 目标             | 可用协议 | 迁移 special case                                                                                      |
| ---------------- | -------- | ------------------------------------------------------------------------------------------------------ |
| `claude-desktop` | A/C/R/G  | 保留 Claude 各模型角色语义；非 Claude-safe 名称或非 Anthropic 直连可能进入现有路由模式，必须显示提示。 |
| `codex`          | A/C/R    | 主模型；生成合法 TOML/auth 形状；非 Responses 上游依赖 CC Switch 现有路由，不谎称纯直连。              |
| `gemini`         | G        | 源不是 G 时必须补 Gemini 端点、Key 和模型。                                                            |
| `grokbuild`      | A/C/R    | 需要完整模型配置和正数 context window；复用现有 builder 默认值。                                       |
| `agy`            | G/C      | C 必须显式 endpoint；写入/切换走 Agy 现有服务路径。                                                    |
| `opencode`       | A/C/R/G  | 新 provider 必须有 npm/native definition；生成唯一 key；可多模型。                                     |
| `openclaw`       | A/C/R/G  | camelCase 原生节点；可多模型。                                                                         |
| `hermes`         | A/C/R    | 原生值为 `anthropic_messages/chat_completions/codex_responses`；保护已有默认 model/provider。          |
| `pi`             | A/C/R/G  | `models.json.providers` 节点；唯一 provider key；可多模型；不改 `defaultProvider/defaultModel`。       |
| `mcode`          | A/C/R    | ASCII provider key；至少一个模型。                                                                     |
| `kimi`           | A/C/R/G  | 正 context size；模型键加 `<providerId>/<model>` 前缀，节点内 provider 与 ID 一致；保护已有默认选择。  |
| `dsh`            | A/C/R    | 小写连字符 ID、保留字和 `--` 检查；可多 profile；保护已有默认。                                        |
| `omp`            | A/C/R/G  | 至少一个模型；沿用 Oh My Pi 的 `models.yml` 形状；不改默认。                                           |
| `copilot`        | A/C/R    | 自定义模型卡使用唯一 slug（≤64）和合法 provider 名；排除官方账号卡。                                   |
| `workbuddy`      | 仅 C     | `url` 是完整 Chat Completions endpoint；模型条目带 vendor/url/key；全局模型 ID 不可与其他卡重复。      |
| `codebuddy`      | 仅 C     | 一卡恰好一个模型，且卡 ID/模型 ID 遵守 CodeBuddy 规则；不支持一次选择多个模型。                        |
| `zcode`          | A/C/R    | 可多模型；维护 personalModelIds/modelOrder；唯一 key。                                                 |
| `qoder`          | A/C/R    | 合法 ID；必须有默认模型；URL 不得含 query/fragment/凭据；保护已有默认。                                |

协议缩写：`A=anthropic`、`C=openai_chat`、`R=openai_responses`、`G=gemini_native`。

### 7.1 URL 保守规则

- 目标支持源协议时，默认带入源 URL，并允许用户编辑。
- 只有目标明确要求完整 `/chat/completions` URL 且源值已经以该路径结尾时，才直接复用。
- 源 URL 是标准 `.../v1` 且目标为 WorkBuddy/CodeBuddy 的 OpenAI Chat 时，可补 `/chat/completions`。
- 其他协议变化、`/anthropic` 子路径、完整 `/v1/messages`、`/responses`、query/fragment 等情况不得自动裁剪或猜测；生成 `urlNeedsReview` 警告。用户可以修改 URL，也可以明确确认“原样使用”，不要求字段必须变 dirty。
- 不根据域名硬编码某家厂商的 OpenAI 地址；后续若要做同厂商 preset 匹配，应作为独立增强。

状态语义固定为两类：

- `blockingIssues`：缺少 URL/Key/模型、URL 非法、协议不支持、动态表达式未替换、ID/模型冲突等，未解决时禁止提交。
- `warnings`：URL 路径不确定、模型 ID 未验证、将使用现有路由、源 Header 未迁移等，不禁止提交，但目标请求必须携带本次计划返回的全部 warning code 作为 `acknowledgedWarnings`。后端提交时重新计算；若出现未确认的新警告，则拒绝该目标并要求刷新预检。

### 7.2 模型与冲突

- 每个适配器必须声明模型选择模式：`multiple`、`single-primary` 或 `claude-roles`。
  - `multiple`：OpenCode、OpenClaw、Hermes、Pi、MCode、Kimi、DSH、Omp、WorkBuddy、ZCode、Qoder；默认选中源卡片去重后的全部模型，可取消选择。
  - `single-primary`：Codex、Gemini、GrokBuild、Agy、Copilot、CodeBuddy；界面使用单选，默认选源的第一个模型，并明确提示“此目标第一版只写入一个主模型”。其余模型不会被静默丢弃或自动塞进未经验证的目录。
  - `claude-roles`：Claude Desktop；按源卡片的 primary/Opus/Sonnet/Fable/Haiku 角色写入对应字段，缺失角色保持缺失，不把所有角色粗暴合并成一个模型列表。
- 上述 `multiple` 分类以目标现有原生 schema 和校验确实支持多模型为前提；若实现核查发现某个应用只接受一个模型，应将该适配器降为 `single-primary` 并在计划中明确显示，不得为了保留全部模型而扩展目标原生格式。
- 模型 ID 是上游标识，**不得为避开冲突而自动改名**。
- 写入前查询目标现有 provider key、live provider ID 和 WorkBuddy 模型 owner。
- 冲突项默认取消勾选并标明归属卡片；全部模型冲突时目标不可提交。
- Qoder 等需要默认模型的多模型目标使用选中的第一个模型作为默认；CodeBuddy 同时遵守“一卡一模型”和卡 ID/模型 ID 规则。
- 预检无法完全消除文件锁和并发修改导致的写入竞争，最终仍以 `ProviderService::add*` 的原子写入和冲突检查为准。

### 7.3 ID 生成

从 deep link 导入流程抽取共享的 `new_provider_id` 规则：

- 普通应用：清洗后的名称 + 毫秒时间戳。
- OpenCode/MCode/Kimi/DSH/Omp/ZCode/Qoder：ASCII slug + UUID。
- Copilot：唯一、截断到 64 字符以内的合法 slug。
- CodeBuddy：使用其模型/供应商 ID 规则，不走普通名称时间戳。

提交时重新检查 ID 是否存在；若预检后发生冲突，返回该应用的错误，不覆盖已有行或原生节点。

## 8. 后端设计

### 8.1 新模块

建议新增：

- `src-tauri/src/provider_migration.rs`：规范化来源、请求/结果类型、协议与 URL 规则。
- `src-tauri/src/services/provider_migration.rs`：预检、ID/冲突检查、逐应用提交。
- `src-tauri/src/commands/provider_migration.rs`：Tauri IPC 命令。

尽量复用：

- `deeplink::provider::build_provider_from_request` / `ApiFormat::native_value`。
- `ProviderService::validate_provider_settings` 及各应用现有规范化逻辑。
- `ProviderService::add`、`add_without_switching`、`switch`。
- 现有 `pi_config`、`workbuddy_config`、`codebuddy_config`、`kimi_config`、`dsh_config` 等查询和原子写入函数。

### 8.2 IPC 形状

建议两个命令，命名遵循项目现有 Tauri 约定：

```text
preview_provider_migration(request) -> Vec<TargetMigrationPlan>
commit_provider_migration(request)  -> Vec<TargetMigrationResult>
```

请求包含：

```text
sourceApp = "claude"
sourceId
targets: [{
  app,
  protocol?,
  baseUrl?,
  apiKey?,          // 仅当用户逐目标覆写；不得出现在计划/日志/结果中
  models?,
  providerKey?,
  addToLive?,
  switchAfterAdd?,
  acknowledgedWarnings: string[]
}]
```

计划只返回非敏感预览字段：应用、支持状态、可选协议、最终 URL、模型、建议 provider ID、警告和阻塞项。**不要把完整 settingsConfig 或 API Key 回传前端。**

提交时重新提取源信息并重新校验，不能信任前端传来的完整原生配置。每个目标独立执行：

1. 构造目标 `Provider`。
2. 校验和冲突检查。
3. 单活应用默认调用 `add_without_switching`；只有 `switchAfterAdd=true` 才在卡片创建后调用现有 `switch`。
4. 累加应用按 `addToLive` 调用 `add(..., addToLive)`。
5. 默认值保护遵循下面的“切换与默认模型”规则。
6. 收集每个应用的成功、卡片 ID、警告或错误。

#### 切换与默认模型

- `addToLive=false`：只存卡片，不触碰任何 live 默认值。
- 未选择 `switchAfterAdd` 的单活应用，以及所有累加应用：迁移前记录已有默认 provider/model；若原本存在，add/enable 后必须恢复。恢复失败时，卡片仍算创建成功，但该目标结果必须带 `defaultRestoreFailed` 警告和具体原因，不能报告为完全成功，也不自动删除新卡。
- 若目标原本没有默认值、add/enable 却自行初始化了一个，保留该初始值并返回 `defaultInitialized` 警告；不得声称“默认值完全未变”。
- `switchAfterAdd=true` 是用户明确要求改变当前供应商：**不恢复旧 provider/model**。切换成功后，以新卡及其首选模型作为当前选择；若现有 switch 不会自动设置模型，则调用该目标已有的默认模型设置逻辑。
- 切换本身失败时，结果为“卡片已创建、切换失败”；若检测到当前配置已被部分修改，应尽力恢复迁移前的当前选择，恢复失败同样作为显著警告返回。

多目标不做跨文件分布式事务。写入前先完成全部可同步发现的阻塞校验，以减少部分成功；提交阶段允许部分成功并如实报告。

### 8.3 错误与日志

- 错误文案使用中英文双语后端错误或前端 i18n 映射，遵循现有 `AppError::localized` 模式。
- 所有 URL 日志继续使用 `url_for_log` / `redact_known_secrets`，不得记录 Key、Authorization 或完整敏感 settings。
- 源配置解析失败、托管身份、缺少 Key/URL、目标配置文件无法安全解析等错误必须可区分。

## 9. 前端设计

新增：

- `src/components/providers/migration/ProviderMigrationDialog.tsx`
- `src/components/providers/migration/TargetMigrationRow.tsx`
- `src/components/providers/migration/ModelMultiSelect.tsx`（优先复用现有模型选择组件）
- `src/lib/api/providerMigration.ts`
- `src/hooks/useProviderMigration.ts`
- 必要的纯函数与测试。

`App` 只保存 `migrationSource: Provider | null`，不把转换逻辑塞进 `App.tsx`。对话框自行管理目标草稿、预检、提交和结果状态。

现有 `useAddProviderMutation(activeApp)` 与当前应用绑定，不能直接循环用于多目标。迁移提交由后端完成，前端在完成后按返回的 `attemptedApps` 失效缓存；不要伪造当前 activeApp 的 mutation。若需要复用 ID 生成或缓存逻辑，应抽取公共函数，而不是让迁移 hook 依赖 `activeApp`。

所有用户可见文案加入现有 **8 个** locale 文件：`zh`、`zh-TW`、`en`、`ja`、`de`、`ko`、`ru`、`tr`。locale parity 测试必须通过。

## 10. 安全与数据保护

- 源卡片和源 live 文件在整个流程中只读；测试需比较迁移前后源 `settingsConfig` 与 live 文件。
- 不覆盖同名但不同 ID 的现有卡片；不覆盖其他所有者的模型。
- 不自动切换单活目标，除非用户明确勾选。
- 不执行从配置读取的 shell 命令。
- 不将 Key 放入 IPC 预览响应、前端日志、toast 或错误报告。
- 目标写入继续沿用各配置模块的原子写入、文件权限和并发 revision 检查。
- 迁移新增的是唯一 provider key/模型条目，不替换已有目标节点，因此不另建 `freellmapi` 式时间戳备份；用户选择“切换为当前供应商”时沿用现有 switch 的可回切能力。若某应用的现有 switch 不保留回切所需信息，应在实现该目标时单独指出，而不是在迁移层静默覆盖。

## 11. 测试与验收

### 11.1 Rust

- Claude 来源提取：AUTH_TOKEN/API_KEY、缺省协议、各模型角色去重、托管身份和缺失字段。
- 动态表达式：`!command`、`${NAME}`、`$NAME` 等被阻止，覆写为字面值后可继续，且任何路径都不执行表达式。
- 18 个目标的 builder 快照/往返测试，覆盖真实磁盘形状。
- URL：标准 `/v1`、完整 `/chat/completions`、`/anthropic`、`/v1/messages`、query/fragment 等保守规则。
- 警告确认：未回传 warning code、警告集合变化、用户确认原值和修改 URL 四种情况。
- ID：中文名称、空名称、保留字、长度、Unicode、冲突。
- WorkBuddy 模型归属冲突；CodeBuddy 单模型；Kimi namespace；Qoder 默认模型；Copilot 长度。
- 非累加应用 `add_without_switching` 不激活首卡；勾选切换才修改当前供应商。
- Hermes/Kimi/Qoder 等默认模型保护：未切换时恢复旧默认；切换后不恢复旧默认；恢复失败返回显著警告。
- 多目标部分成功、切换失败、错误脱敏。
- 源卡片和源 live 文件不变。

### 11.2 前端

- 菜单仅对 Claude 普通 API 卡出现，路由模式回调正常。
- 目标全选/多选、阻塞项、警告确认、URL/Key/模型编辑、获取模型和冲突禁用。
- 单主模型目标的单选、Claude Desktop 角色映射、CodeBuddy 单模型、累加/单活选项及默认关闭行为。
- 全部成功、部分成功、全部失败的结果展示。
- 提交后按应用刷新缓存；8 个 locale 键完整。

### 11.3 验收标准

1. 从一张 Claude API 卡可以选择任意 18 个目标并得到明确的可迁移/需补全/不支持状态。
2. 对兼容目标，不打开完整 JSON 编辑器即可创建并启用目标卡片。
3. 原 Claude 卡片和 live 配置在迁移前后完全不变。
4. 已存在的目标供应商和属于其他卡的模型 ID 不会被覆盖。
5. 默认不改变目标已有当前供应商和默认模型；用户明确选择切换时才改变。
6. 多目标结果逐项可见，部分成功不会被误报为全部成功。
7. `pnpm typecheck`、Prettier、Vitest、`cargo fmt --check`、`cargo clippy -- -D warnings`、`cargo test` 通过。
8. 新转换模块和关键冲突分支达到项目要求的测试覆盖；不新增数据库迁移。

### 11.4 手动冒烟

至少在 Windows 测试 HOME 下完成：

- Claude → Pi：Anthropic 节点写入，Pi 默认 provider/model 不变。
- Claude → WorkBuddy：需要 OpenAI Chat URL 时能补全，模型冲突有提示。
- Claude → CodeBuddy：只创建一个模型的卡片。
- Claude → Codex：默认只入库；勾选切换后才切换。
- 多目标中故意让一个目标配置文件损坏，确认其他目标成功且错误逐项显示。

## 12. 留给实现阶段的决定

- 每个目标最适合复用哪个现有 builder/校验函数，以及多模型后处理的最小改法。
- 默认模型保护在各应用内部的具体实现（恢复配置值、调用参数或保存前后快照）。
- 模型选择控件复用现有组件还是为紧凑表格做轻量封装。
- 迁移命令是否需要一次提交全部目标或按目标串行调用；无论 IPC 粒度如何，都必须保持逐项结果。

这些决定不得改变本文件已经确认的范围、安全默认值和源只读约束。
