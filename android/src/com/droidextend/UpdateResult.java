package com.droidextend;

/**
 * Outcome of one update check. Either {@code ok} with the highest applicable
 * release in {@code info} (and {@code newer} telling whether it is newer than
 * the running version), or {@code !ok} with a readable {@code error}.
 */
public final class UpdateResult {

    public final boolean ok;
    public final boolean newer;
    public final UpdateInfo info;
    public final String error;

    private UpdateResult(boolean ok, boolean newer, UpdateInfo info, String error) {
        this.ok = ok;
        this.newer = newer;
        this.info = info;
        this.error = error == null ? "" : error;
    }

    public static UpdateResult ok(boolean newer, UpdateInfo info) {
        return new UpdateResult(true, newer, info, "");
    }

    public static UpdateResult failure(String error) {
        return new UpdateResult(false, false, null, error);
    }
}
