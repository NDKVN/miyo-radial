using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Automation;

namespace MiyoRadial
{
    public static class ExplorerFileResolver
    {
        public static Action<string> Logger;

        private static void Log(string msg)
        {
            if (Logger != null) Logger(msg);
        }

        public static bool IsExplorerFileView(IntPtr hwnd)
        {
            if (hwnd == IntPtr.Zero) return false;
            string cls = NativeMethods.GetWindowClassName(hwnd);
            if (cls != "DirectUIHWND" && cls != "SysListView32")
            {
                return false;
            }

            bool hasDefView = false;
            IntPtr cur = hwnd;
            for (int i = 0; i < 3; i++)
            {
                cur = NativeMethods.GetParent(cur);
                if (cur == IntPtr.Zero) break;
                if (NativeMethods.GetWindowClassName(cur) == "SHELLDLL_DefView")
                {
                    hasDefView = true;
                    break;
                }
            }
            if (!hasDefView) return false;

            IntPtr root = NativeMethods.GetAncestor(hwnd, NativeMethods.GA_ROOT);
            string rootCls = NativeMethods.GetWindowClassName(root);
            return rootCls == "CabinetWClass" ||
                   rootCls == "ExploreWClass" ||
                   rootCls == "Progman" ||
                   rootCls == "WorkerW";
        }

        public static void Warmup()
        {
            try
            {
                AutomationElement root = AutomationElement.RootElement;
                if (root != null) { string dummy = root.Current.ClassName; }
                Type.GetTypeFromProgID("Shell.Application");
                Log("Warmup completed");
            }
            catch (Exception ex)
            {
                Log("Warmup error: " + ex.Message);
            }
        }

        public static string ResolveFileAtPoint(int physX, int physY, IntPtr clickedHwnd)
        {
            try
            {
                AutomationElement el = AutomationElement.FromPoint(new Point(physX, physY));
                if (el == null) return null;

                AutomationElement listItem = FindListItemAncestor(el);
                if (listItem == null) return null;

                string itemName = listItem.Current.Name;
                if (string.IsNullOrEmpty(itemName))
                {
                    itemName = GetChildAutomationText(listItem, "System.ItemNameDisplay");
                }

                string resolved = null;
                if (!string.IsNullOrEmpty(itemName))
                {
                    IntPtr rootHwnd = NativeMethods.GetAncestor(clickedHwnd, NativeMethods.GA_ROOT);
                    string rootCls = NativeMethods.GetWindowClassName(rootHwnd);

                    if (rootCls == "Progman" || rootCls == "WorkerW")
                    {
                        resolved = ResolveOnDesktop(itemName);
                    }
                    else if (rootCls == "CabinetWClass" || rootCls == "ExploreWClass")
                    {
                        resolved = ResolveInExplorerWindow(rootHwnd, clickedHwnd, itemName);
                    }
                }

                if (!string.IsNullOrEmpty(resolved))
                {
                    return resolved;
                }

                string itemPath = GetChildAutomationText(listItem, "System.ItemPathDisplay");
                if (!string.IsNullOrEmpty(itemPath) && (File.Exists(itemPath) || Directory.Exists(itemPath)))
                {
                    return itemPath;
                }
            }
            catch (Exception ex)
            {
                Log("ResolveFileAtPoint error: " + ex.Message);
            }
            return null;
        }

        private static AutomationElement FindListItemAncestor(AutomationElement el)
        {
            AutomationElement cur = el;
            for (int i = 0; i < 8 && cur != null; i++)
            {
                ControlType ct = cur.Current.ControlType;
                if (ct == ControlType.ListItem || ct == ControlType.DataItem)
                {
                    return cur;
                }
                cur = TreeWalker.ControlViewWalker.GetParent(cur);
            }
            return null;
        }

        private static string GetChildAutomationText(AutomationElement parent, string automationId)
        {
            try
            {
                PropertyCondition cond = new PropertyCondition(AutomationElement.AutomationIdProperty, automationId);
                AutomationElement child = parent.FindFirst(TreeScope.Children, cond);
                if (child == null) return null;

                object vpObj;
                if (child.TryGetCurrentPattern(ValuePattern.Pattern, out vpObj))
                {
                    ValuePattern vp = vpObj as ValuePattern;
                    if (vp != null && !string.IsNullOrEmpty(vp.Current.Value))
                    {
                        return vp.Current.Value;
                    }
                }
                return child.Current.Name;
            }
            catch
            {
                return null;
            }
        }

        private static string ResolveOnDesktop(string itemName)
        {
            string userDesktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
            string commonDesktop = Environment.GetFolderPath(Environment.SpecialFolder.CommonDesktopDirectory);

            string found = MatchInDirectory(userDesktop, itemName);
            if (found != null) return found;

            return MatchInDirectory(commonDesktop, itemName);
        }

