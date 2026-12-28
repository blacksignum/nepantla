// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package android.webkit;

import java.util.Map;

public class WebStorage {
    public WebStorage() {}

    public void getOrigins(ValueCallback<Map> callback) {}

    public void getUsageForOrigin(String origin, ValueCallback<Long> callback) {}

    public void getQuotaForOrigin(String origin, ValueCallback<Long> callback) {}

    public void setQuotaForOrigin(String origin, long quota) {}

    public void deleteOrigin(String origin) {}

    public void deleteAllData() {}

    public static WebStorage getInstance() {
        return null;
    }
}
