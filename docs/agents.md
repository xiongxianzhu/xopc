# xopc · 让其他 AI 工具使用员工和长期记忆

不同客户端可以连接同一工作区。xopc 提供岗位定义、团队分工和笔记，实际回答由当前客户端生成。客户端是否能创建独立子 Agent、采用指定模型或执行工具，取决于它自己的能力与授权。此接口不会启动 xopc 的 ChatGPT 调度器。

## 从这里开始

1. 将 xopc 安装到固定目录。Mac 请先将应用拷贝到「应用程序」，不要直接从 DMG 生成配置。
2. 打开公司工作区。Mac 进入「设置 → 接入 AI 工具」，Windows 使用顶栏的「接入 AI 工具」。
3. 在扫描结果中找到客户端。先关闭待修改的工具，点「接入」，核对目标路径、工作区和选项。建议先选一个非敏感项目并保持只读。
4. 确认接入并重启目标客户端，核对六个只读工具。检测按钮测试本地助手握手，无法证明目标客户端已加载。未发现或格式不支持时选「手动配置」。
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

## 如何同步与撤销

- **原生员工**　勾选后为每名在职员工生成角色入口，名称形式为 `xopc-工作区标识-员工ID`。文件仅含精简描述和按 ID 查询的规则，不复制整库或全部岗位提示词。客户端实际可用的模型、权限、子 Agent 调度方式由其自身决定。
- **记忆共享**　接入同一目录的客户端直接查询同一份 Markdown。允许写入后，其他工具可在 `00-收件箱` 新建笔记。切回 xopc 时检查新增内容，已有草稿不会被覆盖。修改或删除已有笔记请手动刷新。没有跨设备云同步。
- **权限**　用户级配置可能影响客户端的其他项目。项目过滤仅作用于笔记搜索和读取，员工、团队、公司规则和绑定技能仍可读。换工作区前先在原工作区断开。手动配置需自行维护。
- **撤销**　点击断开，确认后重载客户端。xopc 用 `~/.xopc/clients/` 下的本机记录核对配置归属，只移除自己管理且未被修改的条目和角色文件。同名冲突、格式异常或文件已被修改时停止写入。多文件更新期间意外断电可能需要手动核对。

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
| `xopc_list_employees` | 返回在职员工和内置模板的 ID、姓名和岗位 |
| `xopc_get_employee` | 用 `id` 查岗位职责、绑定技能及公司规则 |
| `xopc_list_teams` | 列出团队、成员和负责人 |
| `xopc_get_team` | 用 `id` 取得团队、成员、技能和协作方式 |
| `xopc_search_memory` | `query` 搜索路径或正文，`limit` 默认为 10，最多 20 |
| `xopc_read_memory` | 按搜索返回的相对 `path` 读取 Markdown |
| `xopc_save_memory` | 开启 `--allow-write` 后才可用。传 `title` 和 `content`，只在 `00-收件箱/` 新建，不能覆盖已有文件 |

**请先核对访问范围。** 默认可读所选工作区内的 Markdown。项目过滤仅限制记忆的搜索与读取，包括同名首级目录及 `20-项目/<项目名>/`。不会限制公司规则、员工、技能与团队，写入仍在收件箱。公司任务原始 JSON、运行归档和凭据不属于工具接口。不要将敏感信息放在已授权的笔记或岗位中，客户端可能把内容发送给模型提供商。

每份配置绑定固定工作区。切换桌面端工作区或退出 xopc 不会撤销已导入的配置。要终止访问，请在接入中心断开或移除手动配置，并在目标客户端停止旧连接。
