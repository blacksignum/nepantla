// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#ifndef NEPANTLA_GST_H
#define NEPANTLA_GST_H

#include <stddef.h>
#include <stdint.h>

enum {
    SIZE_OBJECT_CLASS = 136, AT_SET_PROPERTY = 24, AT_FINALIZE = 48, AT_PARAM_TYPE = 24, AT_PARAM_ID = 68,
    SIZE_PUSH_SRC_CLASS = 856, SIZE_AUDIO_SINK_CLASS = 928, SIZE_DEVICE_CLASS = 232, SIZE_PROVIDER_CLASS = 256,
    AT_SRC_GET_CAPS = 488, AT_SRC_FIXATE = 504, AT_SRC_SET_CAPS = 512, AT_SRC_STOP = 536, AT_SRC_SEEKABLE = 560, AT_SRC_SEEK = 576,
    AT_SRC_UNLOCK = 584, AT_SRC_UNLOCK_STOP = 592, AT_SRC_QUERY = 600, AT_PUSH_CREATE = 800,
    AT_OBJECT_LOCK = 24, AT_SRC_SIZE = 408, AT_SEGMENT_RATE = 8, AT_SEGMENT_FORMAT = 24, AT_SEGMENT_START = 48,
    AT_URI_TYPE = 16, AT_URI_PROTOCOLS = 24, AT_URI_GET = 32, AT_URI_SET = 40,
    AT_SINK_OPEN = 840, AT_SINK_PREPARE = 848, AT_SINK_UNPREPARE = 856, AT_SINK_CLOSE = 864, AT_SINK_WRITE = 872,
    AT_SINK_DELAY = 880, AT_SINK_RESET = 888, AT_SINK_PAUSE = 896, AT_SINK_RESUME = 904,
    AT_DEVICE_CREATE = 184, AT_PROVIDER_PROBE = 192, AT_PROVIDER_START = 200, AT_PROVIDER_STOP = 208,
    AT_BUFFER_PTS = 72, AT_BUFFER_DTS = 80, AT_BUFFER_DURATION = 88, AT_BUFFER_OFFSET = 96, AT_BUFFER_END = 104,
    AT_QUERY_TYPE = 64, AT_SPEC_BPF = 40, AT_SPEC_SEGMENTS = 356,
};
enum {
    QUERY_LATENCY = 7683, QUERY_SCHEDULING = 38401, BANDWIDTH_LIMITED = 4, URI_SRC = 2, MESSAGE_ERROR = 2, RESOURCE_READ = 9, FORMAT_BYTES = 2,
    FLOW_OK = 0, FLOW_FLUSHING = -2, FLOW_EOS = -3, FLOW_ERROR = -5, FORMAT_TIME = 3, PAD_SRC = 1, PAD_SINK = 2,
    PAD_ALWAYS = 0, RANK_NONE = 0, RANK_PRIMARY = 256, MEMORY_READONLY = 2, INTERSECT_FIRST = 1, PADDING = 4, MAP_WRITE = 2, VIDEO_NV12 = 23,
    TYPE_BOOLEAN = 5 << 2, TYPE_INT = 6 << 2, TYPE_STRING = 16 << 2,
};

struct map_info {
    void *memory;
    int flags;
    uint8_t *data;
    size_t size, room;
    void *more[4 + PADDING];
};

struct value {
    uintptr_t type;
    uint64_t data[2];
};

struct interface_info {
    void (*init)(void *, void *), (*finalize)(void *, void *);
    void *data;
};

struct type_query {
    uintptr_t type;
    const char *name;
    unsigned int class_size, instance_size;
};

struct plugin_desc {
    int major, minor;
    const char *name, *description;
    int (*init)(void *);
    const char *version, *license, *source, *package, *origin, *released;
    void *more[PADDING];
};

#ifndef NEPANTLA_GST_NUMBERS
typedef uintptr_t GType;
typedef struct _GThread GThread;
typedef struct _GList {
    void *data;
    struct _GList *next, *prev;
} GList;
typedef struct _GstBuffer GstBuffer;
typedef struct _GstCaps GstCaps;
typedef struct _GstPadTemplate GstPadTemplate;
typedef struct _GstQuery GstQuery;
typedef struct _GstStructure GstStructure;

