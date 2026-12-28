// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package android.webkit;

public abstract class WebResourceError {
    public WebResourceError() {}

    public abstract int getErrorCode();

    public abstract CharSequence getDescription();
}
