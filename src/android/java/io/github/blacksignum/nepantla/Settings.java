// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

package io.github.blacksignum.nepantla;

import android.os.Build;
import android.webkit.WebSettings;

@SuppressWarnings({"deprecation", "unused"})
final class Settings extends WebSettings {
    private final String defaultUserAgent;
    private boolean enableSmoothTransition = false;
    private boolean acceptThirdPartyCookies = false;
    private boolean allowContentAccess = true;
    private boolean allowFileAccess = Cookies.targetSdk < Build.VERSION_CODES.R;
    private boolean allowFileAccessFromFileURLs = false;
    private boolean allowUniversalAccessFromFileURLs = false;
    private boolean blockNetworkImage = false;
    private boolean blockNetworkLoads = false;
    private boolean builtInZoomControls = false;
    private int cacheMode = WebSettings.LOAD_DEFAULT;
    private String cursiveFontFamily = "cursive";
    private boolean databaseEnabled = false;
    private String databasePath = "";
    private int defaultFixedFontSize = 13;
    private int defaultFontSize = 16;
    private String defaultTextEncodingName = "UTF-8";
    private ZoomDensity defaultZoom = ZoomDensity.MEDIUM;
    private int disabledActionModeMenuItems = 0;
    private boolean displayZoomControls = true;
    private boolean domStorageEnabled = false;
    private String fantasyFontFamily = "fantasy";
    private String fixedFontFamily = "monospace";
    private int forceDark = WebSettings.FORCE_DARK_AUTO;
    private boolean javaScriptCanOpenWindowsAutomatically = false;
    private boolean javaScriptEnabled = false;
    private LayoutAlgorithm layoutAlgorithm = LayoutAlgorithm.NARROW_COLUMNS;
    private boolean lightTouchEnabled = false;
    private boolean loadWithOverviewMode = false;
    private boolean loadsImagesAutomatically = true;
    private boolean mediaPlaybackRequiresUserGesture = true;
    private int minimumFontSize = 8;
    private int minimumLogicalFontSize = 8;
    private int mixedContentMode = Cookies.targetSdk < Build.VERSION_CODES.LOLLIPOP
            ? WebSettings.MIXED_CONTENT_ALWAYS_ALLOW : WebSettings.MIXED_CONTENT_NEVER_ALLOW;
    private boolean navDump = false;
    private boolean offscreenPreRaster = false;
    private PluginState pluginState = PluginState.OFF;
    private boolean pluginsEnabled = false;
    private boolean safeBrowsingEnabled = true;
    private String sansSerifFontFamily = "sans-serif";
    private boolean saveFormData = false;
    private boolean savePassword = false;
    private String serifFontFamily = "serif";
    private String standardFontFamily = "sans-serif";
    private int textZoom = 100;
    private boolean useWebViewBackgroundForOverscrollBackground = false;
    private boolean useWideViewPort = false;
    private int userAgent = 0;
    private String userAgentString;
    private boolean videoOverlayForEmbeddedEncryptedVideoEnabled = false;
    private boolean algorithmicDarkeningAllowed = false;
    private String geolocationDatabasePath = "";
    private boolean geolocationEnabled = true;
    private boolean needInitialFocus = true;
    private RenderPriority renderPriority = RenderPriority.NORMAL;
    private boolean supportMultipleWindows = false;
    private boolean supportZoom = true;

    private Runnable listener;

    Settings(String defaultUserAgent) {
        this.defaultUserAgent = defaultUserAgent;
        blockNetworkLoads = !NetLink.INSTANCE.permitted();
    }

    synchronized void listen(Runnable r) {
        listener = r;
    }

    private void changed() {
        if (listener != null) listener.run();
    }

    public synchronized boolean enableSmoothTransition() {
        return enableSmoothTransition;
    }

    public synchronized boolean getAcceptThirdPartyCookies() {
        return acceptThirdPartyCookies;
    }

    public synchronized boolean getAllowContentAccess() {
        return allowContentAccess;
    }

    public synchronized boolean getAllowFileAccess() {
        return allowFileAccess;
    }

    public synchronized boolean getAllowFileAccessFromFileURLs() {
        return allowFileAccessFromFileURLs;
    }

    public synchronized boolean getAllowUniversalAccessFromFileURLs() {
        return allowUniversalAccessFromFileURLs;
    }

    public synchronized boolean getBlockNetworkImage() {
        return blockNetworkImage;
    }

    public synchronized boolean getBlockNetworkLoads() {
        return blockNetworkLoads;
    }

    public synchronized boolean getBuiltInZoomControls() {
        return builtInZoomControls;
    }

    public synchronized int getCacheMode() {
        return cacheMode;
    }

    public synchronized String getCursiveFontFamily() {
        return cursiveFontFamily;
    }

    public synchronized boolean getDatabaseEnabled() {
        return databaseEnabled;
    }

    public synchronized String getDatabasePath() {
        return databasePath;
    }

    public synchronized int getDefaultFixedFontSize() {
        return defaultFixedFontSize;
    }

    public synchronized int getDefaultFontSize() {
        return defaultFontSize;
    }

