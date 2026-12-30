using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Windows.Forms;
using Microsoft.Win32;

static class Setup
{
    const string App = "Arcticfox Trading";
    const string DefaultDir = @"C:\ArcticfoxTrading";
    const string Exe = "arcticfox.exe";
    const string ListFile = "install-list.txt";
    const string Uninstaller = "uninstall.exe";
    const string RegKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\ArcticfoxTrading";

    [STAThread]
    static int Main(string[] args)
    {
        bool silent = false, uninstall = false, update = false;
        string dir = null;
        int pid = 0;
        var pass = new List<string>();
        try
        {
            foreach (string a in args)
            {
                if (a.Equals("/S", StringComparison.OrdinalIgnoreCase)) silent = true;
                else if (a.Equals("/uninstall", StringComparison.OrdinalIgnoreCase)) uninstall = true;
                else if (a.StartsWith("/D=", StringComparison.OrdinalIgnoreCase)) dir = a.Substring(3);
                // The program's updater passes these. Installed versions depend on them: do not change.
                else if (a.Equals("/update", StringComparison.OrdinalIgnoreCase)) update = true;
                else if (a.StartsWith("/pid=")) int.TryParse(a.Substring(5), out pid);
                else if (a.StartsWith("/arg=")) pass.Add("\"" + a.Substring(5).Replace("\"", "") + "\"");
                else { silent = true; throw new Exception("Unknown option: " + a + ". Use /S and /D=folder."); }
            }
            Application.EnableVisualStyles();
            if (uninstall)
            {
                Uninstall(Path.GetDirectoryName(Application.ExecutablePath), silent);
                return 0;
            }
            if (silent) { Install(Root(dir ?? DefaultDir), null); return 0; }
            Application.Run(new Window(dir ?? DefaultDir, update, pid, string.Join(" ", pass.ToArray())));
            return 0;
        }
        catch (Exception e)
        {
            if (silent) Console.Error.WriteLine(e.Message);
            else MessageBox.Show(e.Message, App + " Setup", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }

    static string Root(string dir)
    {
        dir = dir.Trim().Trim('"');
        if (dir.Length < 3 || dir[1] != ':' && !dir.StartsWith(@"\\")) throw new Exception("Give a full folder path, for example " + DefaultDir);
        string full = Path.GetFullPath(dir).TrimEnd('\\');
        if (full.Length <= Path.GetPathRoot(full + "\\").TrimEnd('\\').Length) throw new Exception("Choose a folder, not the root of a drive.");
        return full;
    }

    static string Inside(string root, string name)
    {
        string n = name.Replace('/', '\\');
        if (n.Length == 0 || n.IndexOf(':') >= 0 || n.StartsWith("\\")) throw new Exception("Unsafe file name: " + name);
        string full = Path.GetFullPath(Path.Combine(root, n));
        if (!full.StartsWith(root + "\\", StringComparison.OrdinalIgnoreCase)) throw new Exception("Unsafe file name: " + name);
        return full;
    }

    static void CheckNotInUse(IEnumerable<string> files)
    {
        foreach (string f in files)
        {
            if (!File.Exists(f)) continue;
            try { using (new FileStream(f, FileMode.Open, FileAccess.ReadWrite, FileShare.None)) { } }
            catch (IOException) { throw new Exception(App + " is running from this folder (or a file is open):\n" + f + "\nClose it and try again."); }
        }
    }

    // update: the shortcuts stay as they are, and the entry in "Apps" is changed only if it names this folder.
    static void Install(string root, Action<int> progress, bool update = false)
    {
        using (Stream s = Assembly.GetExecutingAssembly().GetManifestResourceStream("package.zip"))
        using (ZipArchive zip = new ZipArchive(s, ZipArchiveMode.Read))
        {
            var entries = new List<KeyValuePair<ZipArchiveEntry, string>>();
            var names = new List<string>();
            foreach (ZipArchiveEntry e in zip.Entries)
            {
                string n = e.FullName.Replace('/', '\\');
                entries.Add(new KeyValuePair<ZipArchiveEntry, string>(e, Inside(root, n)));
                names.Add(n);
            }

            string list = Path.Combine(root, ListFile);
            bool older = File.Exists(list) || File.Exists(Path.Combine(root, Exe));
            var targets = new List<string>();
            foreach (var p in entries)
            {
                if (p.Value.EndsWith("\\")) continue;
                if (!older && File.Exists(p.Value))
                    throw new Exception("This folder already has a file of the same name that is not from " + App + ":\n" + p.Value + "\nChoose another folder.");
                targets.Add(p.Value);
            }
            targets.Add(Path.Combine(root, Uninstaller));
            CheckNotInUse(targets);

            Directory.CreateDirectory(root);
            var all = new SortedSet<string>(StringComparer.OrdinalIgnoreCase);
            if (File.Exists(list)) foreach (string l in File.ReadAllLines(list)) all.Add(l);
            foreach (string n in names) all.Add(n);
            all.Add(Uninstaller);
            File.WriteAllLines(list, new List<string>(all).ToArray());
            File.Copy(Application.ExecutablePath, Path.Combine(root, Uninstaller), true);

            long size = 0;
            for (int i = 0; i < entries.Count; i++)
            {
                string to = entries[i].Value;
                if (to.EndsWith("\\")) Directory.CreateDirectory(to);
                else
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(to));
                    entries[i].Key.ExtractToFile(to, true);
                    size += entries[i].Key.Length;
                }
                if (progress != null) progress((i + 1) * 100 / entries.Count);
            }

            string exe = Path.Combine(root, Exe);
            foreach (string link in update ? new string[0] : Links())
            {
                dynamic l = Shortcut(link);
                l.TargetPath = exe;
                l.WorkingDirectory = root;
                l.Description = App;
                l.Save();
            }
            if (!update || Registered(root))
            using (RegistryKey k = Registry.CurrentUser.CreateSubKey(RegKey))
            {
                string un = "\"" + Path.Combine(root, Uninstaller) + "\" /uninstall";
                k.SetValue("DisplayName", App);
                k.SetValue("DisplayVersion", AF_VERSION.Value);
                k.SetValue("Publisher", "Arcticfox");
                k.SetValue("InstallLocation", root);
                k.SetValue("DisplayIcon", exe);
                k.SetValue("UninstallString", un);
                k.SetValue("QuietUninstallString", un + " /S");
                k.SetValue("EstimatedSize", (int)(size / 1024), RegistryValueKind.DWord);
                k.SetValue("NoModify", 1, RegistryValueKind.DWord);
                k.SetValue("NoRepair", 1, RegistryValueKind.DWord);
            }
        }
    }

