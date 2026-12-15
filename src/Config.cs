using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Web.Script.Serialization;

namespace MiyoRadial
{
    public class SliceConfig
    {
        public string Direction { get; set; }
        public string Label { get; set; }
        public string Icon { get; set; }
        public string Action { get; set; }
        public string Command { get; set; }
        public string AccentColor { get; set; }
    }

    public class AppConfig
    {
        public string TriggerMode { get; set; }
        public uint FnVkCode { get; set; }
        public uint FnScanCode { get; set; }
        public bool FnDetected { get; set; }
        public bool FirstRunDone { get; set; }
        public bool AutoStartConfigured { get; set; }
        public bool ShowToasts { get; set; }
        public string Theme { get; set; }
        public bool EnableSounds { get; set; }
        public bool SmartContextSlice { get; set; }
        public List<SliceConfig> Slices { get; set; }

        public AppConfig()
        {
            TriggerMode = "AltLeftClick";
            FnVkCode = 0;
            FnScanCode = 0;
            FnDetected = false;
            FirstRunDone = true;
            AutoStartConfigured = false;
            ShowToasts = true;
            Theme = "CyberNeon";
            EnableSounds = true;
            SmartContextSlice = true;
            Slices = new List<SliceConfig>();
        }
    }

    public static class ConfigManager
    {
        public static string ConfigPath
        {
            get { return Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "config.json"); }
        }

        public static AppConfig CreateDefault()
        {
            AppConfig cfg = new AppConfig();
            cfg.TriggerMode = "AltLeftClick";
            cfg.ShowToasts = true;
            cfg.FirstRunDone = true;
            cfg.AutoStartConfigured = false;
            cfg.Theme = "CyberNeon";
            cfg.EnableSounds = true;
            cfg.SmartContextSlice = true;
            cfg.Slices = new List<SliceConfig>
            {
                new SliceConfig
                {
                    Direction = "Top",
                    Label = "Copy Path",
                    Icon = "\uE8C8",
                    Action = "copy_path",
                    Command = "",
                    AccentColor = "#38BDF8"
                },
                new SliceConfig
                {
                    Direction = "Right",
                    Label = "PDF \u2192 Word",
                    Icon = "\uE8A5",
                    Action = "pdf_to_word",
                    Command = "",
                    AccentColor = "#60A5FA"
                },
                new SliceConfig
                {
                    Direction = "Bottom",
                    Label = "Nén ZIP",
                    Icon = "\uE8DE",
                    Action = "compress_zip",
                    Command = "",
                    AccentColor = "#34D399"
                },
                new SliceConfig
                {
                    Direction = "Left",
                    Label = "Thuộc tính",
                    Icon = "\uE946",
                    Action = "properties",
                    Command = "",
                    AccentColor = "#FBBF24"
                }
            };
            return cfg;
        }

        public static AppConfig Load()
        {
            try
            {
                if (!File.Exists(ConfigPath))
                {
                    AppConfig def = CreateDefault();
                    Save(def);
                    return def;
                }
                string json = File.ReadAllText(ConfigPath, Encoding.UTF8);
                JavaScriptSerializer ser = new JavaScriptSerializer();
                AppConfig cfg = ser.Deserialize<AppConfig>(json);
                if (cfg == null)
                {
                    return CreateDefault();
                }
                if (string.IsNullOrEmpty(cfg.TriggerMode))
                {
                    cfg.TriggerMode = "AltLeftClick";
                }
                if (string.IsNullOrEmpty(cfg.Theme))
                {
                    cfg.Theme = "CyberNeon";
                }
                if (cfg.Slices == null || cfg.Slices.Count == 0)
                {
                    cfg.Slices = CreateDefault().Slices;
                }
                return cfg;
            }
            catch
            {
                return CreateDefault();
            }
        }

        public static void Save(AppConfig cfg)
        {
            try
            {
                JavaScriptSerializer ser = new JavaScriptSerializer();
                string raw = ser.Serialize(cfg);
                string pretty = PrettyPrintJson(raw);
                File.WriteAllText(ConfigPath, pretty, new UTF8Encoding(true));
            }
            catch
            {
            }
        }

        private static string PrettyPrintJson(string json)
        {
            StringBuilder sb = new StringBuilder();
            int indent = 0;
            bool inQuotes = false;
            bool escaped = false;

            for (int i = 0; i < json.Length; i++)
            {
                char ch = json[i];
                if (escaped)
                {
                    sb.Append(ch);
                    escaped = false;
                    continue;
                }
                if (ch == '\\' && inQuotes)
                {
                    sb.Append(ch);
                    escaped = true;
                    continue;
                }
                if (ch == '"')
                {
                    inQuotes = !inQuotes;
                    sb.Append(ch);
                    continue;
                }
                if (inQuotes)
                {
                    sb.Append(ch);
                    continue;
                }

                if (ch == '{' || ch == '[')
                {
                    sb.Append(ch);
                    sb.AppendLine();
                    indent++;
                    AppendIndent(sb, indent);
                }
                else if (ch == '}' || ch == ']')
                {
                    sb.AppendLine();
                    indent--;
                    if (indent < 0) indent = 0;
                    AppendIndent(sb, indent);
                    sb.Append(ch);
                }
                else if (ch == ',')
                {
                    sb.Append(ch);
                    sb.AppendLine();
                    AppendIndent(sb, indent);
                }
                else if (ch == ':')
                {
                    sb.Append(": ");
                }
                else if (!char.IsWhiteSpace(ch))
                {
                    sb.Append(ch);
                }
            }
            return sb.ToString();
        }

        private static void AppendIndent(StringBuilder sb, int indent)
        {
            for (int i = 0; i < indent; i++)
            {
                sb.Append("  ");
            }
        }
    }
}