    public synchronized String getDefaultTextEncodingName() {
        return defaultTextEncodingName;
    }

    public synchronized ZoomDensity getDefaultZoom() {
        return defaultZoom;
    }

    public synchronized int getDisabledActionModeMenuItems() {
        return disabledActionModeMenuItems;
    }

    public synchronized boolean getDisplayZoomControls() {
        return displayZoomControls;
    }

    public synchronized boolean getDomStorageEnabled() {
        return domStorageEnabled;
    }

    public synchronized String getFantasyFontFamily() {
        return fantasyFontFamily;
    }

    public synchronized String getFixedFontFamily() {
        return fixedFontFamily;
    }

    public synchronized int getForceDark() {
        return forceDark;
    }

    public synchronized boolean getJavaScriptCanOpenWindowsAutomatically() {
        return javaScriptCanOpenWindowsAutomatically;
    }

    public synchronized boolean getJavaScriptEnabled() {
        return javaScriptEnabled;
    }

    public synchronized LayoutAlgorithm getLayoutAlgorithm() {
        return layoutAlgorithm;
    }

    public synchronized boolean getLightTouchEnabled() {
        return lightTouchEnabled;
    }

    public synchronized boolean getLoadWithOverviewMode() {
        return loadWithOverviewMode;
    }

    public synchronized boolean getLoadsImagesAutomatically() {
        return loadsImagesAutomatically;
    }

    public synchronized boolean getMediaPlaybackRequiresUserGesture() {
        return mediaPlaybackRequiresUserGesture;
    }

    public synchronized int getMinimumFontSize() {
        return minimumFontSize;
    }

    public synchronized int getMinimumLogicalFontSize() {
        return minimumLogicalFontSize;
    }

    public synchronized int getMixedContentMode() {
        return mixedContentMode;
    }

    public synchronized boolean getNavDump() {
        return navDump;
    }

    public synchronized boolean getOffscreenPreRaster() {
        return offscreenPreRaster;
    }

    public synchronized PluginState getPluginState() {
        return pluginState;
    }

    public synchronized boolean getPluginsEnabled() {
        return pluginsEnabled;
    }

    public synchronized boolean getSafeBrowsingEnabled() {
        return safeBrowsingEnabled;
    }

    public synchronized String getSansSerifFontFamily() {
        return sansSerifFontFamily;
    }

    public synchronized boolean getSaveFormData() {
        return saveFormData;
    }

    public synchronized boolean getSavePassword() {
        return savePassword;
    }

    public synchronized String getSerifFontFamily() {
        return serifFontFamily;
    }

    public synchronized String getStandardFontFamily() {
        return standardFontFamily;
    }

    public synchronized int getTextZoom() {
        return textZoom;
    }

    public synchronized boolean getUseWebViewBackgroundForOverscrollBackground() {
        return useWebViewBackgroundForOverscrollBackground;
    }

    public synchronized boolean getUseWideViewPort() {
        return useWideViewPort;
    }

    public synchronized int getUserAgent() {
        return userAgent;
    }

    public synchronized String getUserAgentString() {
        return userAgentString != null ? userAgentString : defaultUserAgent;
    }

    public synchronized boolean getVideoOverlayForEmbeddedEncryptedVideoEnabled() {
        return videoOverlayForEmbeddedEncryptedVideoEnabled;
    }

    public synchronized boolean isAlgorithmicDarkeningAllowed() {
        return algorithmicDarkeningAllowed;
    }

    public void setAcceptThirdPartyCookies(boolean value) {
        synchronized (this) {
            acceptThirdPartyCookies = value;
        }
        changed();
    }

    public synchronized void setAlgorithmicDarkeningAllowed(boolean value) {
        algorithmicDarkeningAllowed = value;
    }

    public synchronized void setAllowContentAccess(boolean value) {
        allowContentAccess = value;
    }

    public synchronized void setAllowFileAccess(boolean value) {
        allowFileAccess = value;
    }

    public synchronized void setAllowFileAccessFromFileURLs(boolean value) {
        allowFileAccessFromFileURLs = value;
        changed();
    }

    public synchronized void setAllowUniversalAccessFromFileURLs(boolean value) {
        allowUniversalAccessFromFileURLs = value;
        changed();
    }

    public synchronized void setBlockNetworkImage(boolean value) {
        blockNetworkImage = value;
        changed();
    }

    public synchronized void setBlockNetworkLoads(boolean value) {
        if (!value && !NetLink.INSTANCE.permitted())
            throw new SecurityException("Permission denied - application missing INTERNET permission");
        blockNetworkLoads = value;
        changed();
    }

    public synchronized void setBuiltInZoomControls(boolean value) {
        builtInZoomControls = value;
        changed();
    }

    public synchronized void setCacheMode(int value) {
        cacheMode = value;
        changed();
    }

    public synchronized void setCursiveFontFamily(String value) {
        cursiveFontFamily = value;
        changed();
    }

    public synchronized void setDatabaseEnabled(boolean value) {
        databaseEnabled = value;
        changed();
    }

