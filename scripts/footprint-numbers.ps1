# Compares two builds of the runtime on number values, which footprint.ps1
# does not have. Each scene starts each build fresh on a window this script
# draws, samples it, and then turns the trace on to check that every value
# was read, and read right. The builds take turns, so both see the same
# machine.

param(
    [Parameter(Mandatory = $true)]
    [string]$Before,
    [Parameter(Mandatory = $true)]
    [string]$After,
    # Only the scenes whose name matches.
    [string]$Only = '.',
    [int]$Seconds = 30,
    [int]$Settle = 5,
    [int]$Reloads = 20
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$Title = 'AppyTappy number probe'
$ProbeName = 'appytappy-number-probe.exe'
$Width = 1000
$Height = 700
$utf8 = New-Object Text.UTF8Encoding $false
$root = Join-Path ([IO.Path]::GetTempPath()) "appytappy-numbers-$PID"
New-Item -ItemType Directory -Force -Path $root | Out-Null
$probeExe = Join-Path $root $ProbeName
$samples = Join-Path $root 'samples'
New-Item -ItemType Directory -Force -Path $samples | Out-Null

# The window: up to 50 values in a grid, and a strip below them that changes
# in every frame. Digits are white with a black outline, smoothed, and each
# value draws them at its own size and fraction of a pixel. Value `i` always
# shows a number from `(10 + i) * 100` to `(10 + i) * 100 + 99`, so a reading
# shows whether it is right.
# `probe samples <folder>` writes the reference's example pictures instead.
Add-Type -IgnoreWarnings -OutputType WindowsApplication -OutputAssembly $probeExe -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

public class Probe : Form {
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint period);

    const int Variants = 20;
    static readonly Color Ground = Color.FromArgb(30, 34, 46);

    bool movingGround;
    int count, moving, frame;
    Rectangle[] places;
    Bitmap[][] looks;
    Bitmap ground;

    static Bitmap Drawn(string text, float size, float shift, Color back) {
        var bitmap = new Bitmap(100, 28, PixelFormat.Format32bppPArgb);
        using (var graphics = Graphics.FromImage(bitmap))
        using (var pen = new Pen(Color.Black, 2.5f))
        using (var family = new FontFamily("Verdana")) {
            pen.LineJoin = LineJoin.Round;
            graphics.Clear(back);
            graphics.SmoothingMode = SmoothingMode.AntiAlias;
            graphics.PixelOffsetMode = PixelOffsetMode.HighQuality;
            var at = 8 + shift;
            foreach (var character in text) {
                using (var path = new GraphicsPath())
                using (var move = new Matrix()) {
                    path.AddString(character.ToString(), family, (int)FontStyle.Bold, size, new PointF(0, 0), StringFormat.GenericTypographic);
                    var bounds = path.GetBounds();
                    move.Translate(at - bounds.Left, (28 - size * 1.2f) / 2);
                    path.Transform(move);
                    graphics.DrawPath(pen, path);
                    graphics.FillPath(Brushes.White, path);
                    at += bounds.Width + size * 0.15f;
                }
            }
        }
        return bitmap;
    }

    static float TextHeight(int index) { return new[] { 20f, 18f, 22f }[index % 3]; }

    static string Number(int index, int variant) { return ((10 + index) * 100 + (variant * 53 + index * 7) % 100).ToString(); }

    static Bitmap Bar(int index, int variant, Size size) {
        var bitmap = new Bitmap(size.Width, size.Height, PixelFormat.Format32bppPArgb);
        using (var graphics = Graphics.FromImage(bitmap)) {
            graphics.Clear(Color.FromArgb(60, 50, 70));
            using (var fill = new SolidBrush(Color.FromArgb(40, 210, 60))) {
                graphics.FillRectangle(fill, 0, 0, size.Width * (10 + (variant * 17 + index) % 80) / 100, size.Height);
            }
        }
        return bitmap;
    }

    Probe(string title, bool bars, int count, int moving, bool movingGround) {
        this.count = count; this.moving = moving; this.movingGround = movingGround;
        Text = title;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        Location = new Point(0, 0);
        ClientSize = new Size(1000, 700);
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.Opaque, true);
        places = new Rectangle[count];
        looks = new Bitmap[count][];
        for (var i = 0; i < count; i++) {
            places[i] = new Rectangle(20 + i % 5 * 195, 20 + i / 5 * 55, bars ? 180 : 100, bars ? 12 : 28);
            looks[i] = new Bitmap[i < moving ? Variants : 1];
            for (var variant = 0; variant < looks[i].Length; variant++) {
                looks[i][variant] = bars ? Bar(i, variant, places[i].Size) : Drawn(Number(i, variant), TextHeight(i), i * 37 % 100 / 100f, Color.Transparent);
            }
        }
        if (movingGround) {
            ground = new Bitmap(1200, 700, PixelFormat.Format32bppPArgb);
            using (var graphics = Graphics.FromImage(ground)) {
                for (var x = 0; x < 1200; x++) {
                    var t = Math.Abs(2 * (x % 200 / 200.0) - 1);
                    using (var pen = new Pen(Color.FromArgb((int)(30 + 60 * t), (int)(40 + 40 * t), (int)(90 - 40 * t)))) { graphics.DrawLine(pen, x, 0, x, 700); }
                }
            }
        }
    }

    protected override void OnPaint(PaintEventArgs paint) {
        var graphics = paint.Graphics;
        if (movingGround) { graphics.DrawImageUnscaled(ground, -(frame * 3 % 200), 0); } else { graphics.Clear(Ground); }
        for (var i = 0; i < count; i++) {
            if (paint.ClipRectangle.IntersectsWith(places[i])) { graphics.DrawImageUnscaled(looks[i][frame % looks[i].Length], places[i].Location); }
        }
        graphics.FillRectangle(frame % 2 == 0 ? Brushes.Silver : Brushes.DimGray, 0, 600, 1000, 100);
    }

    void Step() {
        frame++;
        if (movingGround) { Invalidate(); }
        else {
            for (var i = 0; i < moving; i++) { Invalidate(places[i]); }
            Invalidate(new Rectangle(0, 600, 1000, 100));
        }
        Update();
    }

    [STAThread]
    public static void Main(string[] arguments) {
        SetProcessDPIAware();
        if (arguments[0] == "samples") {
            var texts = new[] { "1048", "2756", "3914", "6307", "8529", "4170", "9263", "5836", "7401", "6582" };
            for (var i = 0; i < texts.Length; i++) {
                using (var picture = Drawn(texts[i], TextHeight(i), i * 0.31f % 1, Ground))
                using (var plain = picture.Clone(new Rectangle(0, 0, 100, 28), PixelFormat.Format24bppRgb)) {
                    plain.Save(Path.Combine(arguments[1], "ref-digits-" + (i + 1) + ".png"), ImageFormat.Png);
                }
            }
            return;
        }
        timeBeginPeriod(1);
        var probe = new Probe(arguments[0], arguments[1] == "bars", int.Parse(arguments[2]), int.Parse(arguments[3]), arguments[4] == "moving");
        probe.Show();
        var clock = Stopwatch.StartNew();
        double next = 0, reported = 0;
        while (probe.Visible) {
            Application.DoEvents();
            probe.Step();
            var now = clock.Elapsed.TotalMilliseconds;
            if (now - reported > 5000) {
                try { File.WriteAllText(arguments[5], (probe.frame * 1000 / now).ToString("F1")); } catch (IOException) { }
                reported = now;
            }
            next = Math.Max(next + 16, now);
            var left = (int)(next - now);
            if (left > 0) { Thread.Sleep(left); }
        }
    }
}
'@