    static bool Registered(string root)
    {
        using (RegistryKey k = Registry.CurrentUser.OpenSubKey(RegKey))
            return k != null && root.Equals(k.GetValue("InstallLocation") as string, StringComparison.OrdinalIgnoreCase);
    }

    static void WaitFor(int pid)
    {
        Process p;
        try { p = Process.GetProcessById(pid); }
        catch (ArgumentException) { return; }
        if (!p.WaitForExit(120000)) throw new Exception(App + " did not close.");
    }

    static string[] Links()
    {
        return new[] {
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), App + ".lnk"),
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), App + ".lnk") };
    }

    static object Shortcut(string path)
    {
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        return shell.CreateShortcut(path);
    }

    static void Uninstall(string root, bool silent)
    {
        root = Root(root);
        string list = Path.Combine(root, ListFile);
        if (!File.Exists(list)) throw new Exception("No " + ListFile + " in " + root + ": nothing was removed.");
        if (!silent && MessageBox.Show("Remove " + App + " from " + root + "?\n\nYour settings and data stay in the folder.", App,
                MessageBoxButtons.YesNo, MessageBoxIcon.Question) != DialogResult.Yes) return;

        string self = Application.ExecutablePath;
        var files = new List<string>();
        var dirs = new SortedSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (string n in File.ReadAllLines(list))
        {
            if (n.Length == 0) continue;
            string full = Inside(root, n);
            if (!full.EndsWith("\\") && !full.Equals(self, StringComparison.OrdinalIgnoreCase)) files.Add(full);
            for (string d = Path.GetDirectoryName(full); d.Length > root.Length; d = Path.GetDirectoryName(d)) dirs.Add(d);
        }
        CheckNotInUse(files);
        Environment.CurrentDirectory = Path.GetTempPath();

        foreach (string f in files) if (File.Exists(f)) { File.SetAttributes(f, FileAttributes.Normal); File.Delete(f); }
        File.Delete(list);
        var order = new List<string>(dirs);
        order.Reverse();
        foreach (string d in order) if (Directory.Exists(d) && Directory.GetFileSystemEntries(d).Length == 0) Directory.Delete(d);

        foreach (string link in Links())
        {
            if (!File.Exists(link)) continue;
            dynamic l = Shortcut(link);
            string target = l.TargetPath;
            if (target.Equals(Path.Combine(root, Exe), StringComparison.OrdinalIgnoreCase)) File.Delete(link);
        }
        bool ours;
        using (RegistryKey k = Registry.CurrentUser.OpenSubKey(RegKey))
            ours = k != null && root.Equals(k.GetValue("InstallLocation") as string, StringComparison.OrdinalIgnoreCase);
        if (ours) Registry.CurrentUser.DeleteSubKey(RegKey);

        if (!silent) MessageBox.Show(App + " was removed.\n\nYour settings and data were kept in " + root + " (if there were any).", App);

        if (self.Equals(Path.Combine(root, Uninstaller), StringComparison.OrdinalIgnoreCase))
        {
            var p = new ProcessStartInfo("cmd.exe", "/c \"ping -n 3 127.0.0.1 >nul & del /f /q \"" + self + "\" & rmdir \"" + root + "\"\"");
            p.CreateNoWindow = true;
            p.UseShellExecute = false;
            p.WorkingDirectory = Path.GetTempPath();
            Process.Start(p);
        }
    }

    sealed class Window : Form
    {
        readonly TextBox folder = new TextBox();
        readonly Button browse = new Button(), go = new Button();
        readonly ProgressBar bar = new ProgressBar();
        readonly Label status = new Label();
        readonly CheckBox start = new CheckBox();
        readonly BackgroundWorker work = new BackgroundWorker();
        string root;

        public Window(string dir, bool update, int pid, string pass)
        {
            Text = App + " Setup";
            Font = SystemFonts.MessageBoxFont;
            AutoScaleMode = AutoScaleMode.None;
            ClientSize = new Size(460, 200);
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;

            var title = new Label { Text = App + " " + AF_VERSION.Value, AutoSize = true, Location = new Point(14, 14) };
            title.Font = new Font(Font.FontFamily, 13F, FontStyle.Bold);
            var label = new Label { Text = "Install to &folder:", AutoSize = true, Location = new Point(15, 52), TabIndex = 0 };
            folder.SetBounds(16, 72, 342, 23);
            folder.Text = dir;
            folder.TabIndex = 1;
            browse.Text = "&Browse...";
            browse.SetBounds(366, 70, 80, 26);
            browse.TabIndex = 2;
            bar.SetBounds(16, 108, 430, 18);
            status.SetBounds(15, 132, 432, 20);
            start.Text = "&Start " + App;
            start.SetBounds(16, 162, 250, 22);
            start.Checked = true;
            start.Visible = false;
            go.Text = "&Install";
            go.SetBounds(356, 158, 90, 28);
            go.TabIndex = 3;
            AcceptButton = go;
            Controls.AddRange(new Control[] { title, label, folder, browse, bar, status, start, go });
            using (Graphics g = CreateGraphics()) Scale(new SizeF(g.DpiX / 96F, g.DpiY / 96F));

            browse.Click += delegate
            {
                using (var d = new FolderBrowserDialog())
                    if (d.ShowDialog(this) == DialogResult.OK) folder.Text = Path.Combine(d.SelectedPath, "ArcticfoxTrading");
            };
            go.Click += delegate { if (go.Text == "Finish") Done(); else Begin(); };
            work.WorkerReportsProgress = true;
            work.DoWork += delegate { if (pid > 0) WaitFor(pid); Install(root, work.ReportProgress, update); };
            work.ProgressChanged += delegate(object s, ProgressChangedEventArgs e) { bar.Value = e.ProgressPercentage; };
            work.RunWorkerCompleted += delegate(object s, RunWorkerCompletedEventArgs e)
            {
                go.Enabled = true;
                if (update)
                {
                    if (e.Error != null && MessageBox.Show(this, "The update failed.\n\n" + e.Error.Message, Text, MessageBoxButtons.RetryCancel, MessageBoxIcon.Error) == DialogResult.Retry) { Begin(); return; }
                    Open(pass);
                    Close();
                    return;
                }
                if (e.Error != null)
                {
                    status.Text = "Not installed.";
                    folder.Enabled = browse.Enabled = true;
                    MessageBox.Show(this, "Installation failed.\n\n" + e.Error.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Error);
                    return;
                }
                status.Text = "Installed. Shortcuts are on the Desktop and in the Start Menu.";
                start.Visible = true;
                go.Text = "Finish";
            };
            if (update) { folder.Enabled = browse.Enabled = go.Enabled = false; Shown += delegate { Begin(); }; }
            FormClosing += delegate(object s, FormClosingEventArgs e) { e.Cancel = work.IsBusy; };
        }

        void Begin()
        {
            try { root = Root(folder.Text); }
            catch (Exception e) { MessageBox.Show(this, e.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Warning); return; }
            folder.Text = root;
            go.Enabled = folder.Enabled = browse.Enabled = false;
            status.Text = "Installing...";
            work.RunWorkerAsync();
        }

        void Done()
        {
            if (start.Checked) Open("");
            Close();
        }

        void Open(string args)
        {
            try { Process.Start(new ProcessStartInfo(Path.Combine(root, Exe), args) { WorkingDirectory = root, UseShellExecute = false }); }
            catch (Exception e) { MessageBox.Show(this, "Could not start: " + e.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Error); }
        }
    }
}
