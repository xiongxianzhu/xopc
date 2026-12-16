# xopc · 桌面架构

[返回首页](../README.md) · [公司与任务](opc.md)

macOS 的 SwiftUI 通过 CXOpc 链接 `libxopc_core.a`。Windows 的 WinUI 3 通过 C# P/Invoke 调用 `xopc_core.dll`。界面管理目录、选择和草稿，[Rust 核心](../core/src/lib.rs)负责检索、写入及请求分发。

## C ABI

```c
char *xm_call(const char *request);
void xm_free(char *response);
```

一次同步调用传递一个以 NUL 结尾的 UTF-8 JSON 对象。请求由调用方持有。调用方复制返回文本后，用同一库的 `xm_free` 释放原指针一次。Swift 使用 `defer`，C# 使用 `IntPtr` 和 `finally`。空指针、无效响应或顶层 `error` 均表示失败。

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

## 运行时

[调度器](../core/src/scheduler.rs)读取已确认的岗位快照，按依赖关系分派执行线程。[进程管理](../core/src/runtime.rs)为每位员工启动独立 CLI，读取 JSONL 并按白名单生成事件。应用轮询[运行快照](opc.md#岗位调度)，不直接显示原始输出。临时目录隔离工作文件，所有员工仍共享当前系统用户的登录身份。

在仓库根目录构建 release 库后，可在 macOS 离线复验。调度测试用临时替身，不需要模型凭据。

```sh
cargo build --release --locked --manifest-path core/Cargo.toml
python3 scripts/test-scheduler.py -v
```
