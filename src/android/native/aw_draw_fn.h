// Copyright 2018 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
// (that license is in LICENSES/BSD-3-Clause-Chromium.txt)
// Modified by Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only AND BSD-3-Clause

#pragma once

#include <stdbool.h>

#define AW_DRAW_FN_VERSION 3

enum { AW_DRAW_FN_RENDER_MODE_OPENGL_ES = 0, AW_DRAW_FN_RENDER_MODE_VULKAN = 1 };

struct AwDrawFn_OnSyncParams {
    int version;
    bool apply_force_dark;
};

struct AwDrawFn_DrawGLParams {
    int version;
    int clip_left, clip_top, clip_right, clip_bottom;
    int width, height;
    bool deprecated_0;
    float transform[16];
    float transfer_function_g, transfer_function_a, transfer_function_b, transfer_function_c;
    float transfer_function_d, transfer_function_e, transfer_function_f;
    float color_space_toXYZD50[9];
    int overlays_mode;
    void *(*get_surface_control)(void);
    void (*merge_transaction)(void *transaction);
};

struct AwDrawFnFunctorCallbacks {
    void (*on_sync)(int functor, void *data, struct AwDrawFn_OnSyncParams *params);
    void (*on_context_destroyed)(int functor, void *data);
    void (*on_destroyed)(int functor, void *data);
    void (*draw_gl)(int functor, void *data, struct AwDrawFn_DrawGLParams *params);
    void (*init_vk)(int functor, void *data, void *params);
    void (*draw_vk)(int functor, void *data, void *params);
    void (*post_draw_vk)(int functor, void *data, void *params);
    void (*remove_overlays)(int functor, void *data, void (*merge_transaction)(void *transaction));
};

struct AwDrawFnFunctionTable {
    int version;
    int (*query_render_mode)(void);
    int (*create_functor)(void *data, struct AwDrawFnFunctorCallbacks *callbacks);
    void (*release_functor)(int functor);
    int (*create_functor_v3)(void *data, int version, struct AwDrawFnFunctorCallbacks *callbacks);
};
