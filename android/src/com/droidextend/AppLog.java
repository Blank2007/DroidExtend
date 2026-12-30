package com.droidextend;

import android.content.Context;
import android.util.Log;

import java.io.File;
import java.io.FileOutputStream;
import java.io.FileWriter;
import java.io.RandomAccessFile;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

/**
 * Logging that the user can switch off.
 *
 * Logcat is always written -- it costs nothing, it is thrown away by the
 * system, and it is the only thing available when the app dies before the UI
 * exists.  The *file* is the part that grows, survives, and needs a cable to
 * retrieve, so that is the part behind the toggle.  Writes happen on a single
 * background thread: the streaming thread must never wait on storage.
 *
 * The file lands in the app's own external directory, so it needs no storage
 * permission on any API level:
 *
 *     /sdcard/Android/data/com.droidextend/files/DroidExtend.log
 */
public final class AppLog {

    private static final String TAG = "DroidExtend";
    private static final String NAME = "DroidExtend.log";
    /** 文件超过这个大小就丢掉最旧的一半：留在手机上的日志不该无限长。 */
    private static final long MAX_BYTES = 512L * 1024L;
    private static final long KEEP_BYTES = 256L * 1024L;
    private static final SimpleDateFormat STAMP =
            new SimpleDateFormat("MM-dd HH:mm:ss.SSS", Locale.US);
    private static final ExecutorService IO = Executors.newSingleThreadExecutor();

    private static volatile boolean enabled = false;
    private static volatile File file;

    private AppLog() {
    }

    /** Point the logger at this app's external files directory. */
    public static void init(Context ctx) {
        try {
            File dir = ctx.getExternalFilesDir(null);
            if (dir != null) {
                file = new File(dir, NAME);
            }
        } catch (Exception ignored) {
        }
    }

    public static synchronized void setEnabled(boolean on) {
        if (on == enabled) {
            return;
        }
        enabled = on;
        // 开关这两行必须无条件落盘：关掉开关时 enabled 已经变成 false，
        // 再走 write() 就被挡在门外，「已关闭」的标记永远写不进去。
        append(on ? "=== logging enabled ===" : "=== logging disabled ===");
    }

    public static boolean enabled() {
        return enabled;
    }

    public static String path() {
        File f = file;
        return f == null ? "" : f.getAbsolutePath();
    }

    public static void clear() {
        final File f = file;
        if (f == null) {
            return;
        }
        IO.execute(new Runnable() {
            public void run() {
                try {
                    new FileWriter(f, false).close();
                } catch (Exception ignored) {
                }
            }
        });
    }

    /** 等待已经排队的写入落盘。切开关或清空之后要马上重读文件时调用。 */
    public static void flush() {
        try {
            IO.submit(new Runnable() {
                public void run() {
                }
            }).get(2, TimeUnit.SECONDS);
        } catch (Exception ignored) {
        }
    }

    public static void i(String msg) {
        Log.i(TAG, msg);
        write(msg);
    }

    public static void w(String msg) {
        Log.w(TAG, msg);
        write(msg);
    }

    public static void w(String msg, Throwable t) {
        Log.w(TAG, msg, t);
        write(msg + " : " + t);
    }

    private static void write(final String msg) {
        if (!enabled) {
            return;
        }
        append(msg);
    }

    private static void append(final String msg) {
        final File f = file;
        if (f == null) {
            return;
        }
        final String line = STAMP.format(new Date()) + "  " + msg + "\n";
        IO.execute(new Runnable() {
            public void run() {
                FileWriter w = null;
                try {
                    w = new FileWriter(f, true);
                    w.write(line);
                } catch (Exception ignored) {
                    // a full or unmounted card must not break the stream
                } finally {
                    if (w != null) {
                        try {
                            w.close();
                        } catch (Exception ignored) {
                        }
                    }
                }
                trimIfNeeded(f);
            }
        });
    }

    /**
     * 文件长过 [MAX_BYTES] 后只留后面约 [KEEP_BYTES]，从换行处切开，免得留下半行。
     * 只在 IO 线程里调用，此时没有别的写入者。读写失败一律吞掉，
     * 日志文件的问题不能影响投屏。
     */
    private static void trimIfNeeded(File f) {
        try {
            long len = f.length();
            if (len <= MAX_BYTES) {
                return;
            }
            long start = Math.max(0L, len - KEEP_BYTES);
            byte[] tail;
            RandomAccessFile in = new RandomAccessFile(f, "r");
            try {
                if (start > 0) {
                    in.seek(start - 1);
                    if (in.read() != '\n') {
                        while (true) {
                            int b = in.read();
                            if (b == -1 || b == '\n') {
                                break;
                            }
                        }
                    }
                } else {
                    in.seek(0);
                }
                long from = in.getFilePointer();
                int n = (int) (in.length() - from);
                if (n <= 0) {
                    // 尾部一个换行都没有（比如文件里是一整行超长文本）：退回到 start 硬切，
                    // 至少还能把文件缩回来，而不是白跑一趟什么都不做。
                    from = start;
                    in.seek(from);
                    n = (int) (in.length() - from);
                }
                if (n <= 0) {
                    return;
                }
                tail = new byte[n];
                in.readFully(tail);
            } finally {
                in.close();
            }
            byte[] head = (STAMP.format(new Date()) + "  === 日志超过 512 KB，已自动丢弃最旧的内容 ===\n")
                    .getBytes("UTF-8");
            File tmp = new File(f.getParentFile(), NAME + ".tmp");
            FileOutputStream out = new FileOutputStream(tmp, false);
            try {
                out.write(head);
                out.write(tail);
            } finally {
                out.close();
            }
            if (!tmp.renameTo(f)) {
                // 个别文件系统不允许覆盖式改名：退回直接重写原文件。
                FileOutputStream fb = new FileOutputStream(f, false);
                try {
                    fb.write(head);
                    fb.write(tail);
                } finally {
                    fb.close();
                }
                tmp.delete();
            }
        } catch (Exception ignored) {
        }
    }
}
