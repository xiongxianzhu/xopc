using System;
using System.Buffers.Binary;
using System.Globalization;
using System.IO;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Storage;
using Windows.Storage.Pickers;
using Windows.Storage.Streams;

namespace XOpc;

public sealed partial class MainWindow
{
    private const int LogoEdge = 256;
    private const int MaxLogoLength = 524288;

    private static async void DisplayLogo(Grid host, string name, string encoded)
    {
        // Each request has its own detached image. Switching libraries removes
        // the old controls immediately, even when decoding is still in flight.
        host.Children.Clear();
        string text = name.Trim();
        var initial = Label(text.Length == 0 ? "?" : StringInfo.GetNextTextElement(text), host.Width * .48);
        initial.HorizontalAlignment = HorizontalAlignment.Center;
        initial.VerticalAlignment = VerticalAlignment.Center;
        initial.Style = Skin("LogoInitial");
        host.Children.Add(initial);
        if (string.IsNullOrEmpty(encoded) || encoded.Length > MaxLogoLength) return;
        var image = new Image { Stretch = Stretch.Uniform };
        host.Children.Add(image);
        try
        {
            byte[] bytes = Convert.FromBase64String(encoded);
            if (bytes.Length < 24 || BinaryPrimitives.ReadUInt32BigEndian(bytes.AsSpan(16, 4)) > 512 ||
                BinaryPrimitives.ReadUInt32BigEndian(bytes.AsSpan(20, 4)) > 512) return;
            using var stream = new InMemoryRandomAccessStream();
            using var writer = new DataWriter(stream);
            writer.WriteBytes(bytes);
            await writer.StoreAsync();
            writer.DetachStream();
            stream.Seek(0);
            var bitmap = new BitmapImage { DecodePixelWidth = LogoEdge };
            await bitmap.SetSourceAsync(stream);
            image.Source = bitmap;
            initial.Visibility = Visibility.Collapsed;
        }
        catch (Exception) { /* The first character remains visible for invalid images. */ }
    }

    private static async Task<string> EncodeLogo(StorageFile file)
    {
        using var input = await file.OpenReadAsync();
        var decoder = await BitmapDecoder.CreateAsync(input);
        var kind = decoder.DecoderInformation.CodecId;
        if (kind != BitmapDecoder.PngDecoderId && kind != BitmapDecoder.JpegDecoderId)
            throw new InvalidDataException("请选择 PNG 或 JPEG 图片。");

        // Fit the entire EXIF-oriented image; retain transparency and discard metadata.
        uint w = decoder.OrientedPixelWidth, h = decoder.OrientedPixelHeight;
        double scale = LogoEdge / (double)Math.Max(w, h);
        int width = Math.Max(1, (int)Math.Round(w * scale));
        int height = Math.Max(1, (int)Math.Round(h * scale));
        bool swapped = w != decoder.PixelWidth;
        var transform = new BitmapTransform
        {
            ScaledWidth = (uint)(swapped ? height : width),
            ScaledHeight = (uint)(swapped ? width : height),
            InterpolationMode = BitmapInterpolationMode.Fant
        };
        var pixels = await decoder.GetPixelDataAsync(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Straight,
            transform, ExifOrientationMode.RespectExifOrientation, ColorManagementMode.ColorManageToSRgb);
        var src = pixels.DetachPixelData();
        var square = new byte[LogoEdge * LogoEdge * 4];
        int x = (LogoEdge - width) / 2, y = (LogoEdge - height) / 2;
        for (int i = 0; i < height; i++)
            System.Buffer.BlockCopy(src, i * width * 4, square, ((i + y) * LogoEdge + x) * 4, width * 4);

        using var output = new InMemoryRandomAccessStream();
        var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, output);
        encoder.SetPixelData(BitmapPixelFormat.Bgra8, BitmapAlphaMode.Straight, LogoEdge, LogoEdge, 96, 96, square);
        await encoder.FlushAsync();
        if (output.Size > MaxLogoLength / 4 * 3) throw new InvalidDataException("图片压缩后仍过大。");
        output.Seek(0);
        using var reader = new DataReader(output);
        var bytes = new byte[(int)output.Size];
        await reader.LoadAsync((uint)bytes.Length);
        reader.ReadBytes(bytes);
        return Convert.ToBase64String(bytes);
    }

    private Task EditCompany()
    {
        var name = Field("公司名称", company.Company);
        var direction = Field("公司方向", company.Direction);
        var goal = Field("公司目标", company.Goal, true);
        var rules = Field("协作规则", company.Rules, true);
        var initial = (name.Text, direction.Text, goal.Text, rules.Text, company.Logo);
        string logo = company.Logo;
        bool picking = false;
        var preview = new Grid { Width = 92, Height = 92, CornerRadius = new CornerRadius(20),
            Style = Skin("Sheet"), HorizontalAlignment = HorizontalAlignment.Left };
        var status = Label("PNG 或 JPEG · 自动适配 256 × 256", 13);
        var choose = new Button { Content = "更换标志" };
        void Preview() => DisplayLogo(preview, name.Text, logo);
        var reset = ActionButton("恢复默认", () =>
        {
            logo = "";
            Preview();
            status.Text = "保存后使用公司名称首字。";
        });
        name.TextChanged += (_, _) => { if (logo.Length == 0) Preview(); };
        choose.Click += async (_, _) =>
        {
            if (picking) return;
            picking = true;
            choose.IsEnabled = reset.IsEnabled = false;
            try
            {
                var picker = new FileOpenPicker();
                foreach (var ext in new[] { ".png", ".jpg", ".jpeg" }) picker.FileTypeFilter.Add(ext);
                WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
                var file = await picker.PickSingleFileAsync();
                if (file == null) return;
                status.Text = "正在处理图片…";
                logo = await EncodeLogo(file);
                Preview();
                status.Text = "已生成预览，保存后生效。";
            }
            catch (Exception ex) { status.Text = "图片处理失败，请重试。" + ex.Message; }
            finally { picking = false; choose.IsEnabled = reset.IsEnabled = true; }
        };
        Preview();
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        actions.Children.Add(choose);
        actions.Children.Add(reset);
        return Form("公司资料", "保存", [preview, actions, status, name, direction, goal, rules],
            () => Write("company", new { company = name.Text, logo, direction = direction.Text, goal = goal.Text, rules = rules.Text }),
            processing: () => picking, dirty: () => initial != (name.Text, direction.Text, goal.Text, rules.Text, logo));
    }
}
