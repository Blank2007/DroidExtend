package com.droidextend;

import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CopyOnWriteArraySet;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * Stage 3 wireless LAN client (see docs/WIRELESS_LAN_PLAN.md and the protocol
 * contract). One process-wide instance owns:
 *
 *   - a UDP socket bound to 0.0.0.0:[lan_port] (default 27185),
 *   - a sender thread that announces this phone every 1.5 s to the limited
 *     broadcast address, every non-loopback IPv4 interface's subnet broadcast
 *     and every manually added target (unicast),
 *   - a receiver thread that turns PC "ack" beacons into the nearby list and
 *     answers "pair_begin" / "pair_request" / "forget_request" datagrams,
 *   - the 120 s pairing-code window (LanProtocol.PairingSession), opened on
 *     demand by a PC's pair_begin, and the persistent pairing, manual-target
 *     and active-session records.
 *
 * Callers get(Context), start() it (the cast panel and MainActivity do so) and
 * register a Listener; callbacks arrive on the main thread. A pair_begin opens
 * PairActivity on the main thread to show the code. The socket is deliberately
 * left running when an Activity goes away so pairing replies and acks keep
 * working while the process lives. Codes, tokens and nonces never touch AppLog
 * or logcat; only token-free warning messages (for example a pairing entry
 * whose token cannot be decrypted) are logged.
 *
 * 安全策略（issue #9 第一批审查）：未认证的 UDP 报文只能触发受限行为——
 *   - ack 只写入内存用于在线/附近显示，不改写已保存配对记录的 IP/端口；
 *     已配对 PC 换了地址或端口需要重新配对，或在手机上手动添加目标；
 *   - connect_req 只接受来源 IP 等于已配对 ip、且源端口等于已保存 LAN 端口
 *     （lanPort 在 1..65535 时）的请求；
 *   - pair_begin 必须最近（ACK_TTL_MS 内）见过来自同一 IP、同一 pcId 的 ack
 *     才可能打开配对窗口；用户刚取消的 PC 在 PAIR_CANCEL_COOLDOWN_MS 内被
 *     静默忽略；新窗口全局至少间隔 PAIR_BEGIN_MIN_INTERVAL_MS（同一 PC 活跃
 *     窗口的重传仍幂等回同一个 nonce）。
 *
 * The pure-Java protocol (KDF, proofs, sealing, message parsing, pairing state
 * machine) lives in LanProtocol.java and is covered by android/test.
 */
public final class LanClient {

    /** Intent extra telling MainActivity to start a wireless session from the active pairing. */
    public static final String EXTRA_WIRELESS = "wireless";
    /** App-internal broadcast: stop the running wireless stream and finish MainActivity. */
    public static final String ACTION_DISCONNECT = "com.droidextend.action.DISCONNECT_WIRELESS";

    /** A PC that has not sent an ack for this long is removed from the nearby list. */
    public static final long ACK_TTL_MS = 5000;
    /** 用户取消配对后，同一 PC 在此冷却时间内再次 pair_begin 会被静默忽略。 */
    private static final long PAIR_CANCEL_COOLDOWN_MS = 20000;
    /** 全局“新配对窗口”最小开启间隔；同一 PC 活跃窗口内的重传不受此限。 */
    private static final long PAIR_BEGIN_MIN_INTERVAL_MS = 10000;
    private static final int ANNOUNCE_INTERVAL_MS = 1500;
    private static final String SP_NAME = "droidextend_wireless";
    private static final String TAG = "DroidExtend";
    private static final String KEY_DEVICE_ID = "device_id";
    private static final String KEY_PAIRINGS = "pairings";
    private static final String KEY_MANUAL = "manual_targets";
    private static final String KEY_ACTIVE_PC = "active_pc";
    private static final String KEY_LAN_PORT = "lan_port";

    /** Callback: some visible state changed. Always invoked on the main thread. */
    public interface Listener {
        void onLanChanged();
    }

    /** One PC seen via ack within the last ACK_TTL_MS. */
    public static final class Nearby {
        public final String id;
        public final String name;
        public final String ver;
        public final String ip;
        public final int lanPort;
        public final int hostPort;
        public final int touchPort;
        public final boolean paired;
        public final long lastSeenAgeMs;

        Nearby(String id, String name, String ver, String ip, int lanPort, int hostPort, int touchPort,
               boolean paired, long lastSeenAgeMs) {
            this.id = id;
            this.name = name;
            this.ver = ver;
            this.ip = ip;
            this.lanPort = lanPort;
            this.hostPort = hostPort;
            this.touchPort = touchPort;
            this.paired = paired;
            this.lastSeenAgeMs = lastSeenAgeMs;
        }
    }

    /** A stored pairing plus live flags. tokenHex is the 64-hex wireless token. */
    public static final class Paired {
        public final String pcId;
        public final String pcName;
        public final String ip;
        public final String tokenHex;
        public final int hostPort;
        public final int touchPort;
        public final int lanPort;
        /** An ack from this PC arrived within ACK_TTL_MS. */
        public final boolean online;
        /** MainActivity reports that it is currently streaming from this PC. */
        public final boolean connected;

        Paired(String pcId, String pcName, String ip, String tokenHex, int hostPort, int touchPort,
               int lanPort, boolean online, boolean connected) {
            this.pcId = pcId;
            this.pcName = pcName;
            this.ip = ip;
            this.tokenHex = tokenHex;
            this.hostPort = hostPort;
            this.touchPort = touchPort;
            this.lanPort = lanPort;
            this.online = online;
            this.connected = connected;
        }

