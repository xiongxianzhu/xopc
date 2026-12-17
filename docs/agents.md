# xopc · 让其他 AI 工具使用员工和长期记忆

不同客户端可以连接同一工作区。xopc 提供岗位定义、团队分工和笔记，实际回答由当前客户端生成。客户端是否能创建独立子 Agent、采用指定模型或执行工具，取决于它自己的能力与授权。此接口不会启动 xopc 的 ChatGPT 调度器。

## 从这里开始

1. 将 xopc 安装到固定目录。Mac 请先将应用拷贝到「应用程序」，不要直接从 DMG 生成配置。
2. 打开公司工作区。Mac 进入「设置 → 接入 AI 工具」，Windows 使用顶栏的「接入 AI 工具」。
3. 在扫描结果中找到客户端。先关闭待修改的工具，点「接入」，核对目标路径、工作区和选项。建议先选一个非敏感项目并保持只读。
4. 确认接入并重启目标客户端，核对七个只读工具。检测按钮测试本地助手握手，无法证明目标客户端已加载。未发现或格式不支持时选「手动配置」。
5. 试用下面的示例。改动职责和记忆后重新调用即可看到最新内容。新增或改名员工后，点「同步」刷新原生角色入口。

> 调用 xopc_list_employees，找到产品经理，并用 xopc_get_employee 读取实际 ID 对应的职责和技能。搜索“验收”相关记忆，只阅读本次任务需要的笔记。按这个岗位的要求，为员工管理页面写出 5 条可操作的验收标准，附上引用笔记的相对路径。不要修改文件。

团队示例

> 使用 xopc_list_teams 和 xopc_get_team 读取内容编辑组。按成员职责和流程审阅这段介绍。如果当前客户端具备子 Agent 能力，请按成员分别委派；否则明确说明由单一助手完成，不虚构执行记录。

## 客户端支持范围

