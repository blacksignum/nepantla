// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package android.webkit;

import java.io.InputStream;
import java.util.Map;

public class WebResourceResponse {
    public WebResourceResponse(boolean immutable, String mimeType, String encoding, int statusCode, String reasonPhrase,
            Map<String, String> responseHeaders, InputStream data) {
        throw new RuntimeException();
    }

    public WebResourceResponse(String mimeType, String encoding, InputStream data) {
        throw new RuntimeException();
    }

    public native String getMimeType();

    public native String getEncoding();

    public native int getStatusCode();

    public native String getReasonPhrase();

    public native Map<String, String> getResponseHeaders();

    public native InputStream getData();
}
