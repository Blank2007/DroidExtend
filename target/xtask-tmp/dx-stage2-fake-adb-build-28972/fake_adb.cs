// Fake adb used by the stage-2 independent verification tests (Rust + Python).
// Compiled on the fly with the .NET Framework csc.exe; speaks the tiny
// rule-file protocol described in rust/dx-device/tests/stage2_contract.rs.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;

class FakeAdb
{
    static readonly UTF8Encoding Utf8 = new UTF8Encoding(false);

    static bool Glob(string pattern, string text)
    {
        int p = 0, t = 0, star = -1, mark = 0;
        while (t < text.Length)
        {
            if (p < pattern.Length && pattern[p] == text[t]) { p++; t++; }
            else if (p < pattern.Length && pattern[p] == '*') { star = p; p++; mark = t; }
            else if (star >= 0) { p = star + 1; mark++; t = mark; }
            else return false;
        }
        while (p < pattern.Length && pattern[p] == '*') p++;
        return p == pattern.Length;
    }

    static int Main(string[] args)
    {
        string dir = AppDomain.CurrentDomain.BaseDirectory;
        string cmdline = string.Join(" ", args);
        try
        {
            File.AppendAllText(Path.Combine(dir, "fake-adb.calls"), cmdline + "\n", Utf8);
            File.WriteAllText(Path.Combine(dir, "fake-adb.pid"), Process.GetCurrentProcess().Id.ToString(), Utf8);
        }
        catch (Exception) { }
        if (args.Length > 0 && args[0] == "print-env")
        {
            Console.WriteLine("TMP=" + Environment.GetEnvironmentVariable("TMP"));
            Console.WriteLine("TEMP=" + Environment.GetEnvironmentVariable("TEMP"));
            return 0;
        }
        string rulesPath = Path.Combine(dir, "fake-adb.rules");
        if (!File.Exists(rulesPath))
        {
            Console.Error.WriteLine("fake-adb: missing rules file");
            return 3;
        }
        string raw = File.ReadAllText(rulesPath, Encoding.UTF8).Replace("\r\n", "\n").Replace("\r", "\n");
        string[] lines = raw.Split('\n');
        if (lines.Length > 0 && lines[lines.Length - 1].Length == 0)
        {
            Array.Resize(ref lines, lines.Length - 1);
        }
        int i = 0;
        while (i < lines.Length)
        {
            if (!lines[i].StartsWith("#MATCH ")) { i++; continue; }
            string pattern = lines[i].Substring(7);
            int code = 0;
            int sleepMs = 0;
            bool inOut = false;
            string spawn = null;
            long fillBytes = 0;
            List<byte> rawBytes = null;
            List<string> outs = new List<string>();
            List<string> errs = new List<string>();
            i++;
            while (i < lines.Length && !lines[i].StartsWith("#MATCH "))
            {
                string l = lines[i];
                if (l == "#OUT") { inOut = true; i++; continue; }
                if (l.StartsWith("#ERR")) { inOut = false; errs.Add(l.Length > 5 ? l.Substring(5) : ""); i++; continue; }
                if (l.StartsWith("#CODE ")) { inOut = false; code = int.Parse(l.Substring(6).Trim()); i++; continue; }
                if (l.StartsWith("#SLEEP ")) { inOut = false; sleepMs = int.Parse(l.Substring(7).Trim()); i++; continue; }
                if (l.StartsWith("#SPAWN ")) { inOut = false; spawn = l.Substring(7).Trim(); i++; continue; }
                if (l.StartsWith("#FILL ")) { inOut = false; fillBytes = long.Parse(l.Substring(6).Trim()); i++; continue; }
                if (l.StartsWith("#BYTES "))
                {
                    inOut = false;
                    rawBytes = new List<byte>();
                    string[] hex = l.Substring(7).Trim().Split(new char[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
                    for (int h = 0; h < hex.Length; h++) rawBytes.Add(Convert.ToByte(hex[h], 16));
                    i++;
                    continue;
                }
                if (inOut) { outs.Add(l); }
                i++;
            }
            if (!Glob(pattern, cmdline)) continue;
            if (spawn != null)
            {
                int sp = spawn.IndexOf(' ');
                string exe = sp < 0 ? spawn : spawn.Substring(0, sp);
                string sargs = sp < 0 ? "" : spawn.Substring(sp + 1);
                if (exe.IndexOf('\\') < 0 && exe.IndexOf('/') < 0)
                {
                    string sys = Path.Combine(Environment.SystemDirectory, exe);
                    if (File.Exists(sys)) exe = sys;
                    else if (File.Exists(sys + ".exe")) exe = sys + ".exe";
                }
                ProcessStartInfo psi = new ProcessStartInfo(exe, sargs);
                psi.CreateNoWindow = true;
                psi.UseShellExecute = false;
                psi.WindowStyle = ProcessWindowStyle.Hidden;
                Process child = Process.Start(psi);
                try { File.WriteAllText(Path.Combine(dir, "fake-adb.childpid"), child.Id.ToString(), Utf8); } catch (Exception) { }
            }
            if (sleepMs > 0) Thread.Sleep(sleepMs);
            for (int k = 0; k < errs.Count; k++) Console.Error.WriteLine(errs[k]);
            if (fillBytes > 0)
            {
                Stream stdout = Console.OpenStandardOutput();
                byte[] chunk = new byte[65536];
                for (int b = 0; b < chunk.Length; b++) chunk[b] = (byte)('a' + (b % 26));
                long left = fillBytes;
                while (left > 0)
                {
                    int n = (int)Math.Min(left, (long)chunk.Length);
                    stdout.Write(chunk, 0, n);
                    left -= n;
                }
                stdout.Flush();
            }
            if (rawBytes != null)
            {
                Stream stdout = Console.OpenStandardOutput();
                stdout.Write(rawBytes.ToArray(), 0, rawBytes.Count);
                stdout.Flush();
            }
            for (int k = 0; k < outs.Count; k++) Console.WriteLine(outs[k]);
            Console.Out.Flush();
            Console.Error.Flush();
            return code;
        }
        Console.Error.WriteLine("fake-adb: no rule matches: " + cmdline);
        return 3;
    }
}
