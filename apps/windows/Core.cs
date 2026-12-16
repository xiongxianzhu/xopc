using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Threading.Tasks;

namespace XOpc;

internal record Note(string Path, string Content, string Project);
internal static class Core
{
    [DllImport("xopc_core.dll", CallingConvention = CallingConvention.Cdecl)]
    private static extern IntPtr xm_call([MarshalAs(UnmanagedType.LPUTF8Str)] string request);
    [DllImport("xopc_core.dll", CallingConvention = CallingConvention.Cdecl)]
    private static extern void xm_free(IntPtr response);

    // Normalize only first-party legacy status prose, never prompts, paths,
    // model names, configuration previews, task results or employee content.
    internal static string DisplayStatus(string? text) =>
        Regex.Replace(text ?? "", @"(?i)(?<![a-z0-9_./\\-])codex(?: CLI)?(?![a-z0-9_./\\-])", "ChatGPT");

    private static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web);
    internal static async Task<T> Call<T>(object request, string field = "notes") where T : class =>
        await Read<T>(request, field) ?? throw new IOException("无效响应");

    // A successful poll may have no in-process run for this task.
    internal static Task<T?> Read<T>(object request, string? field) where T : class =>
        Task.Run(() =>
        {
            var ptr = xm_call(JsonSerializer.Serialize(request, Json));
            if (ptr == IntPtr.Zero) throw new IOException("记忆服务未响应");
            string? response;
            try { response = Marshal.PtrToStringUTF8(ptr); }
            finally { xm_free(ptr); }
            using var doc = JsonDocument.Parse(response ?? "{}");
            var root = doc.RootElement;
            if (root.TryGetProperty("error", out var error)) throw new IOException(DisplayStatus(error.GetString()));
            return (field == null ? root : root.GetProperty(field)).Deserialize<T>(Json);
        });
}
