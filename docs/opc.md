# xopc · 公司与任务

[返回首页](../README.md) · [桌面架构](architecture.md)

每个库的公司数据保存在 `.xopc/company.json`。[公司模块](../core/src/opc.rs)在文件缺失时返回默认名称「xx公司」和版本 0。文件损坏或版本不兼容时停止操作，先备份再核对文件。

## 公司接口

```json
{
    "op": "opc",
    "root": "/tmp/vault",
    "action": "load",
    "version": 0
}
```

所有参数放在顶层。读取时忽略 `version`，写入时传入编辑所依据的整数版本。普通写入成功后版本加一，批量聘用按实际新增人数递增。后续请求使用返回的 `state.version`。

- **成功**　`state` 包含 `company`、`version`、`skills`、`employees`、`teams`、`tasks` 和 [内置模板](../core/templates.json) `templates`。
- **失败**　读取顶层 `error`。版本冲突时先保留草稿，再重载核对。

### 写入操作

| `action` | 附加字段 | 规则 |
| --- | --- | --- |
| `company` | `company`、`direction`、`goal`、`rules`、可选 `logo` | 名称非空。方向、目标和规则为字符串。省略标志保留原图，空字符串恢复默认 |
| `skill` | `id`、`name`、`prompt` | 兼容旧版工作区指令，不用于本机 Skill 导入或修改 |
| `employee` | `id`、`name`、`role`、`category`、`prompt`、`bio`、`skillIds`、`localSkillIds`、`avatar`、`model`、`toolModels`、`agentName`、`usePrefix` | 简介为字符串，技能引用为 ID 数组。聘用时复制模板名称、岗位、分类和提示词 |
| `hireTemplates` | `templateIds` | 非空的内置模板 ID 数组。按去除首尾空白的岗位名跳过已有在职员工的岗位。重复或无效 ID 会使整批失败。无新增时不写文件，版本不变 |
| `dismiss` | `id` | 解雇指定在职员工。仍属于团队或参与尚未提交的任务时拒绝写入，返回团队名或任务名 |
| `team` | `id`、`name`、`lead`、`members`、`duty`、`mode`、`workflow`、可选 `baselineTeam` | 成员 ID 不重复，负责人须在成员中。职责和工作流程为字符串 |
| `assign` | `title`、`brief`、`targetType`、`targetId`、`referenceIds`、`memoryPaths` | 目标为 `employee` 或 `team`。前者引用已验收任务 ID，后者引用工作区内的 Markdown 相对路径 |
| `deliver` | `id`、`employeeId`、`result` | 按任务 ID 和员工 ID 保存个人成果，状态保持 `assigned` |
| `submit` | `id`、`result` | 仅 `assigned` 可提交整单成果，转为 `submitted` |
| `accept` | `id`、`experience` | 仅 `submitted` 可验收，转为 `accepted` |

