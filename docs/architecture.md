# xopc · 桌面架构

[返回首页](../README.md) · [公司与任务](opc.md)

macOS 的 SwiftUI 通过 CXOpc 链接 `libxopc_core.a`。Windows 的 WinUI 3 通过 C# P/Invoke 调用 `xopc_core.dll`。界面管理目录、选择和草稿，[Rust 核心](../core/src/lib.rs)负责检索、写入及请求分发。

## C ABI

```c
char *xm_call(const char *request);
void xm_free(char *response);
```

一次同步调用传递一个以 NUL 结尾的 UTF-8 JSON 对象。请求由调用方持有。调用方复制返回文本后，用同一库的 `xm_free` 释放原指针一次。Swift 使用 `defer`，C# 使用 `IntPtr` 和 `finally`。空指针、无效响应或顶层 `error` 均表示失败。

## 本机 Skill

[技能模块](../core/src/skills.rs)按当前系统用户定位 `~/.agents/skills/`，不接受工作区指定的安装目录。以下请求使用桌面端 C ABI。

| `op` | `action` | 请求参数 | 返回字段 |
| --- | --- | --- | --- |
| `skills` | `list` | 无 | `directory`、`skills` |
| `skills` | `import` | `path` 为本机目录或 ZIP 的绝对路径 | `directory`、更新后的 `skills` 和导入名称数组 `imported` |

列表项含 `id`、`name`、`description`。ID 为 `local:<一级目录名>`。扫描只读取各一级目录下的 `SKILL.md`，要求 UTF-8、非空正文及含名称和描述的 YAML 文件头。无效项跳过，技能库不存在时返回空列表。

[导入逻辑](../core/src/skills/import.rs)先在技能库内暂存副本，识别含 `SKILL.md` 的目录后停止向该目录内部寻找其他包。ZIP 根部直接包含入口文件时使用 ZIP 文件名去掉扩展名作为目录名。单次导入最多 128 MiB、4096 项、32 层目录，单个 `SKILL.md` 最大 1 MiB。不接受路径越界、符号链接、特殊文件或已有的目标目录。

## Markdown 操作

每个请求都要传 `op`。搜索使用客户端传入的完整笔记列表，扫描和保存直接访问工作区。

| `op` | 必传字段 | 返回字段 |
| --- | --- | --- |
| `load` | `root` | `notes` |
| `search` | `notes`、`query`、`project` | `notes` |
| `save` | `root`、`path`、`content`、`original` | `note` |

单篇笔记含 `path`、`content`、`project`。路径相对库根目录，使用 `/` 分隔。扫描递归读取 UTF-8 Markdown，跳过点开头的条目、符号链接和 Windows 重解析点。

搜索在传入的笔记列表中匹配路径或正文，忽略大小写。空关键词匹配所有内容。项目名精确匹配，默认取首级目录，`20-项目/A/记录.md` 取 `A`。`project` 为 `null` 时不限项目，为 `""` 时只查根目录。

```json
{
    "op": "save",
    "root": "/tmp/vault",
    "path": "A/记录.md",
    "content": "第一条记录",
    "original": null
}
```

`original` 为 `null` 时只新建，为 `""` 时编辑原本为空的文件。编辑须传打开时的完整原文，保持原路径。核心先写同目录临时文件，再核对源文件字节并替换。发生冲突时先复制草稿，再重新加载比对。外部编辑器仍可在核对与替换之间写入。

## Git 同步

[Git 模块](../core/src/memory_git.rs)使用本机 Git 和专用记忆仓库。桌面端调用 `op=memoryGit`，传工作区根目录 `root` 和以下操作。

| `action` | 行为 |
| --- | --- |
| `status` | 只读本地状态，返回 `initialized`、`branch`、脱敏的 `remote`、待提交的 `files`、`ahead`、`behind` 和确认用的 `token`。领先和落后基于上次获取的远端状态 |
| `init` | 传 `remoteUrl`，初始化仓库或为已有仓库添加缺失的 origin。不会覆盖已设置的远端 |
| `pull` | 获取远端分支并尝试快进。新空库首次拉取使用远端默认分支。不会自动合并分叉 |
| `push` | 提交已核对的 Markdown 变更并推送当前分支，包含尚未推送的本地提交。推送失败时本地提交可能已保留，请刷新后核对 |

变更操作必须传入刚确认的 `token`。使用不含密码或令牌的 HTTPS 或 SSH 地址。请事先配置系统凭据或 SSH 信任。Git 进程不接受交互式凭据输入，也不继承个人 Git 重写规则。提交身份为 `xopc <xopc@localhost>`。