Add-Type -IgnoreWarnings -TypeDefinition @'
using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Measure {
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    [DllImport("kernel32.dll")] static extern bool QueryThreadCycleTime(IntPtr thread, out ulong cycles);
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentThread();

    // Processor cycles the process has used, which unlike its CPU time does
    // not come in 15.6 ms ticks.
    public static double Cycles(IntPtr process) {
        ulong cycles;
        if (!QueryProcessCycleTime(process, out cycles)) { throw new InvalidOperationException("no cycle time"); }
        return cycles;
    }

    // Cycles in one second of one busy core: the best of a few short spins,
    // since any other thread that ran in between takes from one.
    public static double Rate() {
        double best = 0;
        for (var i = 0; i < 20; i++) {
            ulong from, to;
            QueryThreadCycleTime(GetCurrentThread(), out from);
            var clock = Stopwatch.StartNew();
            while (clock.ElapsedMilliseconds < 25) { }
            QueryThreadCycleTime(GetCurrentThread(), out to);
            best = Math.Max(best, (to - from) / clock.Elapsed.TotalSeconds);
        }
        return best;
    }

    // Milliseconds from asking for a reload to the line in the log that says
    // what runs.
    public static double Reload(string log, string line) {
        using (var asks = EventWaitHandle.OpenExisting("Local\\AppyTappy.Reload"))
        using (var file = new FileStream(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) {
            file.Seek(0, SeekOrigin.End);
            var text = new StringBuilder();
            var buffer = new byte[4096];
            var clock = Stopwatch.StartNew();
            asks.Set();
            while (true) {
                var read = file.Read(buffer, 0, buffer.Length);
                var now = clock.Elapsed.TotalMilliseconds;
                if (read > 0) {
                    text.Append(Encoding.UTF8.GetString(buffer, 0, read));
                    if (text.ToString().Contains(line)) { return now; }
                }
                if (now > 20000) { throw new TimeoutException("no reload in 20 s: " + text); }
            }
        }
    }
}
'@

Start-Process -FilePath $probeExe -ArgumentList 'samples', "`"$samples`"" -Wait
$texts = '1048', '2756', '3914', '6307', '8529', '4170', '9263', '5836', '7401', '6582'
if (@(Get-ChildItem $samples).Count -ne $texts.Count) { throw 'the example pictures were not written' }

# Writes the saved files for `Count` values, each watched by an automation
# that never fires.
function Write-Saved([string]$Roaming, [string]$Kind, [int]$Count) {
    $folder = Join-Path $Roaming 'AppyTappy\apps\probe'
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    $references = @()
    if ($Kind -eq 'numbers') {
        Copy-Item (Join-Path $samples '*.png') $folder
        $learned = @(for ($i = 0; $i -lt $texts.Count; $i++) { @{ image = "ref-digits-$($i + 1).png"; text = $texts[$i] } })
        $references = @(@{ id = 'digits'; name = 'Digits'; samples = $learned })
        $check = @{ kind = 'number'; reference = 'digits'; whole = $false }
        $size = 100, 28
    }
    else {
        $check = @{ kind = 'barFill'; filled = @{ red = 40; green = 210; blue = 60 }; empty = @{ red = 60; green = 50; blue = 70 } }
        $size = 180, 12
    }
    $values = @(for ($i = 0; $i -lt $Count; $i++) {
        $region = @{ x = 20 + $i % 5 * 195; y = 20 + [Math]::Floor($i / 5) * 55; width = $size[0]; height = $size[1] }
        @{ id = "value_$i"; name = "$i"; screen = @{ windowSize = @{ width = $Width; height = $Height }; region = $region; check = $check } }
    })
    $app = @{
        format = 1
        name = 'Number probe'
        window = @{ title = $Title; class = '*'; executable = $ProbeName; mustMatch = @{ title = $true; class = $false }; fallback = 'none' }
        antiCheat = 'none'
        values = $values
        references = $references
    }
    $nothing = @(@{ kind = 'volume'; percent = 50; app = 'AppyTappyFootprintNoSuchProgram.exe' })
    $automations = @(for ($i = 0; $i -lt $Count; $i++) {
        @{ id = "automation_$i"; name = "Automation $i"; enabled = $true; when = @{ app = 'probe'; value = "value_$i"; is = 'above'; target = 1000000 }; actions = $nothing; undo = @(); releaseMs = 1000 }
    })
    [IO.File]::WriteAllText((Join-Path $folder 'app.json'), (ConvertTo-Json $app -Depth 10), $utf8)
    [IO.File]::WriteAllText((Join-Path $Roaming 'AppyTappy\automations.json'), (ConvertTo-Json @{ format = 1; automations = $automations } -Depth 10), $utf8)
}

function Wait-Log([string]$Log, [string]$Line, $Process, [int]$Wait = 30) {
    $deadline = (Get-Date).AddSeconds($Wait)
    while ((Get-Date) -lt $deadline) {
        if ((Test-Path $Log) -and (Select-String -Path $Log -SimpleMatch -Pattern $Line -Quiet)) { return }
        if ($Process.HasExited) { throw "the runtime exited with code $($Process.ExitCode) before its log said '$Line'" }
        Start-Sleep -Milliseconds 100
    }
    throw "the runtime's log did not say '$Line' within $Wait seconds"
}

function Set-Trace([string]$Roaming, [bool]$On) {
    $settings = @{ format = 1; trace = @{ on = $On; until = $null; record = @('readings'); fileLimitMb = 50; keepFiles = 5 } }
    [IO.File]::WriteAllText((Join-Path $Roaming 'AppyTappy\settings.json'), (ConvertTo-Json $settings -Depth 5), $utf8)
    $reload = [Threading.EventWaitHandle]::OpenExisting('Local\AppyTappy.Reload')
    try { $null = $reload.Set() } finally { $reload.Dispose() }
}

# Checks the trace's readings against what the window showed, and returns
# how many frames a second were read, how long the checks of one took, and
# the share of the values' reads that worked.
function Read-Trace([string]$Local, $Scene) {
    $read = @{}
    $frames = @{}
    $checks = 0
    $took = 0.0
    $first = $null
    $last = 0
    foreach ($file in Get-ChildItem -Path (Join-Path $Local 'AppyTappy\traces') -Filter 'trace-*.csv') {
        foreach ($line in [IO.File]::ReadLines($file.FullName)) {
            $fields = $line.Split(',')
            if ($fields[2] -eq 'dropped') { throw 'the trace dropped records' }
            # A frame from before the trace started has no cause.
            if ($fields[2] -ne 'read' -or -not $fields[7]) { continue }
            $index = [int]$fields[4]
            $value = [double]::Parse($fields[5], [Globalization.CultureInfo]::InvariantCulture)
            if (-not $read.ContainsKey($index)) { $read[$index] = New-Object System.Collections.Generic.List[double] }
            $read[$index].Add($value)
            $cause = [long]$fields[7]
            $frames[$cause] = $true
            if ($null -eq $first) { $first = $cause }
            $last = $cause
            if ($fields[6]) { $checks += 1; $took += [double]$fields[6] / 1e6 }
        }
    }
    if ($frames.Count -lt 3) { throw "the trace holds only $($frames.Count) frames" }
    $total = 0
    for ($i = 0; $i -lt $Scene.Many; $i++) {
        if (-not $read.ContainsKey($i)) { throw "value $i was never read" }
        $total += $read[$i].Count
        $distinct = @($read[$i] | Sort-Object -Unique).Count
        if ($i -lt $Scene.Moving) { if ($distinct -lt 10) { throw "value $i changes in every frame but read as $distinct numbers" } }
        elseif ($distinct -ne 1) { throw "value $i holds still but read as $distinct numbers" }
        foreach ($value in $read[$i]) {
            if ($Scene.Kind -eq 'numbers') { $right = [Math]::Floor($value / 100) -eq 10 + $i } else { $right = $value -ge 9 -and $value -le 90 }
            if (-not $right) { throw "value $i read as $value" }
        }
    }
    $share = $total / ($frames.Count * $Scene.Many)
    if ($share -lt 0.9) { throw "only $share of the values' reads worked" }
    @{
        framesPerSecond = ($frames.Count - 1) / (($last - $first) / 1e9)
        checksPerFrame = $checks / $frames.Count
        checkMsPerFrame = $took / $frames.Count
        share = $share
    }
}

function Measure-Scene([string]$Build, [string]$Exe, $Scene) {
    $scratch = Join-Path $root ([Guid]::NewGuid().ToString('N'))
    $local = Join-Path $scratch 'local'
    $roaming = Join-Path $scratch 'roaming'
    New-Item -ItemType Directory -Force -Path $local, $roaming | Out-Null
    Write-Saved $roaming $Scene.Kind $Scene.Many
    $log = Join-Path $local 'AppyTappy\logs\runtime.log'
    $rate = Join-Path $scratch 'rate.txt'
    $env:LOCALAPPDATA = $local
    $env:APPDATA = $roaming
    $runtime = $null
    $probe = $null
    try {
        $probe = Start-Process -FilePath $probeExe -ArgumentList "`"$Title`"", $Scene.Kind, $Scene.Many, $Scene.Moving, $Scene.Ground, "`"$rate`"" -PassThru
        $null = $probe.Handle
        Start-Sleep -Seconds 2
        $runtime = Start-Process -FilePath $Exe -PassThru
        $null = $runtime.Handle
        Wait-Log $log 'reading its values' $runtime
        Start-Sleep -Seconds $Settle

        $runtime.Refresh()
        $ticks = $runtime.TotalProcessorTime
        $cycles = [Measure]::Cycles($runtime.Handle)
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Seconds $Seconds
        $usedCycles = [Measure]::Cycles($runtime.Handle) - $cycles
        $runtime.Refresh()
        $usedTicks = ($runtime.TotalProcessorTime - $ticks).TotalSeconds
        $elapsed = $clock.Elapsed.TotalSeconds
        if ($runtime.HasExited -or $probe.HasExited) { throw 'the runtime or the window ended during the sample' }
        $counter = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($runtime.Id)"
        $runtime.Refresh()
        $row = [ordered]@{
            scene = $Scene.Name
            build = $Build
            cpu = 100 * $usedCycles / $CycleRate / $elapsed
            cpuTicks = 100 * $usedTicks / $elapsed
            privateBytes = [long]$counter.WorkingSetPrivate
            commitBytes = $runtime.PrivateMemorySize64
            peakWorkingSetBytes = $runtime.PeakWorkingSet64
            peakCommitBytes = $runtime.PeakPagedMemorySize64
            drawnPerSecond = [double]::Parse([IO.File]::ReadAllText($rate), [Globalization.CultureInfo]::InvariantCulture)
        }

        if ($Scene.Reload) {
            $says = if ($Scene.Many -eq 1) { 'automation runs for Number probe' } else { "$($Scene.Many) automations run for Number probe" }
            $cycles = [Measure]::Cycles($runtime.Handle)
            $times = @(for ($i = 0; $i -lt $Reloads; $i++) { [Measure]::Reload($log, $says); Start-Sleep -Milliseconds 300 })
            $usedCycles = [Measure]::Cycles($runtime.Handle) - $cycles
            $sorted = @($times | Sort-Object)
            $row.reloadMs = ($times | Measure-Object -Average).Average
            $row.reloadMedianMs = ($sorted[[Math]::Floor(($sorted.Count - 1) / 2)] + $sorted[[Math]::Ceiling(($sorted.Count - 1) / 2)]) / 2
            $row.reloadLeastMs = $sorted[0]
            $row.reloadMostMs = $sorted[-1]
            $row.reloadCpuMs = 1000 * $usedCycles / $CycleRate / $Reloads
            $runtime.Refresh()
            $row.reloadedPeakWorkingSetBytes = $runtime.PeakWorkingSet64
            $row.reloadedPeakCommitBytes = $runtime.PeakPagedMemorySize64
            $row.reloadedCommitBytes = $runtime.PrivateMemorySize64
        }

        Set-Trace $roaming $true
        Wait-Log $log 'the trace records to' $runtime
        Start-Sleep -Seconds 5
        Set-Trace $roaming $false
        Wait-Log $log 'the trace stopped' $runtime
        $trace = Read-Trace $local $Scene
        foreach ($name in $trace.Keys) { $row[$name] = $trace[$name] }
        $unread = @(Select-String -Path $log -SimpleMatch -Pattern 'cannot be read', 'cannot be captured', 'capture ended badly', 'is not read')
        $row.problems = $unread.Count
        if ($unread.Count -gt 0) { Write-Output "problem in $($Scene.Name), $($Build): $($unread[0].Line)" }
        Write-Output "DATA $(ConvertTo-Json $row -Compress)"
    }
    catch {
        $script:failures += "$($Scene.Name), $($Build): $($_.Exception.Message) $($_.ScriptStackTrace)"
        Write-Output "FAILED $($script:failures[-1])"
        if (Test-Path $log) { Get-Content $log -Tail 20 | ForEach-Object { "  log: $_" } }
    }
    finally {
        foreach ($process in $runtime, $probe) {
            if ($null -ne $process -and -not $process.HasExited) { Stop-Process -Id $process.Id -ErrorAction SilentlyContinue; $process.WaitForExit() }
        }
    }
}