    public synchronized void setDatabasePath(String value) {
        databasePath = value;
    }

    public synchronized void setDefaultFixedFontSize(int value) {
        defaultFixedFontSize = value;
        changed();
    }

    public synchronized void setDefaultFontSize(int value) {
        defaultFontSize = value;
        changed();
    }

    public synchronized void setDefaultTextEncodingName(String value) {
        defaultTextEncodingName = value;
        changed();
    }

    public synchronized void setDefaultZoom(ZoomDensity value) {
        defaultZoom = value;
    }

    public synchronized void setDisabledActionModeMenuItems(int value) {
        disabledActionModeMenuItems = value;
    }

    public synchronized void setDisplayZoomControls(boolean value) {
        displayZoomControls = value;
    }

    public synchronized void setDomStorageEnabled(boolean value) {
        domStorageEnabled = value;
        changed();
    }

    public synchronized void setEnableSmoothTransition(boolean value) {
        enableSmoothTransition = value;
    }

    public synchronized void setFantasyFontFamily(String value) {
        fantasyFontFamily = value;
        changed();
    }

    public synchronized void setFixedFontFamily(String value) {
        fixedFontFamily = value;
        changed();
    }

    public synchronized void setForceDark(int value) {
        forceDark = value;
    }

    public synchronized void setGeolocationDatabasePath(String value) {
        geolocationDatabasePath = value;
    }

    public synchronized void setGeolocationEnabled(boolean value) {
        geolocationEnabled = value;
    }

    public synchronized void setJavaScriptCanOpenWindowsAutomatically(boolean value) {
        javaScriptCanOpenWindowsAutomatically = value;
        changed();
    }

    public synchronized void setJavaScriptEnabled(boolean value) {
        javaScriptEnabled = value;
        changed();
    }

    public synchronized void setLayoutAlgorithm(LayoutAlgorithm value) {
        layoutAlgorithm = value;
    }

    public synchronized void setLightTouchEnabled(boolean value) {
        lightTouchEnabled = value;
    }

    public synchronized void setLoadWithOverviewMode(boolean value) {
        loadWithOverviewMode = value;
        changed();
    }

    public synchronized void setLoadsImagesAutomatically(boolean value) {
        loadsImagesAutomatically = value;
        changed();
    }

    public synchronized void setMediaPlaybackRequiresUserGesture(boolean value) {
        mediaPlaybackRequiresUserGesture = value;
        changed();
    }

    public synchronized void setMinimumFontSize(int value) {
        minimumFontSize = value;
        changed();
    }

    public synchronized void setMinimumLogicalFontSize(int value) {
        minimumLogicalFontSize = value;
    }

    public synchronized void setMixedContentMode(int value) {
        mixedContentMode = value;
        changed();
    }

    public synchronized void setNavDump(boolean value) {
        navDump = value;
    }

    public synchronized void setNeedInitialFocus(boolean value) {
        needInitialFocus = value;
    }

    public synchronized void setOffscreenPreRaster(boolean value) {
        offscreenPreRaster = value;
    }

    public synchronized void setPluginState(PluginState value) {
        pluginState = value;
    }

    public synchronized void setPluginsEnabled(boolean value) {
        pluginsEnabled = value;
    }

    public synchronized void setRenderPriority(RenderPriority value) {
        renderPriority = value;
    }

    public synchronized void setSafeBrowsingEnabled(boolean value) {
        safeBrowsingEnabled = value;
    }

    public synchronized void setSansSerifFontFamily(String value) {
        sansSerifFontFamily = value;
        changed();
    }

    public synchronized void setSaveFormData(boolean value) {
        saveFormData = value;
    }

    public synchronized void setSavePassword(boolean value) {
        savePassword = value;
    }

    public synchronized void setSerifFontFamily(String value) {
        serifFontFamily = value;
        changed();
    }

    public synchronized void setStandardFontFamily(String value) {
        standardFontFamily = value;
        changed();
    }

    public synchronized void setSupportMultipleWindows(boolean value) {
        supportMultipleWindows = value;
        changed();
    }

    public synchronized void setSupportZoom(boolean value) {
        supportZoom = value;
        changed();
    }

    public synchronized void setTextZoom(int value) {
        textZoom = value;
        changed();
    }

    public synchronized void setUseWebViewBackgroundForOverscrollBackground(boolean value) {
        useWebViewBackgroundForOverscrollBackground = value;
    }

    public synchronized void setUseWideViewPort(boolean value) {
        useWideViewPort = value;
        changed();
    }

    public synchronized void setUserAgent(int value) {
        userAgent = value;
    }

    public synchronized void setUserAgentString(String value) {
        userAgentString = value == null || value.isEmpty() ? null : value;
        changed();
    }

    public synchronized void setVideoOverlayForEmbeddedEncryptedVideoEnabled(boolean value) {
        videoOverlayForEmbeddedEncryptedVideoEnabled = value;
    }

    public synchronized boolean supportMultipleWindows() {
        return supportMultipleWindows;
    }

    public synchronized boolean supportZoom() {
        return supportZoom;
    }
}