extern void *g_object_class_find_property(void *, const char *);
extern void *g_object_new(GType, const char *, ...);
extern void *g_type_check_instance_cast(void *, GType);
extern void *g_type_class_peek_parent(void *);
extern void g_type_add_interface_static(GType, GType, const struct interface_info *);
extern void g_type_query(GType, struct type_query *);
extern struct value *g_value_init(struct value *, GType);
extern void g_value_set_boxed(struct value *, const void *);
extern void g_value_unset(struct value *);
extern GType g_type_register_static_simple(GType, const char *, unsigned int, void (*)(void *, void *), unsigned int,
                                           void (*)(void *, void *), int);
extern GList *g_list_append(GList *, void *);
extern void g_mutex_lock(void *);
extern void g_mutex_unlock(void *);
extern char *g_strdup(const char *);
extern GThread *g_thread_new(const char *, void *(*)(void *), void *);
extern void *g_thread_join(GThread *);

extern GstBuffer *gst_buffer_new_allocate(void *, size_t, void *);
extern GstBuffer *gst_buffer_new_memdup(const void *, size_t);
extern GstBuffer *gst_buffer_new_wrapped_full(int, void *, size_t, size_t, size_t, void *, void (*)(void *));
extern int gst_buffer_map(GstBuffer *, struct map_info *, int);
extern void gst_buffer_unmap(GstBuffer *, struct map_info *);
extern void gst_caps_append_structure(GstCaps *, GstStructure *);
extern GstCaps *gst_caps_from_string(const char *);
extern GstStructure *gst_caps_get_structure(GstCaps *, unsigned int);
extern GstCaps *gst_caps_intersect_full(GstCaps *, GstCaps *, int);
extern int gst_caps_is_empty(GstCaps *);
extern GstCaps *gst_caps_new_any(void);
extern GstCaps *gst_caps_new_empty(void);
extern GstCaps *gst_caps_truncate(GstCaps *);
extern void *gst_mini_object_make_writable(void *);
extern void *gst_mini_object_ref(void *);
extern void gst_mini_object_unref(void *);
extern void *gst_object_ref(void *);
extern void gst_object_unref(void *);
extern GstPadTemplate *gst_pad_template_new(const char *, int, int, GstCaps *);
extern void gst_query_parse_scheduling(GstQuery *, int *, int *, int *, int *);
extern void gst_query_set_latency(GstQuery *, int, uint64_t, uint64_t);
extern void gst_query_set_scheduling(GstQuery *, int, int, int, int);
extern uint32_t gst_resource_error_quark(void);
extern int gst_structure_fixate_field_nearest_fraction(GstStructure *, const char *, int, int);
extern void gst_structure_free(GstStructure *);
extern int gst_structure_get_fraction(const GstStructure *, const char *, int *, int *);
extern int gst_structure_get_int(const GstStructure *, const char *, int *);
extern int gst_structure_has_field(const GstStructure *, const char *);
extern GstStructure *gst_structure_new(const char *, const char *, ...);

extern GType gst_audio_sink_get_type(void);
extern void gst_base_src_set_automatic_eos(void *, int);
extern void gst_base_src_set_do_timestamp(void *, int);
extern void gst_base_src_set_format(void *, int);
extern void gst_base_src_set_live(void *, int);
extern GstCaps *gst_device_get_caps(void *);
extern GType gst_device_get_type(void);
extern void gst_device_provider_class_set_static_metadata(void *, const char *, const char *, const char *, const char *);
extern void gst_device_provider_device_add(void *, void *);
extern void gst_device_provider_device_remove(void *, void *);
extern GType gst_device_provider_get_type(void);
extern void gst_device_provider_hide_provider(void *, const char *);
extern int gst_device_provider_register(void *, const char *, unsigned int, GType);
extern void gst_element_class_add_pad_template(void *, GstPadTemplate *);
extern void gst_element_class_set_static_metadata(void *, const char *, const char *, const char *, const char *);
extern void *gst_element_factory_make(const char *, const char *);
extern uint64_t gst_element_get_base_time(void *);
extern void gst_element_message_full(void *, int, uint32_t, int, char *, char *, const char *, const char *, int);
extern int gst_element_post_message(void *, void *);
extern int gst_element_register(void *, const char *, unsigned int, GType);
extern void *gst_message_new_duration_changed(void *);
extern int gst_plugin_register_static(int, int, const char *, const char *, int (*)(void *), const char *, const char *,
                                      const char *, const char *, const char *);
extern GType gst_push_src_get_type(void);
extern GType gst_fraction_range_get_type(void);
extern GType gst_uri_handler_get_type(void);

#define SLOT(class, at) (*(void **)((char *)(class) + (at)))
#define NUMBER(object, at) (*(uint64_t *)((char *)(object) + (at)))
#endif

#endif