        private static string ResolveInExplorerWindow(IntPtr rootHwnd, IntPtr clickedHwnd, string itemName)
        {
            IntPtr clickedTabHwnd = FindAncestorByClass(clickedHwnd, "ShellTabWindowClass");

            Type shellType = Type.GetTypeFromProgID("Shell.Application");
            if (shellType == null) return null;

            dynamic shell = null;
            dynamic windows = null;
            dynamic targetWin = null;
            try
            {
                shell = Activator.CreateInstance(shellType);
                windows = shell.Windows();
                int count = (int)windows.Count;

                dynamic fallbackMatch = null;
                dynamic exactMatch = null;

                for (int i = 0; i < count; i++)
                {
                    dynamic win = windows.Item(i);
                    if (win == null) continue;

                    IntPtr winHwnd = IntPtr.Zero;
                    try
                    {
                        long hwndVal = (long)win.HWND;
                        winHwnd = new IntPtr(hwndVal);
                    }
                    catch
                    {
                        ReleaseCom(win);
                        continue;
                    }

                    if (winHwnd != rootHwnd)
                    {
                        ReleaseCom(win);
                        continue;
                    }

                    if (fallbackMatch == null) fallbackMatch = win;

                    if (clickedTabHwnd != IntPtr.Zero)
                    {
                        IntPtr tabHwnd = GetTabHwndFromShellWindow(win);
                        if (tabHwnd == clickedTabHwnd)
                        {
                            exactMatch = win;
                            break;
                        }
                    }
                    else
                    {
                        exactMatch = win;
                        break;
                    }
                }

                targetWin = exactMatch != null ? exactMatch : fallbackMatch;
                if (targetWin == null) return null;

                dynamic doc = targetWin.Document;
                if (doc == null) return null;
                dynamic folder = doc.Folder;
                if (folder == null) return null;

                string folderPath = null;
                try
                {
                    folderPath = (string)folder.Self.Path;
                }
                catch { }

                if (!string.IsNullOrEmpty(folderPath) && Directory.Exists(folderPath))
                {
                    string direct = MatchInDirectory(folderPath, itemName);
                    if (direct != null) return direct;
                }

                dynamic items = folder.Items();
                if (items != null)
                {
                    int itemCount = (int)items.Count;
                    for (int j = 0; j < itemCount; j++)
                    {
                        dynamic item = items.Item(j);
                        if (item == null) continue;
                        try
                        {
                            string name = (string)item.Name;
                            if (string.Equals(name, itemName, StringComparison.OrdinalIgnoreCase))
                            {
                                string path = (string)item.Path;
                                if (!string.IsNullOrEmpty(path)) return path;
                            }
                        }
                        finally
                        {
                            ReleaseCom(item);
                        }
                    }
                    ReleaseCom(items);
                }
                ReleaseCom(folder);
                ReleaseCom(doc);
            }
            catch (Exception ex)
            {
                Log("ResolveInExplorerWindow error: " + ex.Message);
            }
            finally
            {
                ReleaseCom(targetWin);
                ReleaseCom(windows);
                ReleaseCom(shell);
            }
            return null;
        }

        private static void ReleaseCom(object obj)
        {
            if (obj != null)
            {
                try
                {
                    if (Marshal.IsComObject(obj))
                    {
                        Marshal.FinalReleaseComObject(obj);
                    }
                }
                catch { }
            }
        }

        private static IntPtr FindAncestorByClass(IntPtr hwnd, string targetClass)
        {
            IntPtr cur = hwnd;
            for (int i = 0; i < 10 && cur != IntPtr.Zero; i++)
            {
                if (NativeMethods.GetWindowClassName(cur) == targetClass)
                {
                    return cur;
                }
                cur = NativeMethods.GetParent(cur);
            }
            return IntPtr.Zero;
        }

        private static IntPtr GetTabHwndFromShellWindow(object shellWin)
        {
            try
            {
                NativeMethods.IServiceProvider sp = shellWin as NativeMethods.IServiceProvider;
                if (sp == null) return IntPtr.Zero;

                Guid sid = NativeMethods.SID_STopLevelBrowser;
                Guid iid = NativeMethods.IID_IShellBrowser;
                object browserObj;
                if (sp.QueryService(ref sid, ref iid, out browserObj) == 0 && browserObj != null)
                {
                    NativeMethods.IOleWindow oleWin = browserObj as NativeMethods.IOleWindow;
                    if (oleWin != null)
                    {
                        IntPtr tabHwnd;
                        if (oleWin.GetWindow(out tabHwnd) == 0)
                        {
                            return tabHwnd;
                        }
                    }
                }
            }
            catch
            {
            }
            return IntPtr.Zero;
        }

        private static string MatchInDirectory(string dir, string itemName)
        {
            if (string.IsNullOrEmpty(dir) || !Directory.Exists(dir)) return null;

            string exact = Path.Combine(dir, itemName);
            if (File.Exists(exact) || Directory.Exists(exact)) return exact;

            string lnk = Path.Combine(dir, itemName + ".lnk");
            if (File.Exists(lnk)) return lnk;

            string url = Path.Combine(dir, itemName + ".url");
            if (File.Exists(url)) return url;

            try
            {
                string[] entries = Directory.GetFileSystemEntries(dir);
                for (int i = 0; i < entries.Length; i++)
                {
                    string entry = entries[i];
                    string nameNoExt = Path.GetFileNameWithoutExtension(entry);
                    if (string.Equals(nameNoExt, itemName, StringComparison.OrdinalIgnoreCase))
                    {
                        return entry;
                    }
                }
            }
            catch
            {
            }
            return null;
        }
    }
}