        /** True when this record has everything MainActivity needs to connect. */
        public boolean isUsable() {
            return pcId != null && !pcId.isEmpty() && ip != null && !ip.isEmpty()
                    && hostPort > 0 && hostPort <= 65535 && touchPort > 0 && touchPort <= 65535
                    && tokenHex != null && tokenHex.length() == 64;
        }
    }

    /** A manually added target (IP[:port]) and whether an ack arrived from that IP recently. */
    public static final class Manual {
        public final String host;
        public final int port;
        public final boolean discovered;
        public final String name;
        public final String ver;
        public final String pcId;
        public final boolean paired;

        Manual(String host, int port, boolean discovered, String name, String ver, String pcId, boolean paired) {
            this.host = host;
            this.port = port;
            this.discovered = discovered;
            this.name = name;
            this.ver = ver;
            this.pcId = pcId;
            this.paired = paired;
        }
    }

    private static final class Ack {
        String id = "";
        String name = "";
        String ver = "";
        String ip = "";
        int lanPort = LanProtocol.DEFAULT_LAN_PORT;
        int hostPort = LanProtocol.DEFAULT_HOST_PORT;
        int touchPort = LanProtocol.DEFAULT_TOUCH_PORT;
        long lastSeen;
    }

    private static LanClient instance;

    /** The process-wide instance (never null). Does not start any thread. */
    public static LanClient get(Context context) {
        if (context == null) {
            throw new IllegalArgumentException("context");
        }
        synchronized (LanClient.class) {
            if (instance == null) {
                instance = new LanClient(context.getApplicationContext());
            }
            return instance;
        }
    }

    private final Context app;
    private final SharedPreferences sp;
    private final SecureRandom rng = new SecureRandom();
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Set<Listener> listeners = new CopyOnWriteArraySet<Listener>();
    private final AtomicBoolean notifyPending = new AtomicBoolean(false);

    private final Object stateLock = new Object();   // acks, acksByIp
    private final Object pairLock = new Object();    // session
    private final Object storeLock = new Object();   // SharedPreferences records
    private final Object sendLock = new Object();    // announceRequested + sender wait
    private final Object startLock = new Object();   // socket, thread life cycle

    private final String deviceId;
    private final String deviceName;
    private final String appVersion;
    private final LanProtocol.PairingSession pairingSession;
    // 配对防滥用状态：仅在 pairLock 内读写。
    /** 用户在手机上取消配对的那个 PC；在 pairCooldownUntil 之前其 pair_begin 被静默忽略。 */
    private String pairCooldownPcId;
    private long pairCooldownUntil;
    /** 上一次真正打开新配对窗口的时刻；-1 表示尚未打开过。 */
    private long lastPairWindowOpenedAt = -1;
    /**
     * Outcome of the last pair_request the phone answered inside the current
     * code window: "" (nothing yet), "ok:&lt;pc name&gt;" or one of the
     * LanProtocol.REASON_* values. Never contains key material.
     */
    private volatile String lastPairOutcome = "";

    private final Map<String, Ack> acks = new HashMap<String, Ack>();
    private final Map<String, Ack> acksByIp = new HashMap<String, Ack>();

    private DatagramSocket socket;
    private volatile boolean running;
    private volatile int boundPort = LanProtocol.DEFAULT_LAN_PORT;
    private volatile String lastError;
    /** PC that asked us to connect (connect_req); consumed by the UI controller. */
    private volatile String pendingConnectPcId;
    private Thread receiverThread;
    private Thread senderThread;
    private boolean announceRequested;
    private volatile String streamingPcId;

    private LanClient(Context applicationContext) {
        app = applicationContext;
        sp = app.getSharedPreferences(SP_NAME, Context.MODE_PRIVATE);
        String id = sp.getString(KEY_DEVICE_ID, "");
        if (!isLowerHex(id, 32)) {
            id = LanProtocol.randomHex(rng, 16);
            sp.edit().putString(KEY_DEVICE_ID, id).apply();
        }
        deviceId = id;
        String model = Build.MODEL == null ? "" : Build.MODEL.trim();
        deviceName = model.isEmpty() ? "Android" : model;
        appVersion = resolveVersion(app);
        pairingSession = new LanProtocol.PairingSession(deviceId, deviceName, new LanProtocol.Clock() {
            @Override public long now() {
                return SystemClock.elapsedRealtime();
            }
        }, rng);
    }

    private static String resolveVersion(Context context) {
        try {
            String v = context.getPackageManager().getPackageInfo(context.getPackageName(), 0).versionName;
            return v == null ? "" : v;
        } catch (Exception e) {
            return "";
        }
    }

