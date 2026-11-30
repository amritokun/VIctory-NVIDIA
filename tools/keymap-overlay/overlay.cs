using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Text;
using System.IO;
using System.Windows.Forms;

public class KeyMapOverlay : Form
{
    // Built-in table, English, used when no keymap-overlay.labels.txt sits beside the exe.
    private static readonly string[][] DefaultRows = new string[][]
    {
        new string[] { "W / S / A / D", "Left stick: move" },
        new string[] { "Mouse left", "RT: shoot / throttle" },
        new string[] { "Mouse right", "LT: aim (hold) / brake" },
        new string[] { "Space", "A: jump / climb / confirm" },
        new string[] { "R", "B: crouch (hold) / back" },
        new string[] { "G", "X: melee" },
        new string[] { "F", "Y: interact / enter vehicle" },
        new string[] { "Q", "LB: weapon & item wheel (hold)" },
        new string[] { "E", "RB: cover / vehicle fire / quick throw" },
        new string[] { "C", "LS: sprint" },
        new string[] { "Mouse middle", "RS: look back / camera" },
        new string[] { "Esc", "Menu: pause" },
        new string[] { "M", "View: map" },
        new string[] { "Up arrow", "D-pad up: phone (hold WAiNK)" },
        new string[] { "Down arrow", "D-pad down: objectives / mini-map" },
        new string[] { "Left arrow", "D-pad left: radio / shoulder swap" },
        new string[] { "Right arrow", "D-pad right: detonate / companion (+RB)" },
        new string[] { "Mouse move", "Right stick: camera" }
    };

    private static readonly string[] DefaultNotes = new string[]
    {
        "Vehicles: left button throttle / right button brake & reverse / E fire",
        "Space handbrake / C horn & nitro / left-right indicators"
    };

    private string[][] rows = DefaultRows;
    private string[] notes = DefaultNotes;
    private string titleText = "Key map - Xbox to keyboard";
    private string footerText = "Right-click: opacity / close    drag to move    now {0}%";
    private string menuOpacityText = "Opacity ";
    private string menuCloseText = "Close";

    private Font fontKey;
    private Font fontAction;
    private Font fontTitle;
    private Font fontFooter;
    private string watchProcess = "";
    private bool sawWatchProcess;
    private int watchMissed;
    private float opacityValue = 0.92f;
    private string iniPath;
    private string labelsPath;
    private bool dragging;
    private Point dragFrom;
    private float scale = 1f;
    private int pad;
    private int gap;
    private int rowH;
    private int startY;
    private float keyColWidth;
    private float actionColWidth;
    private int titleH;
    private int footerH;
    private int noteH;
    private ContextMenuStrip menu;

    public KeyMapOverlay()
    {
        iniPath = Path.ChangeExtension(Application.ExecutablePath, ".ini");
        labelsPath = Path.ChangeExtension(Application.ExecutablePath, ".labels.txt");

        SetStyle(ControlStyles.OptimizedDoubleBuffer | ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint, true);
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        TopMost = true;
        ShowInTaskbar = false;
        BackColor = Color.FromArgb(18, 18, 18);
        ForeColor = Color.White;
        Opacity = opacityValue;
        Text = "KeyMapOverlay";
    }

    protected override bool ShowWithoutActivation
    {
        get { return true; }
    }

    protected override CreateParams CreateParams
    {
        get
        {
            CreateParams cp = base.CreateParams;
            cp.ExStyle |= 0x00000080;   // WS_EX_TOOLWINDOW
            cp.ExStyle |= 0x08000000;   // WS_EX_NOACTIVATE
            return cp;
        }
    }

    private void BuildMenu()
    {
        menu = new ContextMenuStrip();
        menu.ShowImageMargin = false;

        float[] values = new float[] { 1.0f, 0.9f, 0.8f, 0.7f, 0.6f, 0.5f, 0.4f };
        foreach (float v in values)
        {
            ToolStripMenuItem item = new ToolStripMenuItem(menuOpacityText + ((int)Math.Round(v * 100)) + "%");
            float captured = v;
            item.Click += delegate { SetOpacity(captured); };
            menu.Items.Add(item);
        }
        menu.Items.Add(new ToolStripSeparator());
        ToolStripMenuItem close = new ToolStripMenuItem(menuCloseText);
        close.Click += delegate { Close(); };
        menu.Items.Add(close);

        this.ContextMenuStrip = menu;
    }

    private void SetOpacity(float v)
    {
        if (v < 0.3f) v = 0.3f;
        if (v > 1.0f) v = 1.0f;
        opacityValue = v;
        Opacity = v;
        Invalidate();
        SaveIni();
    }

    private Font MakeFont(string family, float size, FontStyle style)
    {
        try
        {
            return new Font(family, size, style);
        }
        catch
        {
            return new Font(FontFamily.GenericSansSerif, size, style);
        }
    }