| 客户端 | 自动配置目标 | 原生员工 |
| --- | --- | --- |
| [ChatGPT 本地执行器](https://developers.openai.com/codex/mcp/) | 用户级 TOML 配置，按实际安装保留命令与路径 | [TOML 角色](https://developers.openai.com/codex/subagents/) |
| [Claude Code](https://code.claude.com/docs/en/mcp) | 用户级 JSON 配置 | [Markdown 子 Agent](https://code.claude.com/docs/en/sub-agents) |
| [Gemini CLI](https://geminicli.com/docs/tools/mcp-server/) | 用户目录下的 `.gemini/settings.json` | [Markdown 子 Agent](https://geminicli.com/docs/core/subagents/) |
| Grok Build | 兼容版本使用已有用户级 MCP 配置路径，确认前核对路径 | MCP |
| [Qoder](https://docs.qoder.com/cli/mcp-reference) | CLI 兼容的 `.qoder/settings.json`，IDE 是否加载需核实 | MCP |
| [TRAE / TRAE CN](https://docs.trae.cn/ide_add-mcp-servers) | 已存在的 `User/mcp.json`，其他布局手动导入 | MCP |
| [Antigravity](https://antigravity.google/docs/mcp/) | `.gemini/config/mcp_config.json` | MCP |
| [ZCode](https://zcode.z.ai/cn/docs/mcp-services) | `.zcode/cli/config.json` 的 `mcp.servers` | MCP |
| [WorkBuddy](https://www.workbuddy.cn/docs/workbuddy/Changelog) | 自动识别，手动配置。请先核对版本是否支持本地命令 | MCP 能力待实测 |
| [ChatGPT 网页](https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt) | 需另配远程 MCP 或 [安全隧道](https://developers.openai.com/api/docs/guides/secure-mcp-tunnels)，本版不开公网端口 | 不直接写入 |

自动扫描依据本机应用包及可执行文件，非标准路径的安装可能需要手动导入。已在 Mac 隔离环境验证 ChatGPT 本地工具发现和调用、Claude Code 服务连接及 MCP SDK 读写。其余客户端的实际加载、原生角色委派及 Windows 客户端仍待验证。

## 自动委派

在「接入 AI 工具」中为目标客户端选择「接入」或「同步」。有在职员工并勾选「同步为客户端原生员工」后，可选择以下模式。**新接入默认使用优先委派**。每个客户端独立保存选择，切换后需重新预览，确认目标路径、员工名单、记忆权限和规则后再同步。

| 模式 | 主会话如何处理任务 |
| --- | --- |
| 手动委派 | 只在你明确指定员工或岗位时调用。保留原生员工入口，不写入自动选人或组队规则。 |
| 智能委派 | 根据质量和效率判断是否分工，简单任务可直接处理。 |
| 优先委派 | 专业任务只要有匹配岗位就优先交给员工，不受任务大小影响。闲聊、简单问答或没有匹配岗位的任务可直接处理。 |
| 全面委派 | 除基础对话外，所有执行任务都先尝试分派。没有完全匹配的岗位时按能力拆分，确实无人能承接时说明原因并自行处理。 |

已接入的客户端按上次同步记录显示模式。旧版开启自动委派的连接对应「智能委派」，关闭的连接对应「手动委派」。升级后如需采用新默认值，请为各客户端选择「优先委派」并同步。

### 主会话如何调度

在三种自动模式下，可以直接描述任务，无需先输入员工名。点名员工或团队时按指定对象处理。要求独立完成、指定其他团队或已有委派安排时，主会话不会重复调度。

1. **核对名单**。主会话调用 `xopc_list_employees` 和 `xopc_list_teams`，逐次核对 `workspaceTag`，只选择在职员工。工作区不符、名单过期或工具不可用时，停止委派并说明原因。
2. **安排分工**。单一岗位直接交给对应员工。多个岗位优先匹配现有团队，通过 `xopc_get_team` 核对成员、负责人和协作顺序。没有合适团队时，从在职员工中临时组织协作。
3. **执行与交接**。主会话按员工 ID 找到原生子智能体，明确工作范围和验收条件。独立工作可并行，有依赖时先交接。员工只接收必要材料，不能再次委派。
4. **验收与汇报**。主会话核验成果，重要开发任务安排独立测试或审查，未通过时交回修正。最终汇报实际参与者、各自工作和未验证项。

例如，在优先委派下提出「给搜索框添加清除按钮」，若有前端工程师，主会话应优先委派。若同时要求修改搜索接口并回归测试，则优先匹配能覆盖前端、后端与测试的团队。

### 自动记录委派成果

ChatGPT 本地执行器和 Claude Code 可分别开启此功能，默认关闭。记录权限仅允许追加委派成果，记忆可保持只读。关闭后重新同步并重载客户端即可撤销此权限。

1. **开启记录**　在「接入 AI 工具」中勾选「同步为客户端原生员工」，选择智能、优先或全面委派。确认有在职员工后，勾选「自动记录委派成果」，重新预览并确认同步。
2. **提出需求**　重载客户端，在新会话中描述任务。主会话按所选模式分派工作，员工完成后交回成果。主会话核实并汇总，在最终答复前调用一次 `xopc_record_delegation`，将总成果和个人贡献合并为一条任务，主责员工排在首位。
3. **核对记录**　提交成功后，在 xopc 的「任务 → 待验收」中核对返回的 `taskId` 对应的任务。客户端无法保证模型一定调用工具。若提交结果不明，沿用原 `requestId` 和完整内容重试。
4. **验收并保留经验**　检查总成果和个人贡献，填写经验或点击「总结经验」生成草稿。核对后点击「验收并写入记忆」并确认。此时才会保存经验，后续派单时可引用。

仅提交必要摘要，不含原始对话、凭据或敏感信息。未委派、未完成或用户禁止记录时跳过，不补录历史任务。

### 同步与验证

| 客户端 | 默认用户级指令文件 |
| --- | --- |
| ChatGPT 本地执行器（Codex） | [`~/.codex/AGENTS.md`](https://developers.openai.com/codex/guides/agents-md/) |
| Claude Code | [`~/.claude/CLAUDE.md`](https://code.claude.com/docs/en/memory) |
| Gemini CLI | [`~/.gemini/GEMINI.md`](https://geminicli.com/docs/cli/gemini-md/) |

**用户级规则影响该客户端的所有项目。** 实际位置以预览为准。Codex 用户目录下存在非空 `AGENTS.override.md` 时，xopc 会停止启用并提示核对。已有其他调度规则时，先检查是否存在重复委派。

同步后重启客户端并新建会话，用上面的示例核对实际子智能体调用和交付结果。MCP 握手成功只能证明本地助手可连接。客户端缺少原生子智能体能力或权限时，主会话应如实说明。用户级指令只保存调度规则、工作区标识和员工 ID 对应的原生名称，不写入员工资料、技能正文或笔记内容。

切换到手动委派、关闭原生员工同步或清空在职名单后重新同步，都会移除受管指令段。断开连接也会移除该段。xopc 只维护 `<!-- xopc:start -->` 与 `<!-- xopc:end -->` 之间的内容，保留已有的 xteam 规则及其他文字。标记损坏、重复或受管段被手改时停止写入。

## 给员工设置 Agent 名称

在「员工」里编辑一名员工。「姓名」用于工作台显示，「Agent 名称」用于客户端调用和角色文件名。两者可以不同。

自动委派时，员工按同步规则在交接首行标明姓名、岗位和原生名称。Codex 子智能体面板的图案与标题由客户端显示，xopc 不写入未受支持的头像或中文昵称字段。

| 架构师的 Agent 名称 | 使用前缀 | Codex 文件名 |
| --- | --- | --- |
| 留空 | 开启，默认前缀 | `xopc-architect.toml` |
| `kongming` | 开启，前缀改为 `studio` | `studio-kongming.toml` |
| `kongming` | 关闭 | `kongming.toml` |

在「设置 → Agent 名称前缀」修改本机前缀，默认值为 `xopc`，连接用的短横线会自动补上。前缀限 1–20 个字符，自定义名称限 1–40 个字符。两者均使用小写英文字母、数字，词间可以加单个短横线。

留空时按内置岗位生成名称。同岗多人使用自动命名时会附加员工编号，如 `xopc-architect-e2`。未匹配内置岗位时用 `xopc-employee-e2` 这类名称。角色描述优先显示姓名和岗位，二者相同时只写一次。内置岗位附带简短职责，实际职责仍按员工 ID 查询。

保存后在「接入 AI 工具」里对需要更新的客户端点「同步」，核对新文件名和将移除的旧入口，再确认并重新加载客户端。若同名文件已被其他工具占用，请换个名称。旧版应用无法读取保存了自定义名称或关闭前缀的工作区，使用前请先备份并更新所有会打开它的 xopc 客户端。

## 如何同步与撤销

- **原生员工**　勾选后为每名在职员工生成角色入口。文件名去掉扩展名后与 `name` 一致。工作区标识和员工 ID 保留在查询规则里。改名不影响 MCP 服务名 `xopc`。客户端实际可用的模型、权限和调度方式由其自身决定。
- **记忆共享**　接入同一目录的客户端直接查询同一份 Markdown。用户新增的笔记可按授权范围直接发现。跨设备通过[手动 Git 同步](architecture.md#git-同步)复用。
- **权限**　用户级配置可能影响客户端的其他项目。项目过滤作用于笔记列表、搜索、读取和整理，员工、团队、公司规则和绑定技能仍可读。换工作区前先在原工作区断开。手动配置需自行维护。
- **撤销**　在原工作区的「接入 AI 工具」里点击目标客户端旁的「断开」，确认后重新打开目标客户端。xopc 根据 `~/.xopc/clients/` 下的本机接入记录核对工作区、服务配置和每个角色文件的内容摘要。自定义名称和无前缀的角色也按记录清理。

### 断开后仍看到旧员工

1. 先确认操作结果。「变更预览」中的写入清单表示准备同步的文件。断开成功后，请重新打开客户端并在新会话里检查。历史对话中的文字不会随断开消失。
2. 若已手动移除 MCP 服务或部分角色文件，保留接入记录，回到原工作区重新扫描并断开。断开时会跳过已缺失项，继续清理仍存在且校验通过的受管文件。
3. 若提示文件被修改，整次断开会停止。先将需要保留的修改备份到角色目录以外，核实归属后再移出对应文件，重新断开。服务配置与记录不符时也需先核对变更。
4. 若接入记录已经丢失，无法仅靠文件名判断归属。请逐个核对文件中的 `xopc_get_employee`、工作区标识和员工编号，避免按前缀批量删除其他工具或用户创建的角色。

## 员工模型

在「员工」编辑默认模型 ID。高级配置中的「沿用默认」使用员工默认值，「指定 ID」优先使用该工具的模型，「跟随主智能体」跳过员工默认值。空值表示不强制指定。可用模型取决于客户端、账号和供应商。指定无效 ID 可能导致该客户端报错，xopc 不会擅自换用另一个计费模型。

| 工具 | `--client` | 生效方式 |
| --- | --- | --- |
| ChatGPT 本地执行器 | `codex` | [Codex 自定义角色](https://developers.openai.com/codex/subagents/)写入 TOML 的 `model`，跟随时省略。显式启动参数和客户端默认配置也可能影响最终模型 |
| Claude Code | `claude` | [原生子智能体](https://code.claude.com/docs/en/sub-agents#choose-a-model)使用 Markdown 文件头中的 `model`，支持 `inherit` |
| Gemini CLI | `gemini` | [原生子智能体](https://geminicli.com/docs/core/subagents/)使用 Markdown 文件头中的 `model`，支持 `inherit` |
| Grok Build、TRAE、WorkBuddy、ZCode、Qoder、Antigravity | `cursor`、`trae`、`workbuddy`、`zcode`、`qoder`、`antigravity` | 当前接入方式仅通过 MCP 提供偏好，工具不支持时使用主智能体或客户端默认值。WorkBuddy 需手动配置 |

TRAE CN 与 TRAE 共用 `trae` 设置。手动配置时选择具体工具，通用配置未带 `--client` 时使用员工默认值。MCP 只返回当前工具解析出的 `model`，不返回头像或其他工具的配置。

## 长期记忆

默认只读。打开「允许整理已有记忆」并确认自动接入或同步时，桌面应用会先补建缺失的 `用户偏好.md`、`项目决策.md`、`员工经验.md`、`团队经验.md`。未选择项目时位于 `40-共享资源/xopc/`，指定项目时位于 `20-项目/<项目名>/xopc/`。已存在的文件不会被初始化覆盖，断开连接不会移除这些笔记。手动接入请自行准备笔记。

1. 你可以在授权目录中手动添加 UTF-8 Markdown 文件。每次列出和搜索都会重新扫描，无需为每份文件注册工具。
2. 明确说「记住」或「整理记忆」时，主会话应选择合适的主题，先读全文，保留来源和无关段落，合并重复项。找不到合适文件时由用户新建。
3. 智能体提交读取时返回的 `revision` 和整理后的完整正文。文件变动后旧版本失效，需要重新读取并合并。只有 `updated=true` 才表示写入完成。xopc 中若仍显示旧内容，请保存草稿后刷新。

整理权限授予当前客户端。「仅主会话」「明确要求才写入」是给智能体的行为规则，MCP 无法证明请求由哪个会话发出。是否按自然语言请求调用工具由客户端决定。该接口不提供新建、删除或 Git 推送工具，也不限制客户端通过其他渠道取得的文件权限。原 `--allow-write` 降为只读，需重新配置并授权 `--allow-edit`。

## 配置示例

以下仅展示格式。建议直接复制桌面端生成的绝对路径。Mac 安装位置或工作区变更后需要重新生成配置。Windows 选择与 `xopc.exe` 同目录的 `xopc-mcp.exe`。

```toml
[mcp_servers.xopc]
command = "/Applications/xopc.app/Contents/Helpers/xopc-mcp"
args = ["--workspace", "/Users/example/工作区", "--project", "xopc"]
```

```json
{
    "mcpServers": {
        "xopc": {
            "command": "/Applications/xopc.app/Contents/Helpers/xopc-mcp",
            "args": ["--workspace", "/Users/example/工作区", "--project", "xopc"]
        }
    }
}
```

## 工具与权限

| 工具 | 参数及返回 |
| --- | --- |
| `xopc_list_employees` | 返回在职员工和内置模板的 ID、姓名、岗位和业务分类 `category` |
| `xopc_get_employee` | 用 `id` 查业务分类、岗位职责、绑定技能及公司规则 |
| `xopc_list_teams` | 列出团队、成员和负责人 |
| `xopc_get_team` | 用 `id` 取得团队、成员、技能和协作方式 |
| `xopc_search_memory` | `query` 搜索路径或正文，`limit` 默认为 10，最多 20 |
| `xopc_read_memory` | 按搜索返回的相对 `path` 读取 Markdown |
| `xopc_list_memory` | 列出路径、标题和可编辑状态，`offset` 从 0 开始，每页最多 40 篇 |
| `xopc_record_delegation` | 需 `--allow-record-delegation`。传 `requestId`、`title`、`brief`、`result`、`participants`，返回 `taskId`、`status` 和 `created`。见[成果记录契约](opc.md#记录客户端委派成果) |
| `xopc_update_memory` | 仅在 `--allow-edit` 下可用。传原路径 `path`、同一连接中读取的 `revision` 和完整非空 `content`。单篇上限 128 KiB |

**请先核对访问范围。** 默认可读所选工作区内的 Markdown。项目过滤限制记忆的列出、搜索、读取和编辑，包括同名首级目录及 `20-项目/<项目名>/`。不会限制公司规则、员工、技能与团队。AGENTS.md、AGENTS.override.md、CLAUDE.md、GEMINI.md 和 SKILL.md 不可通过记忆工具编辑。公司任务原始 JSON、运行归档和凭据不属于工具接口。不要将敏感信息放在已授权的笔记或岗位中，客户端可能把内容发送给模型提供商。

每份配置绑定固定工作区。切换桌面端工作区或退出 xopc 不会撤销已导入的配置。要终止访问，请在接入中心断开或移除手动配置，并在目标客户端停止旧连接。