    private static boolean isLowerHex(String s, int len) {
        if (s == null || s.length() != len) {
            return false;
        }
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) {
                return false;
            }
        }
        return true;
    }

    // ------------------------------------------------------------- life cycle / listeners

    /**
     * Bind the UDP socket and start the announce/receive threads. Idempotent;
     * on a bind failure the error is kept in {@link #lastError()} and a later
     * call retries.
     */
    public void start() {
        synchronized (startLock) {
            if (running) {
                return;
            }
            lastError = null;
            int port = LanProtocol.DEFAULT_LAN_PORT;
            try {
                port = sp.getInt(KEY_LAN_PORT, LanProtocol.DEFAULT_LAN_PORT);
            } catch (Throwable ignored) { }
            if (port < 1 || port > 65535) {
                port = LanProtocol.DEFAULT_LAN_PORT;
            }
            DatagramSocket s = null;
            try {
                s = new DatagramSocket(null);
                s.setReuseAddress(true);
                s.setBroadcast(true);
                s.bind(new InetSocketAddress("0.0.0.0", port));
                s.setSoTimeout(500);
            } catch (Throwable e) {
                if (s != null) {
                    try { s.close(); } catch (Throwable ignored) { }
                }
                socket = null;
                running = false;
                lastError = "无法监听 UDP 端口 " + port + "：" + e.getMessage();
                notifyChanged();
                return;
            }
            socket = s;
            boundPort = s.getLocalPort();
            running = true;
            receiverThread = new Thread(new Runnable() {
                @Override public void run() { receiveLoop(); }
            }, "dx-lan-recv");
            receiverThread.setDaemon(true);
            senderThread = new Thread(new Runnable() {
                @Override public void run() { sendLoop(); }
            }, "dx-lan-send");
            senderThread.setDaemon(true);
            receiverThread.start();
            senderThread.start();
        }
        notifyChanged();
    }

    /** Stop the threads and close the socket. Pairings and the active session are kept. */
    public void stop() {
        Thread r;
        Thread s;
        DatagramSocket old;
        synchronized (startLock) {
            if (!running && socket == null) {
                return;
            }
            running = false;
            old = socket;
            socket = null;
            r = receiverThread;
            s = senderThread;
            receiverThread = null;
            senderThread = null;
        }
        wakeSender();
        if (old != null) {
            try { old.close(); } catch (Throwable ignored) { }
        }
        if (r != null) {
            r.interrupt();
        }
        if (s != null) {
            s.interrupt();
        }
        notifyChanged();
    }

    /** Re-read the configured port and restart the socket if it changed (or was stopped). */
    public void restart() {
        stop();
        start();
    }

    public boolean isRunning() {
        return running;
    }

    /** Human-readable reason the socket could not be opened, or null. */
    public String lastError() {
        return lastError;
    }

    /** UDP port the socket is actually bound to (default 27185 before start). */
    public int boundPort() {
        return boundPort;
    }

    public void addListener(Listener l) {
        if (l != null) {
            listeners.add(l);
            notifyChanged();
        }
    }

    public void removeListener(Listener l) {
        if (l != null) {
            listeners.remove(l);
        }
    }

    /** Coalesced change notification to the main thread. */
    public void notifyChanged() {
        if (listeners.isEmpty()) {
            notifyPending.set(false);
            return;
        }
        if (!notifyPending.compareAndSet(false, true)) {
            return;
        }
        main.post(new Runnable() {
            @Override public void run() {
                notifyPending.set(false);
                for (Listener l : listeners) {
                    try {
                        l.onLanChanged();
                    } catch (Throwable ignored) { }
                }
            }
        });
    }

    // ------------------------------------------------------------- pairing code window

    /**
     * Dismisses the current code window immediately (the UI's cancel button).
     * Pairing itself is always initiated by a PC's pair_begin datagram.
     * 取消后原 PC 在 PAIR_CANCEL_COOLDOWN_MS 内再次 pair_begin 会被静默忽略，
     * 避免用户刚点取消就又被同一台 PC 弹窗。
     */
    public void cancelPairing() {
        synchronized (pairLock) {
            String cancelledPcId = pairingSession.pcId();
            pairingSession.cancel();
            lastPairOutcome = "";
            if (cancelledPcId != null && !cancelledPcId.isEmpty()) {
                pairCooldownPcId = cancelledPcId;
                pairCooldownUntil = SystemClock.elapsedRealtime() + PAIR_CANCEL_COOLDOWN_MS;
            }
        }
        notifyChanged();
    }

    /** True while a pairing code window is open. */
    public boolean pairingActive() {
        synchronized (pairLock) {
            return pairingSession.isActive();
        }
    }

    /** Display form "482 913", or null when not pairing. */
    public String pairingCode() {
        synchronized (pairLock) {
            return pairingSession.formattedCode();
        }
    }

    /** The PC that asked for the code on screen, or null when no window is live. */
    public String pairingPcId() {
        synchronized (pairLock) {
            return pairingSession.pcId();
        }
    }

    /** Display name of the PC that asked for the code, or null when no window is live. */
    public String pairingPcName() {
        synchronized (pairLock) {
            return pairingSession.pcName();
        }
    }

    public int pairingRemainingSeconds() {
        synchronized (pairLock) {
            return pairingSession.remainingSeconds();
        }
    }

    public int pairingRemainingMillis() {
        synchronized (pairLock) {
            return pairingSession.remainingMillis();
        }
    }

    /**
     * Result of the last pair_request answered in the current code window, for
     * the UI only: "" when nothing happened yet, "ok:&lt;name&gt;" after a
     * successful pairing, otherwise the pair_fail reason ("code", "expired",
     * "locked", "busy"). Cleared when a PC opens a new window or it is cancelled.
     */
    public String lastPairOutcome() {
        return lastPairOutcome;
    }

    // ------------------------------------------------------------- nearby / paired / manual views

    private void pruneAcksLocked(long now) {
        for (Iterator<Map.Entry<String, Ack>> it = acks.entrySet().iterator(); it.hasNext(); ) {
            Ack a = it.next().getValue();
            if (now - a.lastSeen > ACK_TTL_MS) {
                it.remove();
            }
        }
        for (Iterator<Map.Entry<String, Ack>> it = acksByIp.entrySet().iterator(); it.hasNext(); ) {
            Ack a = it.next().getValue();
            if (now - a.lastSeen > ACK_TTL_MS) {
                it.remove();
            }
        }
    }

    private List<Ack> liveAcks() {
        long now = SystemClock.elapsedRealtime();
        synchronized (stateLock) {
            pruneAcksLocked(now);
            return new ArrayList<Ack>(acks.values());
        }
    }

    /** PCs whose ack arrived within the last 5 seconds, sorted by name. */
    public List<Nearby> nearby() {
        long now = SystemClock.elapsedRealtime();
        List<Ack> live = liveAcks();
        List<Paired> stored = storedPairings();
        List<Nearby> out = new ArrayList<Nearby>();
        for (Ack a : live) {
            out.add(new Nearby(a.id, a.name, a.ver, a.ip, a.lanPort, a.hostPort, a.touchPort,
                    findPairingIn(stored, a.id) != null, Math.max(0, now - a.lastSeen)));
        }
        Collections.sort(out, new Comparator<Nearby>() {
            @Override public int compare(Nearby x, Nearby y) {
                int c = x.name.compareToIgnoreCase(y.name);
                return c != 0 ? c : x.ip.compareTo(y.ip);
            }
        });
        return out;
    }

    /** Stored pairings with live online/connected flags, in the order they were paired. */
    public List<Paired> paired() {
        List<Paired> stored = storedPairings();
        List<Ack> live = liveAcks();
        String stream = streamingPcId;
        List<Paired> out = new ArrayList<Paired>();
        for (Paired p : stored) {
            boolean online = false;
            for (Ack a : live) {
                if (a.id.equals(p.pcId)) {
                    online = true;
                    break;
                }
            }
            out.add(new Paired(p.pcId, p.pcName, p.ip, p.tokenHex, p.hostPort, p.touchPort, p.lanPort,
                    online, p.pcId.equals(stream)));
        }
        return out;
    }

    /** Manually added targets with their live "discovered" state. */
    public List<Manual> manualTargets() {
        List<LanProtocol.Target> targets = readTargets();
        List<Paired> stored = storedPairings();
        List<Manual> out = new ArrayList<Manual>();
        long now = SystemClock.elapsedRealtime();
        synchronized (stateLock) {
            pruneAcksLocked(now);
            for (LanProtocol.Target t : targets) {
                Ack a = acksByIp.get(t.host);
                if (a == null) {
                    out.add(new Manual(t.host, t.port, false, "", "", "", false));
                } else {
                    out.add(new Manual(t.host, t.port, true, a.name, a.ver, a.id,
                            findPairingIn(stored, a.id) != null));
                }
            }
        }
        return out;
    }

    // ------------------------------------------------------------- manual targets

    private List<LanProtocol.Target> readTargets() {
        synchronized (storeLock) {
            return LanProtocol.decodeTargets(sp.getString(KEY_MANUAL, ""));
        }
    }

    /**
     * Add an "IP" or "IP:port" target (port = discovery port, default 27185).
     * Returns false for an invalid/loopback address or a duplicate target.
     */
    public boolean addManualTarget(String text) {
        LanProtocol.Target t = LanProtocol.parseTarget(text);
        if (t == null) {
            return false;
        }
        synchronized (storeLock) {
            List<LanProtocol.Target> list = LanProtocol.decodeTargets(sp.getString(KEY_MANUAL, ""));
            for (LanProtocol.Target x : list) {
                if (x.equals(t)) {
                    return false;
                }
            }
            list.add(t);
            sp.edit().putString(KEY_MANUAL, LanProtocol.encodeTargets(list)).commit();
        }
        wakeSender();
        notifyChanged();
        return true;
    }

    public boolean removeManualTarget(String host, int port) {
        synchronized (storeLock) {
            List<LanProtocol.Target> list = LanProtocol.decodeTargets(sp.getString(KEY_MANUAL, ""));
            boolean removed = false;
            for (Iterator<LanProtocol.Target> it = list.iterator(); it.hasNext(); ) {
                LanProtocol.Target x = it.next();
                if (x.host.equals(host) && x.port == port) {
                    it.remove();
                    removed = true;
                }
            }
            if (!removed) {
                return false;
            }
            sp.edit().putString(KEY_MANUAL, LanProtocol.encodeTargets(list)).commit();
        }
        notifyChanged();
        return true;
    }

    // ------------------------------------------------------------- active session

    /** Make this paired PC the active wireless target. MainActivity is started separately. */
    public void connect(Paired p) {
        if (p == null) {
            return;
        }
        synchronized (storeLock) {
            sp.edit().putString(KEY_ACTIVE_PC, p.pcId).commit();
        }
        notifyChanged();
    }

    /**
     * The pairing record currently selected for a wireless session, or null.
     * A record pointing at a pairing that no longer exists is cleared.
     */
    public Paired activePairing() {
        synchronized (storeLock) {
            String id = sp.getString(KEY_ACTIVE_PC, "");
            if (id == null || id.isEmpty()) {
                return null;
            }
            Paired rec = findPairingIn(loadPairingsLocked(), id);
            if (rec == null) {
                sp.edit().remove(KEY_ACTIVE_PC).commit();
                return null;
            }
            return rec;
        }
    }

    public String activePcId() {
        Paired p = activePairing();
        return p == null ? null : p.pcId;
    }

    /**
     * The PC whose {@code connect_req} is waiting to be handled, or null.
     * Taking it clears the request so a redelivered datagram can ask again.
     */
    public String takeConnectRequest() {
        String id = pendingConnectPcId;
        pendingConnectPcId = null;
        return id;
    }

    /** Clear the active target: any target when pcId is null, otherwise only if it matches. */
    public void disconnect(String pcId) {
        synchronized (storeLock) {
            String cur = sp.getString(KEY_ACTIVE_PC, "");
            if (pcId == null || pcId.equals(cur)) {
                sp.edit().remove(KEY_ACTIVE_PC).commit();
            }
        }
        notifyChanged();
    }

    public void disconnect() {
        disconnect(null);
    }

    /** Called by MainActivity while its StreamClient reports streaming / disconnected. */
    public void setStreaming(String pcId, boolean streaming) {
        if (streaming) {
            streamingPcId = pcId;
        } else if (pcId == null || pcId.equals(streamingPcId)) {
            streamingPcId = null;
        }
        notifyChanged();
    }

    public boolean isStreaming(String pcId) {
        return pcId != null && pcId.equals(streamingPcId);
    }

    // ------------------------------------------------------------- persistence

    private List<Paired> storedPairings() {
        synchronized (storeLock) {
            return loadPairingsLocked();
        }
    }

    private Paired findPairing(String pcId) {
        if (pcId == null) {
            return null;
        }
        synchronized (storeLock) {
            return findPairingIn(loadPairingsLocked(), pcId);
        }
    }

    private static Paired findPairingIn(List<Paired> list, String pcId) {
        for (Paired p : list) {
            if (p.pcId.equals(pcId)) {
                return p;
            }
        }
        return null;
    }

    /** Caller must hold storeLock. */
    private List<Paired> loadPairingsLocked() {
        List<Paired> out = new ArrayList<Paired>();
        String raw = sp.getString(KEY_PAIRINGS, "");
        if (raw == null || raw.isEmpty()) {
            return out;
        }
        boolean hasLegacyPlaintext = false;
        try {
            JSONArray arr = new JSONArray(raw);
            for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.optJSONObject(i);
                if (o == null) {
                    continue;
                }
                String pcId = o.optString("pcId", "");
                String stored = o.optString("token", "");
                String ip = o.optString("ip", "");
                boolean legacy = PairingVaultCodec.isLegacyPlaintextToken(stored);
                if (legacy) {
                    hasLegacyPlaintext = true;
                }
                if (pcId.isEmpty() || ip.isEmpty()) {
                    continue;
                }
                String token;
                if (legacy) {
                    // 旧版明文令牌。
                    token = stored;
                } else if (PairingVaultCodec.isEncryptedToken(stored)) {
                    token = PairingVault.decryptToken(stored);
                    if (!PairingVaultCodec.isLegacyPlaintextToken(token)) {
                        // 坏密文/换机后密钥失效：跳过该条，其它条目不受影响。
                        Log.w(TAG, "pairings: skipped entry " + i + ": token decryption failed");
                        continue;
                    }
                } else {
                    Log.w(TAG, "pairings: skipped entry " + i + ": invalid token format");
                    continue;
                }
                String name = o.optString("pcName", pcId);
                if (name.isEmpty()) {
                    name = pcId;
                }
                int hp = clampPort(o.optInt("hostPort", LanProtocol.DEFAULT_HOST_PORT), LanProtocol.DEFAULT_HOST_PORT);
                int tp = clampPort(o.optInt("touchPort", LanProtocol.DEFAULT_TOUCH_PORT), LanProtocol.DEFAULT_TOUCH_PORT);
                int lp = clampPort(o.optInt("lanPort", LanProtocol.DEFAULT_LAN_PORT), LanProtocol.DEFAULT_LAN_PORT);
                out.add(new Paired(pcId, name, ip, token, hp, tp, lp, false, false));
            }
            if (hasLegacyPlaintext) {
                // 发现旧明文：整份列表回写一次密文；失败时存储里的旧数据保持不变。
                if (!migrateLegacyPairingsLocked(arr)) {
                    Log.w(TAG, "pairings: legacy token migration failed; keeping existing data");
                }
            }
        } catch (Throwable ignored) { }
        return out;
    }

    /**
     * 把原始 JSON 数组里仍是旧明文的 token 原地替换为 enc:v1:... 并 commit。
     * Caller must hold storeLock. 只有全部 token 加密成功且写入成功才返回 true；
     * 任何一步失败都不写入，存储里原来的明文记录保持原样（迁移失败不能丢配对）。
     */
    private boolean migrateLegacyPairingsLocked(JSONArray arr) {
        try {
            boolean changed = false;
            for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.optJSONObject(i);
                if (o == null) {
                    continue;
                }
                String token = o.optString("token", "");
                if (!PairingVaultCodec.isLegacyPlaintextToken(token)) {
                    continue;
                }
                String sealed = PairingVault.encryptToken(token);
                if (sealed == null) {
                    Log.w(TAG, "pairings: migration aborted, token encryption failed");
                    return false;
                }
                o.put("token", sealed);
                changed = true;
            }
            if (!changed) {
                return true;
            }
            boolean committed = sp.edit().putString(KEY_PAIRINGS, arr.toString()).commit();
            if (!committed) {
                Log.w(TAG, "pairings: migration commit failed");
            }
            return committed;
        } catch (Throwable e) {
            Log.w(TAG, "pairings: migration failed: " + e.getClass().getSimpleName());
            return false;
        }
    }

    private static int clampPort(int p, int fallback) {
        return (p >= 1 && p <= 65535) ? p : fallback;
    }

    /** Caller must hold storeLock. Returns true when the write reached persistent storage. */
    private boolean savePairingsLocked(List<Paired> list) {
        try {
            JSONArray arr = new JSONArray();
            for (Paired p : list) {
                // 先加密；任何一条失败就整体放弃写入，绝不把明文 token 落盘。
                String sealed = PairingVault.encryptToken(p.tokenHex);
                if (sealed == null) {
                    Log.w(TAG, "pairings: refusing to save, token encryption failed");
                    return false;
                }
                JSONObject o = new JSONObject();
                o.put("pcId", p.pcId);
                o.put("pcName", p.pcName);
                o.put("ip", p.ip);
                o.put("hostPort", p.hostPort);
                o.put("touchPort", p.touchPort);
                o.put("lanPort", p.lanPort);
                o.put("token", sealed);
                arr.put(o);
            }
            return sp.edit().putString(KEY_PAIRINGS, arr.toString()).commit();
        } catch (Throwable e) {
            Log.w(TAG, "pairings: save failed: " + e.getClass().getSimpleName());
            return false;
        }
    }

    private boolean savePairing(Paired rec) {
        synchronized (storeLock) {
            List<Paired> list = loadPairingsLocked();
            boolean replaced = false;
            for (int i = 0; i < list.size(); i++) {
                if (list.get(i).pcId.equals(rec.pcId)) {
                    list.set(i, rec);
                    replaced = true;
                    break;
                }
            }
            if (!replaced) {
                list.add(rec);
            }
            return savePairingsLocked(list);
        }
    }

    private void removePairing(String pcId) {
        synchronized (storeLock) {
            List<Paired> list = loadPairingsLocked();
            for (Iterator<Paired> it = list.iterator(); it.hasNext(); ) {
                if (it.next().pcId.equals(pcId)) {
                    it.remove();
                }
            }
            savePairingsLocked(list);
            if (pcId.equals(sp.getString(KEY_ACTIVE_PC, ""))) {
                sp.edit().remove(KEY_ACTIVE_PC).commit();
            }
        }
    }

    // ------------------------------------------------------------- UDP sender

    private void wakeSender() {
        synchronized (sendLock) {
            announceRequested = true;
            sendLock.notifyAll();
        }
    }

    private void sendLoop() {
        while (running) {
            try {
                sendAnnounces();
            } catch (Throwable ignored) { }
            synchronized (sendLock) {
                if (!running) {
                    break;
                }
                if (!announceRequested) {
                    try {
                        sendLock.wait(ANNOUNCE_INTERVAL_MS);
                    } catch (InterruptedException e) {
                        break;
                    }
                }
                announceRequested = false;
            }
        }
    }

    private void sendAnnounces() {
        DatagramSocket s = socket;
        if (s == null || !running) {
            return;
        }
        byte[] data = LanProtocol.buildAnnounce(deviceId, deviceName, appVersion, boundPort)
                .getBytes(StandardCharsets.UTF_8);
        // Limited broadcast: reaches every subnet the OS routes a broadcast to.
        sendTo(s, data, "255.255.255.255", boundPort);
        // Directed subnet broadcasts, one per non-loopback IPv4 interface
        // (there is no longer a single "the" Wi-Fi address: Tailscale, hotspots
        // and tethering all add interfaces).
        try {
            Enumeration<NetworkInterface> nis = NetworkInterface.getNetworkInterfaces();
            if (nis != null) {
                while (nis.hasMoreElements()) {
                    NetworkInterface ni = nis.nextElement();
                    try {
                        if (ni == null || !ni.isUp() || ni.isLoopback()) {
                            continue;
                        }
                        for (InterfaceAddress ia : ni.getInterfaceAddresses()) {
                            InetAddress a = ia.getAddress();
                            if (!(a instanceof Inet4Address) || a.isLoopbackAddress() || a.isAnyLocalAddress()) {
                                continue;
                            }
                            InetAddress b = ia.getBroadcast();
                            if (b instanceof Inet4Address) {
                                sendTo(s, data, b.getHostAddress(), boundPort);
                            }
                        }
                    } catch (Throwable ignored) { }
                }
            }
        } catch (Throwable ignored) { }
           // Unicast fallback. Campus / guest networks often put the phone and
           // the PC in different subnets (or drop broadcast altogether), while
           // unicast still routes between them. So in addition to the
           // broadcasts above, send the same announce straight to:
           //   1. every manually added target (IP or IP:port);
           //   2. every paired PC's stored pairing address (and discovery port);
           //   3. every PC whose ack we heard within the last few seconds.
           // The PC answers whichever announce arrives with a unicast ack back
           // to its source, so the ordinary ack handling below discovers it.
           Set<String> sent = new HashSet<String>();
           for (LanProtocol.Target t : readTargets()) {
               sendTo(s, data, t.host, t.port);
               sent.add(t.host + ":" + t.port);
           }
           for (Paired p : storedPairings()) {
               if (p == null || p.ip == null || p.ip.isEmpty()) {
                   continue;
               }
               int port = p.lanPort > 0 && p.lanPort <= 65535 ? p.lanPort : boundPort;
               if (sent.add(p.ip + ":" + port)) {
                   sendTo(s, data, p.ip, port);
               }
           }
           List<Ack> recent;
           synchronized (stateLock) {
               pruneAcksLocked(SystemClock.elapsedRealtime());
               recent = new ArrayList<Ack>(acks.values());
           }
           for (Ack a : recent) {
               if (a.ip == null || a.ip.isEmpty()) {
                   continue;
               }
               int port = a.lanPort > 0 && a.lanPort <= 65535 ? a.lanPort : boundPort;
               if (sent.add(a.ip + ":" + port)) {
                   sendTo(s, data, a.ip, port);
               }
           }
    }

    private void sendTo(DatagramSocket s, byte[] data, String host, int port) {
        try {
            s.send(new DatagramPacket(data, data.length, InetAddress.getByName(host), port));
        } catch (Throwable ignored) { }
    }

    private void sendRaw(String json, InetAddress addr, int port) {
        DatagramSocket s = socket;
        if (s == null || json == null) {
            return;
        }
        try {
            byte[] data = json.getBytes(StandardCharsets.UTF_8);
            s.send(new DatagramPacket(data, data.length, addr, port));
        } catch (Throwable ignored) { }
    }

    // ------------------------------------------------------------- UDP receiver

    private void receiveLoop() {
        byte[] buf = new byte[8192];
        while (running) {
            DatagramSocket s = socket;
            if (s == null) {
                break;
            }
            DatagramPacket p = new DatagramPacket(buf, buf.length);
            try {
                s.receive(p);
            } catch (SocketTimeoutException e) {
                continue;
            } catch (IOException e) {
                if (!running) {
                    break;
                }
                continue;
            } catch (Throwable e) {
                continue;
            }
            try {
                String text = new String(p.getData(), p.getOffset(), p.getLength(), StandardCharsets.UTF_8);
                LanProtocol.Message msg = LanProtocol.parse(text);
                if (msg == null) {
                    continue;
                }
                InetAddress src = p.getAddress();
                if (!(src instanceof Inet4Address)) {
                    continue;
                }
                if (LanProtocol.TYPE_ACK.equals(msg.type)) {
                    handleAck(msg, src.getHostAddress());
                } else if (LanProtocol.TYPE_PAIR_BEGIN.equals(msg.type)) {
                    handlePairBegin(msg, src, p.getPort());
                } else if (LanProtocol.TYPE_PAIR_REQUEST.equals(msg.type)) {
                    handlePairRequest(msg, src, p.getPort());
                } else if (LanProtocol.TYPE_FORGET_REQUEST.equals(msg.type)) {
                    handleForget(msg, src, p.getPort());
                } else if (LanProtocol.TYPE_CONNECT_REQUEST.equals(msg.type)) {
                    handleConnectRequest(msg, src, p.getPort());
                }
            } catch (Throwable ignored) {
                // A malformed or hostile datagram must never kill the receiver.
            }
        }
    }

    private void handleAck(LanProtocol.Message msg, String ip) {
        if (msg.id == null || msg.id.isEmpty()) {
            return;
        }
        long now = SystemClock.elapsedRealtime();
        Ack a = new Ack();
        a.id = msg.id;
        a.name = msg.name.isEmpty() ? msg.id : msg.name;
        a.ver = msg.ver;
        a.ip = ip;
        a.lanPort = lanPortOf(msg);
        a.hostPort = msg.hostPort;
        a.touchPort = msg.touchPort;
        a.lastSeen = now;
        synchronized (stateLock) {
            acks.put(a.id, a);
            acksByIp.put(ip, a);
            pruneAcksLocked(now);
        }
        // 未认证的 ack 只用于在线/附近显示，不能改写已保存配对记录的 ip/端口：
        // 否则任何主机都能借 ack.id 把手机引到自己的地址并骗走明文令牌。
        // 已配对 PC 的地址或端口变了，需要重新配对或在手机上手动添加目标。
        notifyChanged();
    }

    /**
     * A paired PC asks the phone to dial in. Unknown PCs are ignored; the
     * controller decides what to do with the request (it may already be
     * connected to that PC).
     * 未认证的 connect_req 只接受已配对地址和已保存 LAN 端口发来的：来源 IP 必须
     * 等于 paired.ip，paired.lanPort 在 1..65535 时源端口必须等于 paired.lanPort；
     * 否则静默忽略。
     */
    private void handleConnectRequest(LanProtocol.Message msg, InetAddress src, int srcPort) {
        String pcId = msg.pcId == null ? "" : msg.pcId.trim();
        if (pcId.isEmpty()) {
            return;
        }
        Paired paired = findPairing(pcId);
        if (paired == null) {
            return;
        }
        if (!src.getHostAddress().equals(paired.ip)) {
            return;
        }
        if (paired.lanPort >= 1 && paired.lanPort <= 65535 && srcPort != paired.lanPort) {
            return;
        }
        pendingConnectPcId = pcId;
        notifyChanged();
    }

    /**
     * Discovery port advertised by a PC. Rust `dx-lan` puts it in the generic
     * "port" field of ack / pair_request ({"port": lan_port, "host_port": ..,
     * "touch_port": ..}); an explicit "lan_port" wins when present.
     */
    private static int lanPortOf(LanProtocol.Message msg) {
        if (msg.hasLanPort && msg.lanPort >= 1 && msg.lanPort <= 65535) {
            return msg.lanPort;
        }
        if (msg.port >= 1 && msg.port <= 65535) {
            return msg.port;
        }
        return LanProtocol.DEFAULT_LAN_PORT;
    }

    /**
     * A PC asks this phone to show a pairing code. The first PC to ask owns the
     * live window; a retransmitted pair_begin from that same PC gets the same
     * nonce back without resetting the code or starting another dialog, while
     * any other PC is refused as "busy".
     * 未认证的 pair_begin 只有在最近（ACK_TTL_MS 内）收到过同一 IP、同一 id 的 ack
     * 时才可能打开窗口，否则静默忽略（不回 pair_begin_ok 也不回 pair_begin_fail）。
     * 用户刚在手机上取消的 PC 在 PAIR_CANCEL_COOLDOWN_MS 内同样被静默忽略；新窗口
     * 的开启全局至少间隔 PAIR_BEGIN_MIN_INTERVAL_MS，间隔不足时回 pair_begin_fail
     * (busy)，但同一 PC 活跃窗口的重传不受限，仍幂等回同一个 nonce。
     */
    private void handlePairBegin(LanProtocol.Message msg, InetAddress src, int srcPort) {
        if (msg.id == null || msg.id.isEmpty()) {
            return;
        }
        String srcIp = src.getHostAddress();
        // 门控 a)：必须最近见过来自同一 IP、同一 id 的 ack，否则静默忽略。
        synchronized (stateLock) {
            Ack a = acks.get(msg.id);
            if (a == null || a.ip == null || !a.ip.equals(srcIp)
                    || SystemClock.elapsedRealtime() - a.lastSeen > ACK_TTL_MS) {
                return;
            }
        }
        String reply;
        boolean ok;
        synchronized (pairLock) {
            long now = SystemClock.elapsedRealtime();
            // 门控 b)：用户刚取消的 PC 在冷却期内不能重新弹配对窗。
            if (pairCooldownPcId != null && now >= pairCooldownUntil) {
                pairCooldownPcId = null;
            }
            if (msg.id.equals(pairCooldownPcId) && now < pairCooldownUntil) {
                return;
            }
            boolean sameActive = pairingSession.isActive() && msg.id.equals(pairingSession.pcId());
            // 门控 c)：全局新窗口限流；同一 PC 的活跃窗口重传仍走幂等 begin。
            if (!sameActive && lastPairWindowOpenedAt >= 0
                    && now - lastPairWindowOpenedAt < PAIR_BEGIN_MIN_INTERVAL_MS) {
                reply = LanProtocol.buildPairBeginFail(msg.id, LanProtocol.REASON_BUSY);
            } else {
                ok = pairingSession.begin(msg.id, msg.name);
                if (!ok) {
                    reply = LanProtocol.buildPairBeginFail(msg.id, LanProtocol.REASON_BUSY);
                } else {
                    if (!sameActive) {
                        lastPairWindowOpenedAt = now;
                    }
                    reply = LanProtocol.buildPairBeginOk(msg.id, pairingSession.nonceHex(),
                            LanProtocol.PAIR_TTL_MS / 1000);
                    lastPairOutcome = "";
                }
            }
        }
        sendRaw(reply, src, srcPort);
        notifyChanged();
    }

    private void handlePairRequest(LanProtocol.Message msg, InetAddress src, int srcPort) {
        if (msg.id == null || msg.id.isEmpty()) {
            return;
        }
        LanProtocol.PairOutcome out;
        String reply;
        // Hold pairLock across the whole transition (session state, persistence,
        // lastPairOutcome). pairingActive() also locks pairLock, so the UI can
        // never observe "pairing ended" with the previous outcome still empty:
        // that race showed a stale "配对码已过期" notice right after success.
        synchronized (pairLock) {
            out = pairingSession.onPairRequest(msg);
            if (out == null || out.replyJson == null || out.replyJson.isEmpty()) {
                return; // not addressed to the code on screen: stay silent
            }
            reply = out.replyJson;
            if (out.ok) {
                String tokenHex = LanProtocol.hex(out.token);
                LanProtocol.wipe(out.token);
                String name = msg.name == null || msg.name.isEmpty() ? msg.id : msg.name;
                boolean saved = savePairing(new Paired(msg.id, name, src.getHostAddress(), tokenHex,
                        msg.hostPort, msg.touchPort, lanPortOf(msg), true, false));
                if (!saved) {
                    // Could not persist the token: do not claim success.
                    reply = LanProtocol.buildPairFail(deviceId, out.pcNonce, out.phoneNonce, LanProtocol.REASON_BUSY);
                    lastPairOutcome = LanProtocol.REASON_BUSY;
                } else {
                    lastPairOutcome = "ok:" + name;
                }
            } else {
                lastPairOutcome = out.reason == null ? "" : out.reason;
            }
        }
        sendRaw(reply, src, srcPort);
        notifyChanged();
    }

    private void handleForget(LanProtocol.Message msg, InetAddress src, int srcPort) {
        if (msg.id == null || msg.id.isEmpty()) {
            return;
        }
        synchronized (storeLock) {
            List<Paired> list = loadPairingsLocked();
            Paired rec = findPairingIn(list, msg.id);
            if (rec == null) {
                return;
            }
            byte[] token = LanProtocol.unhex(rec.tokenHex);
            if (token == null || !LanProtocol.verifyForget(token, msg.nonce, msg.proofBytes())) {
                return;
            }
            list.remove(rec);
            if (!savePairingsLocked(list)) {
                return;
            }
            if (msg.id.equals(sp.getString(KEY_ACTIVE_PC, ""))) {
                sp.edit().remove(KEY_ACTIVE_PC).commit();
            }
        }
        sendRaw(LanProtocol.buildForgetOk(deviceId, msg.nonce), src, srcPort);
        notifyChanged();
    }

    // ------------------------------------------------------------- UI-initiated forget

    /** Forget a paired PC locally (the "忘记" button). Returns true when a record was removed. */
    public boolean forget(String pcId) {
        if (pcId == null || pcId.isEmpty() || findPairing(pcId) == null) {
            return false;
        }
        removePairing(pcId);
        notifyChanged();
        return true;
    }
}