$scenes = @(foreach ($count in 1, 10, 50) {
    @{ Name = "$count numbers, all still"; Kind = 'numbers'; Many = $count; Moving = 0; Ground = 'still'; Reload = $true }
    if ($count -gt 1) { @{ Name = "$count numbers, one changing"; Kind = 'numbers'; Many = $count; Moving = 1; Ground = 'still'; Reload = $false } }
    @{ Name = "$count numbers, all changing"; Kind = 'numbers'; Many = $count; Moving = $count; Ground = 'still'; Reload = $false }
    @{ Name = "$count numbers, one changing, moving background"; Kind = 'numbers'; Many = $count; Moving = 1; Ground = 'moving'; Reload = $false }
})
$scenes += @{ Name = '10 bars, one changing'; Kind = 'bars'; Many = 10; Moving = 1; Ground = 'still'; Reload = $false }

$script:failures = @()
$exes = @{ before = (Resolve-Path $Before).Path; after = (Resolve-Path $After).Path }
$CycleRate = [Measure]::Rate()
Write-Output "machine: $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name), $env:NUMBER_OF_PROCESSORS threads, $('{0:N0}' -f ($CycleRate / 1e6)) MHz cycle rate"
$turn = 0
foreach ($scene in $scenes | Where-Object { $_.Name -match $Only }) {
    $order = if ($turn % 2 -eq 0) { 'before', 'after' } else { 'after', 'before' }
    foreach ($build in $order) { Measure-Scene $build $exes[$build] $scene }
    $turn += 1
}
Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
if ($script:failures.Count -gt 0) { Write-Output "$($script:failures.Count) failed"; exit 1 }