    // keymap-overlay.labels.txt, beside the exe, is optional. One line per row:
    //   <key> | <action>
    // and the special rows:
    //   note | <footer note>
    //   title | <card title>
    //   footer | <footer template, {0} is the opacity percentage>
    //   menu-opacity | <context menu prefix>
    //   menu-close | <context menu close item>
    // Lines starting with # and blank lines are ignored. Read as UTF-8, so the file
    // can be authored in any language without touching the source or rebuilding.
    private void LoadLabels()
    {
        if (!File.Exists(labelsPath)) return;

        List<string[]> loadedRows = new List<string[]>();
        List<string> loadedNotes = new List<string>();

        try
        {
            foreach (string raw in File.ReadAllLines(labelsPath))
            {
                string line = raw.Trim();
                if (line.Length == 0) continue;
                if (line.StartsWith("#")) continue;

                int bar = line.IndexOf('|');
                if (bar <= 0) continue;

                string left = line.Substring(0, bar).Trim();
                string right = line.Substring(bar + 1).Trim();
                if (right.Length == 0) continue;

                if (left.Equals("note", StringComparison.OrdinalIgnoreCase))
                {
                    loadedNotes.Add(right);
                }
                else if (left.Equals("title", StringComparison.OrdinalIgnoreCase))
                {
                    titleText = right;
                }
                else if (left.Equals("footer", StringComparison.OrdinalIgnoreCase))
                {
                    footerText = right;
                }
                else if (left.Equals("menu-opacity", StringComparison.OrdinalIgnoreCase))
                {
                    menuOpacityText = right;
                }
                else if (left.Equals("menu-close", StringComparison.OrdinalIgnoreCase))
                {
                    menuCloseText = right;
                }
                else
                {
                    loadedRows.Add(new string[] { left, right });
                }
            }
        }
        catch
        {
            return;
        }

        if (loadedRows.Count > 0) rows = loadedRows.ToArray();
        if (loadedNotes.Count > 0) notes = loadedNotes.ToArray();
    }

    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);

        LoadLabels();

        using (Graphics g = CreateGraphics())
        {
            scale = g.DpiX / 96f;
        }

        fontTitle = MakeFont("Microsoft YaHei UI", 10f, FontStyle.Bold);
        fontKey = MakeFont("Consolas", 9f, FontStyle.Regular);
        fontAction = MakeFont("Microsoft YaHei UI", 9f, FontStyle.Regular);
        fontFooter = MakeFont("Microsoft YaHei UI", 7.5f, FontStyle.Regular);

        pad = (int)(10 * scale);
        gap = (int)(16 * scale);

        int kh = 0;
        int ah = 0;

        foreach (string[] r in rows)
        {
            Size ks = TextRenderer.MeasureText(r[0], fontKey, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
            Size asz = TextRenderer.MeasureText(r[1], fontAction, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
            if (ks.Width > keyColWidth) keyColWidth = ks.Width;
            if (asz.Width > actionColWidth) actionColWidth = asz.Width;
            if (ks.Height > kh) kh = ks.Height;
            if (asz.Height > ah) ah = asz.Height;
        }

        rowH = Math.Max(kh, ah) + (int)(7 * scale);

        Size ts = TextRenderer.MeasureText(titleText, fontTitle, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
        titleH = ts.Height;
        string footerProbe = footerText.Replace("{0}", "100");
        Size fs = TextRenderer.MeasureText(footerProbe, fontFooter, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
        footerH = fs.Height;

        int noteMax = 0;
        foreach (string n in notes)
        {
            Size ns = TextRenderer.MeasureText(n, fontFooter, new Size(int.MaxValue, int.MaxValue), TextFormatFlags.NoPadding);
            if (ns.Width > noteMax) noteMax = ns.Width;
        }
        noteH = footerH + (int)(2 * scale);

        startY = pad + titleH + (int)(8 * scale);

        int width = pad * 2 + (int)keyColWidth + gap + (int)actionColWidth + (int)(18 * scale);
        int noteWidth = pad * 2 + noteMax + (int)(10 * scale);
        if (noteWidth > width) width = noteWidth;
        int height = startY + rows.Length * rowH + (int)(10 * scale) + notes.Length * noteH + footerH + pad;
        ClientSize = new Size(width, height);

        LoadIni();
        BuildMenu();
    }

    private void LoadIni()
    {
        Rectangle vs = SystemInformation.VirtualScreen;
        int x = vs.Right - Width - (int)(30 * scale);
        int y = vs.Top + (int)(110 * scale);

        try
        {
            if (File.Exists(iniPath))
            {
                foreach (string line in File.ReadAllLines(iniPath))
                {
                    int eq = line.IndexOf('=');
                    if (eq <= 0) continue;
                    string k = line.Substring(0, eq).Trim();
                    string v = line.Substring(eq + 1).Trim();
                    if (k == "x")
                    {
                        int parsed;
                        if (int.TryParse(v, out parsed)) x = parsed;
                    }
                    else if (k == "y")
                    {
                        int parsed;
                        if (int.TryParse(v, out parsed)) y = parsed;
                    }
                    else if (k == "opacity")
                    {
                        float parsed;
                        if (float.TryParse(v, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out parsed))
                        {
                            if (parsed < 0.3f) parsed = 0.3f;
                            if (parsed > 1.0f) parsed = 1.0f;
                            opacityValue = parsed;
                            Opacity = parsed;
                        }
                    }
                }
            }
        }
        catch
        {
        }

        if (x < vs.Left - 50 || x > vs.Right - 50) x = vs.Right - Width - (int)(30 * scale);
        if (y < vs.Top - 50 || y > vs.Bottom - 50) y = vs.Top + (int)(110 * scale);
        Location = new Point(x, y);
    }

    private void SaveIni()
    {
        try
        {
            File.WriteAllText(iniPath,
                "x=" + Location.X + "\r\n" +
                "y=" + Location.Y + "\r\n" +
                "opacity=" + opacityValue.ToString(System.Globalization.CultureInfo.InvariantCulture) + "\r\n");
        }
        catch
        {
        }
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        Graphics g = e.Graphics;
        g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.None;
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;

        using (SolidBrush bg = new SolidBrush(BackColor))
        {
            g.FillRectangle(bg, ClientRectangle);
        }

        using (Pen border = new Pen(Color.FromArgb(70, 70, 70), 1f))
        {
            g.DrawRectangle(border, 0, 0, ClientSize.Width - 1, ClientSize.Height - 1);
        }

        TextFormatFlags flags = TextFormatFlags.NoPadding | TextFormatFlags.Left | TextFormatFlags.Top;

        TextRenderer.DrawText(g, titleText, fontTitle, new Point(pad, pad), Color.FromArgb(255, 210, 120), flags);

        int actionX = pad + (int)keyColWidth + gap;
        for (int i = 0; i < rows.Length; i++)
        {
            int y = startY + i * rowH;
            TextRenderer.DrawText(g, rows[i][0], fontKey, new Point(pad, y), Color.FromArgb(125, 210, 255), flags);
            TextRenderer.DrawText(g, rows[i][1], fontAction, new Point(actionX, y), Color.FromArgb(238, 238, 238), flags);
        }

        string footer = footerText.Replace("{0}", ((int)Math.Round(opacityValue * 100)).ToString());
        TextRenderer.DrawText(g, footer, fontFooter, new Point(pad, ClientSize.Height - pad - footerH), Color.FromArgb(150, 150, 150), flags);

        int noteY = startY + rows.Length * rowH + (int)(10 * scale);
        for (int i = 0; i < notes.Length; i++)
        {
            TextRenderer.DrawText(g, notes[i], fontFooter, new Point(pad, noteY + i * noteH), Color.FromArgb(120, 170, 120), flags);
        }
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        base.OnMouseDown(e);
        if (e.Button == MouseButtons.Left)
        {
            dragging = true;
            dragFrom = new Point(Cursor.Position.X - Location.X, Cursor.Position.Y - Location.Y);
        }
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        if (dragging)
        {
            Location = new Point(Cursor.Position.X - dragFrom.X, Cursor.Position.Y - dragFrom.Y);
        }
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        base.OnMouseUp(e);
        if (dragging)
        {
            dragging = false;
            SaveIni();
        }
    }

    protected override void OnMouseWheel(MouseEventArgs e)
    {
        base.OnMouseWheel(e);
        SetOpacity(opacityValue + (e.Delta > 0 ? 0.05f : -0.05f));
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        SaveIni();
        base.OnFormClosing(e);
    }

    public void SetWatchProcess(string name)
    {
        watchProcess = name;
        if (name.Length == 0) return;
        Timer timer = new Timer();
        timer.Interval = 2000;
        timer.Tick += delegate { CheckWatch(); };
        timer.Start();
    }

    private void CheckWatch()
    {
        if (watchProcess.Length == 0) return;
        bool running = Process.GetProcessesByName(watchProcess).Length > 0;
        if (running)
        {
            sawWatchProcess = true;
            watchMissed = 0;
        }
        else if (sawWatchProcess)
        {
            watchMissed++;
            if (watchMissed >= 2) Close();
        }
    }

    [STAThread]
    public static void Main(string[] args)
    {
        string watch = "";
        foreach (string a in args)
        {
            if (a.StartsWith("--watch=", StringComparison.OrdinalIgnoreCase))
            {
                string v = a.Substring(8).Trim();
                int dot = v.LastIndexOf('.');
                if (dot > 0) v = v.Substring(0, dot);
                watch = v;
            }
        }

        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        KeyMapOverlay overlay = new KeyMapOverlay();
        overlay.SetWatchProcess(watch);
        Application.Run(overlay);
    }
}