工作区必须是独立仓库根目录。只同步可见的 Markdown 文件，不上传 `.xopc/`、本机技能库和客户端配置。仓库含非记忆文件历史、链接、子模块、未完成合并或已有暂存内容时，可能需要在外部 Git 工具中处理。已有远端根目录的 `.gitignore` 可以保留。首次拉取前避免在新设备生成同名笔记。同步会包含文件变更和已提交的历史内容，使用私有库并核对访问权限。

## 客户端自动调度

桌面端按客户端保存[委派模式](agents.md#自动委派)。ChatGPT 本地执行器、Claude Code 和 Gemini CLI 可以同步原生员工和用户级指令。仅支持 MCP 的接入只提供工具，不向其他产品的配置目录写入角色或规则。

1. **读取配置**　`op=clients`、`action=scan` 读取用户目录下的 `.xopc/clients/<id>.json`。支持原生员工的新客户端默认 `preferred`。旧记录有受管指令段时回读为 `smart`，无受管段时为 `manual`。不支持原生员工时返回 `null`。
2. **生成预览**　`preview` 在启用原生同步时读取 `delegationMode`。可选值为 `manual`、`smart`、`preferred`、`full`。未传该字段时兼容旧 `autoDelegate`，`true` 对应智能，`false` 对应手动。两字段均省略时默认优先。手动模式保留点名用的员工文件，清除已有的受管调度段。其他模式按在职名单生成角色与策略。记忆授权由 `editable` 独立控制。
3. **确认同步**　`apply` 重新计算变更，核对预览令牌、员工文件与受管段，验证 MCP 助手握手和工作区身份，再提交配置。切换模式必须重新预览。用户自行修改受管内容时停止写入。撤销连接仅清理 xopc 管理的内容。
4. **会话分工**　客户端加载规则后，主会话按需查询在职员工与团队并核对 `workspaceTag`。按员工 ID 匹配原生角色，独立任务可并行，有依赖的任务先交接。主会话核验结果并如实报告实际分工。连接回执与握手只能证明同步状态，实际派单需要查看客户端的子智能体运行记录。
5. **记录交付**　`scan` 从受管 MCP 启动参数回读 `recordDelegation`。`preview` 和 `apply` 使用同名布尔字段，默认关闭，与 `editable` 独立。仅 `codex`、`claude` 在同步在职员工且启用自动委派时可开启。同步会追加 `--allow-record-delegation` 和主会话交付指令。[MCP 助手](../apps/mcp/src/tools.rs)核对客户端和工作区标识后提供[成果记录工具](opc.md#记录客户端委派成果)。主会话核实交付并成功调用工具后，核心将总成果与各员工的贡献合并为一条待验收任务。工具未调用时不会生成记录。
6. **人工验收**　桌面端刷新公司数据，在工作台和「任务 → 待验收」展示交付。用户核对结果并确认经验后，桌面端执行 [验收写入](opc.md#验收中断恢复)。此操作使用桌面端的工作区访问权限，无需授予 AI 客户端记忆编辑权限。

对应实现见[接入事务](../core/src/clients/mod.rs)、[角色与委派策略](../core/src/clients/roles.rs)和[用户指令维护](../core/src/clients/guide.rs)。

## 运行时

[调度器](../core/src/scheduler.rs)读取已确认的岗位快照，按依赖关系分派执行线程。[进程管理](../core/src/runtime.rs)为每位员工启动独立 CLI，读取 JSONL 并按白名单生成事件。应用轮询[运行快照](opc.md#岗位调度)，不直接显示原始输出。临时目录隔离工作文件，所有员工仍共享当前系统用户的登录身份。

[会话索引](../core/src/opc/sessions.rs)与运行归档分开维护。默认持久执行时，从每个 CLI 进程的 JSONL 中提取首个有效会话编号。绑定任务后，在写锁内复核工作区与派单快照，按编号去重并更新索引。释放写锁后，[命名模块](../core/src/thread_name.rs)通过本地 Codex app-server 调用 `thread/name/set`，失败时保留本地标题和关联，不另发模型请求。临时执行仍使用隔离目录和常规运行归档，但会传 `--ephemeral` 并跳过会话关联。详见[会话关联与恢复](opc.md#会话关联与恢复)。

在仓库根目录构建 release 库后，可在 macOS 离线复验。调度测试用临时替身，不需要模型凭据。

```sh
cargo build --release --locked --manifest-path core/Cargo.toml
python3 scripts/test-scheduler.py -v
```