技能、员工和团队的 `id` 传 `""` 表示新建，编辑时传已有 ID。团队的协作模式见[岗位调度](#岗位调度)。

技能页通过[本机 Skill 接口](architecture.md#本机-skill)读取目录。`state.skills` 只包含原工作区技能和已绑定的正文快照。`skillIds` 表示员工的完整选择，`localSkillIds` 为其中这次需要从本机读取的 ID，不得重复。保存时按 ID 更新当前工作区的共享快照，所有绑定同一技能的员工后续派单使用更新后的内容。最后一名员工解绑或离职后，移除未引用的本机快照，不删除本机目录。加载工作区和读取 MCP 员工资料不触发本机目录读取。

员工与模板的 `category` 可取 `xdev`（软件研发）、`xdrama`（AI 漫剧）或 `general`（公司通用）。未指定时沿用已有的分类覆盖值，否则按岗位匹配模板，无匹配时归入公司通用。只读加载不会改写旧文件。仅当分类与岗位默认值不同时才保存该字段。修改分类不改变员工 ID、团队归属或任务分工。

快捷聘用使用 `employee` 和空 `id`。解雇后，员工从 `employees` 移除，已提交和已验收的任务保留交接快照。历史任务引用过该员工时，`state.dismissedEmployees` 保存员工 ID 到姓名的映射，空映射省略。旧版读取器无法识别该字段。重新聘用生成新 ID，不继承旧任务。

`agentName` 默认为空字符串，表示自动命名。`usePrefix` 默认为布尔值 `true`。编辑时省略字段保留原值。客户端 `clients` 的 `preview` 和 `apply` 使用同一个 `rolePrefix` 字符串，省略时默认 `xopc`，不含末尾分隔符。生成规则见[员工名称](agents.md#给员工设置-agent-名称)。写入非默认员工命名字段后需使用支持该功能的新版应用。

### 头像与模型

`avatar` 使用与公司标志相同的 PNG Base64 编码，省略保留，空串清除。头像不进入任务指令、原生员工配置或 MCP 员工详情。

`model` 为员工默认模型。`toolModels` 按[客户端 ID](agents.md#员工模型)设置覆盖值，TRAE CN 复用 `trae`。省略字典保留原设置，提交空对象清除全部覆盖项。工具键缺失或值为空时沿用员工默认值，`inherit` 表示忽略员工默认值。新派单按 `codex` 解析并冻结模型。以下示例使用占位模型 ID，需替换为当前账号可用的值。

```json
{
    "model": "default-model",
    "toolModels": {
        "codex": "code-model",
        "claude": "inherit",
        "gemini": "review-model"
    }
}
```

### 旧数据兼容

员工和逐人交接的 `model` 为字符串，缺失或为 `""` 时使用默认模型。旧团队缺少 `mode` 时默认 `lead`。旧任务缺少 `handoffs` 时按空数组读取。旧任务有完整员工 ID 但缺少任务模式时按 `parallel` 执行。缺少员工 ID 时拒绝自动执行，可手动提交整单成果。升级前备份工作区，写入新字段后使用支持这些字段的客户端。

### 团队编辑的版本冲突

编辑已有团队时，`baselineTeam` 携带打开表单时的完整团队快照，包括 `id`、`name`、`duty`、`mode`、`workflow`、`members` 和 `lead`。保存时若公司版本已增加，核心在写锁内对照快照、草稿与最新团队。

- 编辑期间新增委派成果，保存团队时保留新增任务。双方修改不同字段时合并，修改同一字段且结果相同时也可保存。
- 成员顺序和负责人作为一组比较。双方对同一组作出不同修改时拒绝保存，保留草稿。合并后仍检查在职状态、成员重复和负责人归属。
- 新建团队、缺少有效快照的旧请求及其他写入仍须版本匹配。不要仅替换版本号强行重试。

### 公司标志

客户端将本地 PNG 或 JPEG 转为缩略图。字段 `logo` 使用 PNG 的 Base64 字符串，不带数据 URI 前缀，最多 524288 个字符。客户端负责实际解码，核心仅检查 Base64、PNG 容器结构、尺寸与长度。标志与名称一同保存，不引用原文件。旧工作区没有标志时显示名称首字。

### 任务流转

| 任务来源 | 首次出现在 xopc 的时机 | 状态流转 |
| --- | --- | --- |
| 桌面端派单 | 用户执行 `assign` 后 | `assigned` 待执行 → `submit` → `submitted` 待验收 |
| [客户端自动委派](agents.md#自动记录委派成果) | 主会话核实员工交付并成功调用 `xopc_record_delegation` 后 | 直接创建为 `submitted` 待验收，执行期间没有对应的待执行记录 |

两条路径都由用户核对成果、填写或确认经验，再执行 `accept`。成功后任务转为 `accepted`（已验收），经验保存为 [Markdown 笔记](#验收中断恢复)。

桌面端派单时固定模式 `mode` 和负责人 ID `lead`，保存引用 `referenceIds`、整单指令 `instructions` 和逐人交接 `handoffs`。每项含 `employeeId`、`name`、`model`、`instructions`、`result` 五个字符串。岗位变更不改写已生成的指令。仅在待执行阶段可逐人手工保存成果，再汇总提交。

客户端在已验收经验中优先展示员工 ID 或目标团队 ID 匹配的任务。排序不会自动发送经验，用户选择后才通过 `referenceIds` 引用。

## 记录客户端委派成果

开启[自动记录委派成果](agents.md#自动记录委派成果)后，主会话通过 MCP 工具 `xopc_record_delegation` 追加一条待验收任务。所有字段均必填，不接受额外字段。

| 字段 | 约束 |
| --- | --- |
| `requestId` | 每次交付唯一，1 至 128 个 ASCII 字母、数字或 `._:-` 字符 |
| `title`、`brief`、`result` | 标题、需求摘要、交付与验证摘要，分别最多 160、4000、16000 字符 |
| `participants` | 1 至 32 位实际参与的在职员工，首位为主责。每项仅含 `employeeId` 和个人成果 `result`，分别最多 128、4000 字符，员工不得重复 |

[写入逻辑](../core/src/opc/delegation.rs)按工作区标识、客户端和 `requestId` 去重。首次成功返回 `taskId`、`status=submitted` 和 `created=true`。同一编号重试须保持内容和参与者顺序一致，返回原任务 ID、当前状态及 `created=false`，已验收任务不会重新打开。复用编号提交不同内容会失败。

## 岗位调度

[客户端委派模式](agents.md#自动委派)决定 AI 主会话何时调用原生员工。团队协作模式规定成员如何分工与交接。下文的桌面调度器只执行在 xopc 内发起的任务，切换委派模式不会启动桌面任务或改写团队成员。

`op=run` 按派单时的快照执行。每次请求均传工作区 `root`、任务 `id` 和 `action`。下例展示单人请求结构。`approved` 取自用户确认的冻结快照，必须逐字匹配当前任务的角色、顺序、模型与指令。`approved.staff[]` 缺少 `model` 时按空字符串核对。

```json
{
    "op": "run",
    "root": "/tmp/vault",
    "id": "t8",
    "action": "start",
    "version": 8,
    "approved": {
        "mode": "parallel",
        "lead": "e2",
        "staff": [
            {
                "employeeId": "e2",
                "name": "编辑",
                "model": "",
                "instructions": "核对产品简介中的版本说明。"
            }
        ]
    }
}
```

| `action` | 额外必填 | 行为 |
| --- | --- | --- |
| `start` | `version`、`approved` | 用当前公司版本启动 |
| `poll` | 无 | 查询该工作区内该任务的最新运行，无记录时返回 `{"run":null}` |
| `history` | 无 | 返回顶层 `history` 数组，按最新在前列出该任务已归档的完整运行快照 |
| `cancel` | `runId` | 取消指定运行 |
| `retry` | `version`、`runId`、`approved` | 保留成功成果，只重试失败、取消或阻塞的岗位 |

`lead` 先执行负责人，再并发执行其余成员。`sequence` 和 `custom` 按成员顺序逐个执行。`review` 由首位成员先执行，其他成员复核。`parallel` 同时最多执行 3 个岗位。

首次轮询不传 `runId`，随后传入本轮编号。重新打开应用后，`poll` 可读取最近归档的终态。失败或取消后仍可重试，重试会分配新编号。在线轮询核对工作区和任务快照，不匹配则返回空记录。原目录离线时，仅持有对应运行编号才能继续查询。

每个应用进程最多同时调度一个任务，每批最多 32 名员工、3 个并发槽位。每人有独立临时目录、输入和结果文件，独立运行 `codex exec --json`，仅临时模式追加 `--ephemeral`。顺序模式仅传上一岗位成果；并发模式不传其他人的成果。输入含交接内容、最终文本各限 128 KiB，单岗限时 600 秒。

### 历史与恢复

终态快照以明文原子写入 `.xopc/runs/<任务ID>/<运行ID>.json`，含岗位成果和最近 256 条事件。界面按新到旧读取最近 10 轮，不自动清理磁盘。归档只对原工作区和匹配的岗位快照有效，复制工作区后旧记录可能不显示。校验和用于发现损坏，不是加密或防篡改凭据。异常中断、手工执行和单次调用不会生成完整轮次。

模型 ID 最长 128 个 ASCII 字符，首字符为字母或数字，其余可包含 `._-:/`。不填时不传 `--model`。模型可用性由 CLI 和账号决定。桌面员工表单可设置默认值和各工具的覆盖值。编辑员工时省略 `model` 保留旧值，显式传空字符串会清除旧值。已派任务的交接快照不变。

### 运行结果

请求失败返回顶层 `error`。请求成功时检查 `run` 及各岗位状态，不能只看请求是否成功。

| 位置 | 字段 |
| --- | --- |
| `run` | `runId`、`taskId`、`mode`、`status`、`workers`、`events`、`finishedAt`、`archiveError` |
| `workers[]` | `employeeId`、`name`、`status`、`attempt`、`result`、`error`、`threadId`、`pid`、`model`、`inputTokens`、`outputTokens`、`cachedInputTokens` |
| `events[]` | `seq`、`at`、`employeeId`、`message` |

`attempt`、`pid`、`seq` 为整数。`at` 和 `finishedAt` 为 Unix 秒整数，未结束时 `finishedAt` 为 0。三项 Token 数仅统计该岗位本次尝试，整数表示用量，`null` 表示未知。缓存输入已计入输入，合计时只加输入和输出。其余标量为字符串。

运行和岗位状态取 `queued`、`running`、`succeeded`、`failed`、`cancelled` 或 `blocked`。事件只记录脱敏进度，不写入指令或成果原文。

若 `archiveError` 非空，请在关闭应用前保留成果，重开后可能只能查到较早记录。历史快照包含岗位成果，共享工作区前需检查敏感信息。确认失败事件、异常退出、无有效结果均按失败处理，不把半份文本传给后续岗位。

轮询时核对 `taskId` 和 `runId`，避免把新一轮成果归入旧任务视图。运行成功后仍须人工核对并采纳成果，再提交、验收。重试前先核实已完成的操作，避免重复执行。

## 会话关联与恢复

`op=dispatch`、`op=run` 的 `start` 和 `retry`、`op=opc` 的 `summarize` 接受布尔字段 `ephemeral`，省略时为 `false`。默认由本机 Codex 保留会话。传 `true` 时本次执行不建立可续聊的关联，已有会话、成果与运行归档不受影响。重新执行时新建会话，重试沿用已成功的成果，只为实际重跑的员工发起新调用。

单次执行要关联任务，需同时传 `root` 和任务 `id`。整单省略 `employeeId`，单岗位传 `single=true` 和对应的 `employeeId`。任务须为 `assigned`，`instructions` 必须与整单或相应岗位的快照一致。省略任务信息的独立调用不建立任务关联。单次执行和总结成功时，如取得持久会话编号，响应附带 `threadId`，关联失败时可另有 `sessionError`。调度通过 `workers[].threadId` 标识各岗位会话。会话编号本身不能证明执行成功。

查询时传 `op=sessions`、`root`、任务 `id`，返回按最新在前排列的 `sessions` 数组。每项包含 `threadId`、`title`、`employeeId` 和 `kind`。类型为 `task`、`employee` 或 `summary`，整单和总结的员工编号为空。标题由 xopc、任务编号、任务标题及员工姓名或「整单执行」「总结经验」组成。客户端能否同步名称和展示侧栏条目取决于本机版本。本机 Codex CLI 0.178.0-alpha.5 的 `thread/list` 默认只列交互式来源，查询 xopc 发起的会话需包含 `sourceKinds: ["exec"]`。侧栏未列出时，可从任务详情按编号打开。

关联明文保存在 `.xopc/sessions/<任务ID>-<身份摘要>.json`，不含对话正文。索引按工作区、公司目录和派单快照区分，采纳、提交和验收保留关联，复制工作区后旧索引可能不再匹配。仅凭运行历史或外部客户端的委派成果无法恢复会话。

界面使用有效 UUID 打开 [Codex 本地会话链接](https://learn.chatgpt.com/docs/app/commands) `codex://threads/<UUID>`。若系统无法处理链接，在保存原会话的环境中，切换到可信工作目录后执行 `codex resume -C . <UUID>`。这样即使原临时目录已清理，也能指定新的工作目录。手动续聊不会自动更新任务、验收结果或记忆。

## ChatGPT 单次调用

派单只创建任务。可复制指令手工执行，或调用独立的 [执行接口](../core/src/dispatch.rs)。整单调用省略 `single` 或传 `false`。单岗位调用传入对应交接指令和布尔值 `true`，要求只执行本岗位工作，禁止嵌套委派。单岗位可指定 `model`，省略或传空字符串使用默认模型。

```json
{
    "op": "dispatch",
    "single": true,
    "model": "",
    "instructions": "作为调研员，核对所附材料并列出待确认事项。"
}
```

`instructions` 非空，最多 128 KiB。指令通过标准输入交给 ChatGPT 本地执行器，可能发送至模型服务。发送前核对岗位、技能和引用经验中的敏感内容。

CLI 在临时目录以只读沙箱运行，超时为 600 秒。返回的 `result` 是草稿，需核对产物和实际参与者后另行提交。执行失败时检查 CLI 路径、登录和网络，可用 `XOPC_CODEX` 指定可执行文件绝对路径。

## 总结与引用记忆

`op=opc`、`action=summarize` 传 `root`、`version`、`id`，仅对待验收任务生效。确认后向本地执行器提供任务标题、要求、协作模式、总成果和已保存的个人成果。使用派单时负责人的模型配置，未指定时沿用执行器默认设置。返回 `result` 作为经验草稿，不推进公司版本，持久模式可写入会话索引。需核对后再通过 `accept` 验收。

派单的 `memoryPaths` 只接受当前工作区扫描到的 Markdown，不允许重复路径。所选文件在派单时读取并写入指令快照，可引用从其他设备拉取的经验。不会自动把全部记忆发送给模型。

## 验收中断恢复

核心先写经验 Markdown，再更新公司文件。普通工作区路径为 `20-项目/xopc/经验/<任务ID>.md`。Git 工作区在任务编号后附加由派单信息生成的短标识，降低不同设备任务编号冲突的风险。优先使用任务返回的 `experiencePath`。两次写入不具备共同原子性。中断后先重载任务。若仍为 `submitted`，使用原经验重试。已有笔记字节完全一致时可复用，内容不同则停止并人工核对。
