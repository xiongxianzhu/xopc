# xopc · 公司与任务

[返回首页](../README.md) · [桌面架构](architecture.md)

每个库的公司数据保存在 `.xopc/company.json`。[公司模块](../core/src/opc.rs)在文件缺失时返回默认名称「xx公司」和版本 0。文件损坏或版本不兼容时停止操作，先备份再核对文件。

## 0.5.0 公司接口

```json
{
    "op": "opc",
    "root": "/tmp/vault",
    "action": "load",
    "version": 0
}
```

所有参数放在顶层。读取时忽略 `version`，写入时传入最新整数版本，成功后加一。

- **成功**　`state` 包含 `company`、`version`、`skills`、`employees`、`teams`、`tasks` 和 [内置模板](../core/templates.json) `templates`。
- **失败**　读取顶层 `error`。版本冲突时先保留草稿，再重载核对。

### 写入操作

| `action` | 附加字段 | 规则 |
| --- | --- | --- |
| `company` | `company`、`direction`、`goal`、`rules`、可选 `logo` | 名称非空。方向、目标和规则为字符串。省略标志保留原图，空字符串恢复默认 |
| `skill` | `id`、`name`、`prompt` | 保存技能指令，不安装插件或授予工具权限 |
| `employee` | `id`、`name`、`role`、`prompt`、`bio`、`skillIds`、`model` | 简介为字符串，技能引用为 ID 数组。聘用时复制模板名称、岗位和提示词 |
| `team` | `id`、`name`、`lead`、`members`、`duty`、`mode`、`workflow` | 成员 ID 不重复，负责人须在成员中。职责和工作流程为字符串 |
| `assign` | `title`、`brief`、`targetType`、`targetId`、`referenceIds` | 目标为 `employee` 或 `team`，引用数组只填已验收任务 ID |
| `deliver` | `id`、`employeeId`、`result` | 按任务 ID 和员工 ID 保存个人成果，状态保持 `assigned` |
| `submit` | `id`、`result` | 仅 `assigned` 可提交整单成果，转为 `submitted` |
| `accept` | `id`、`experience` | 仅 `submitted` 可验收，转为 `accepted` |

技能、员工和团队的 `id` 传 `""` 表示新建，编辑时传已有 ID。团队的协作模式见[岗位调度](#岗位调度)。

### 旧数据兼容

员工和逐人交接的 `model` 为字符串，缺失或为 `""` 时使用默认模型。旧团队缺少 `mode` 时默认 `lead`。旧任务缺少 `handoffs` 时按空数组读取。旧任务有完整员工 ID 但缺少任务模式时按 `parallel` 执行。缺少员工 ID 时拒绝自动执行，可手动提交整单成果。升级前备份工作区，写入新字段后使用 0.5.0 或更新版本。

### 公司标志

客户端将本地 PNG 或 JPEG 转为缩略图。字段 `logo` 使用 PNG 的 Base64 字符串，不带数据 URI 前缀，最多 524288 个字符。客户端负责实际解码，核心仅检查 Base64、PNG 容器结构、尺寸与长度。标志与名称一同保存，不引用原文件。旧工作区没有标志时显示名称首字。

### 任务流转

`assigned` 待执行 → `submitted` 待验收 → `accepted` 已验收。

派单时固定模式 `mode` 和负责人 ID `lead`，保存引用 `referenceIds`、整单指令 `instructions` 和逐人交接 `handoffs`。每项含 `employeeId`、`name`、`model`、`instructions`、`result` 五个字符串。岗位变更不改写已生成的指令。仅在待执行阶段可逐人手工保存成果，再汇总提交。

客户端在已验收经验中优先展示员工 ID 或目标团队 ID 匹配的任务。排序不会自动发送经验，用户选择后才通过 `referenceIds` 引用。

## 岗位调度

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

每个应用进程最多同时调度一个任务，每批最多 32 名员工、3 个并发槽位。每人有独立临时目录、输入和结果文件，独立运行 `codex exec --json --ephemeral`。顺序模式仅传上一岗位成果；并发模式不传其他人的成果。输入含交接内容、最终文本各限 128 KiB，单岗限时 600 秒。

### 历史与恢复

终态快照以明文原子写入 `.xopc/runs/<任务ID>/<运行ID>.json`，含岗位成果和最近 256 条事件。界面按新到旧读取最近 10 轮，不自动清理磁盘。归档只对原工作区和匹配的岗位快照有效，复制工作区后旧记录可能不显示。校验和用于发现损坏，不是加密或防篡改凭据。异常中断、手工执行和单次调用不会生成完整轮次。

模型 ID 最长 128 个 ASCII 字符，首字符为字母或数字，其余可包含 `._-:/`。不填时不传 `--model`。模型可用性由 CLI 和账号决定。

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

## 验收中断恢复

核心先写 `20-项目/xopc/经验/<任务ID>.md`，再更新公司文件。两次写入不具备共同原子性。中断后先重载任务。若仍为 `submitted`，使用原经验重试。已有笔记字节完全一致时可复用，内容不同则停止并人工核对。
