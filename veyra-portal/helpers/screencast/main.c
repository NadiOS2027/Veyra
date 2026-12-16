#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

#include <pipewire/pipewire.h>
#include <spa/param/video/format-utils.h>
#include <spa/param/video/type-info.h>
#include <spa/pod/builder.h>
#include <wayland-client.h>

#include "wlr-screencopy-unstable-v1-client-protocol.h"

static volatile sig_atomic_t g_running = 1;

static void handle_signal(int sig) {
    (void)sig;
    g_running = 0;
}

typedef struct {
    struct wl_display *display;
    struct wl_registry *registry;
    struct wl_shm *shm;
    struct wl_output *output;
    struct zwlr_screencopy_manager_v1 *screencopy_mgr;
    uint32_t width;
    uint32_t height;
    uint32_t stride;
    uint32_t shm_format;
    bool overlay_cursor;
    int shm_fd;
    size_t shm_size;
    void *shm_data;
    struct wl_shm_pool *pool;
    struct wl_buffer *wl_buf;
} WaylandCapture;

typedef struct {
    bool got_buffer;
    bool buffer_done;
    bool copy_sent;
    bool ready;
    bool failed;
    uint32_t format;
    uint32_t width;
    uint32_t height;
    uint32_t stride;
    WaylandCapture *cap;
} FrameState;

static void registry_global(
    void *data,
    struct wl_registry *registry,
    uint32_t name,
    const char *interface,
    uint32_t version
) {
    WaylandCapture *cap = data;
    if (strcmp(interface, wl_shm_interface.name) == 0) {
        cap->shm = wl_registry_bind(registry, name, &wl_shm_interface, 1);
    } else if (strcmp(interface, wl_output_interface.name) == 0 && cap->output == NULL) {
        cap->output = wl_registry_bind(registry, name, &wl_output_interface, version < 4 ? version : 4);
    } else if (strcmp(interface, zwlr_screencopy_manager_v1_interface.name) == 0) {
        uint32_t bind_ver = version < 3 ? version : 3;
        cap->screencopy_mgr = wl_registry_bind(registry, name, &zwlr_screencopy_manager_v1_interface, bind_ver);
    }
}

static void registry_remove(void *data, struct wl_registry *registry, uint32_t name) {
    (void)data;
    (void)registry;
    (void)name;
}

static const struct wl_registry_listener g_registry_listener = {
    .global = registry_global,
    .global_remove = registry_remove,
};

static void frame_buffer(
    void *data,
    struct zwlr_screencopy_frame_v1 *frame,
    uint32_t format,
    uint32_t width,
    uint32_t height,
    uint32_t stride
) {
    (void)frame;
    FrameState *st = data;
    st->got_buffer = true;
    st->format = format;
    st->width = width;
    st->height = height;
    st->stride = stride;
}

static void frame_flags(void *data, struct zwlr_screencopy_frame_v1 *frame, uint32_t flags) {
    (void)data;
    (void)frame;
    (void)flags;
}

static void frame_ready(
    void *data,
    struct zwlr_screencopy_frame_v1 *frame,
    uint32_t tv_sec_hi,
    uint32_t tv_sec_lo,
    uint32_t tv_nsec
) {
    (void)frame;
    (void)tv_sec_hi;
    (void)tv_sec_lo;
    (void)tv_nsec;
    FrameState *st = data;
    st->ready = true;
}

static void frame_failed(void *data, struct zwlr_screencopy_frame_v1 *frame) {
    (void)frame;
    FrameState *st = data;
    st->failed = true;
}

static void frame_damage(
    void *data,
    struct zwlr_screencopy_frame_v1 *frame,
    uint32_t x,
    uint32_t y,
    uint32_t w,
    uint32_t h
) {
    (void)data;
    (void)frame;
    (void)x;
    (void)y;
    (void)w;
    (void)h;
}

static void frame_linux_dmabuf(
    void *data,
    struct zwlr_screencopy_frame_v1 *frame,
    uint32_t format,
    uint32_t width,
    uint32_t height
) {
    (void)data;
    (void)frame;
    (void)format;
    (void)width;
    (void)height;
}

static void frame_buffer_done(void *data, struct zwlr_screencopy_frame_v1 *frame) {
    FrameState *st = data;
    st->buffer_done = true;
    if (!st->copy_sent && st->cap->wl_buf != NULL) {
        st->copy_sent = true;
        zwlr_screencopy_frame_v1_copy(frame, st->cap->wl_buf);
    }
}

static const struct zwlr_screencopy_frame_v1_listener g_frame_listener = {
    .buffer = frame_buffer,
    .flags = frame_flags,
    .ready = frame_ready,
    .failed = frame_failed,
    .damage = frame_damage,
    .linux_dmabuf = frame_linux_dmabuf,
    .buffer_done = frame_buffer_done,
};

static bool capture_one_frame(WaylandCapture *cap, bool allocate_if_needed) {
    FrameState st;
    memset(&st, 0, sizeof(st));
    st.cap = cap;

    struct zwlr_screencopy_frame_v1 *frame = zwlr_screencopy_manager_v1_capture_output(
        cap->screencopy_mgr,
        cap->overlay_cursor ? 1 : 0,
        cap->output
    );
    if (!frame) {
        return false;
    }
    zwlr_screencopy_frame_v1_add_listener(frame, &g_frame_listener, &st);

    if (allocate_if_needed) {
        while (!st.got_buffer && !st.failed && g_running) {
            if (wl_display_dispatch(cap->display) < 0) {
                zwlr_screencopy_frame_v1_destroy(frame);
                return false;
            }
        }
        if (st.failed || !st.got_buffer || st.width == 0 || st.height == 0) {
            zwlr_screencopy_frame_v1_destroy(frame);
            return false;
        }
        cap->width = st.width;
        cap->height = st.height;
        cap->stride = st.stride;
        cap->shm_format = st.format;
        cap->shm_size = (size_t)st.stride * (size_t)st.height;
        cap->shm_fd = memfd_create("veyra-screencast-shm", MFD_CLOEXEC);
        if (cap->shm_fd < 0 || ftruncate(cap->shm_fd, (off_t)cap->shm_size) != 0) {
            zwlr_screencopy_frame_v1_destroy(frame);
            return false;
        }
        cap->shm_data = mmap(NULL, cap->shm_size, PROT_READ | PROT_WRITE, MAP_SHARED, cap->shm_fd, 0);
        if (cap->shm_data == MAP_FAILED) {
            cap->shm_data = NULL;
            zwlr_screencopy_frame_v1_destroy(frame);
            return false;
        }
        cap->pool = wl_shm_create_pool(cap->shm, cap->shm_fd, (int32_t)cap->shm_size);
        cap->wl_buf = wl_shm_pool_create_buffer(
            cap->pool,
            0,
            (int32_t)cap->width,
            (int32_t)cap->height,
            (int32_t)cap->stride,
            cap->shm_format
        );
        if (st.buffer_done && !st.copy_sent) {
            st.copy_sent = true;
            zwlr_screencopy_frame_v1_copy(frame, cap->wl_buf);
        } else if (!st.copy_sent && zwlr_screencopy_manager_v1_get_version(cap->screencopy_mgr) < 3) {
            st.copy_sent = true;
            zwlr_screencopy_frame_v1_copy(frame, cap->wl_buf);
        }
    }

    while (!st.ready && !st.failed && g_running) {
        if (wl_display_dispatch(cap->display) < 0) {
            zwlr_screencopy_frame_v1_destroy(frame);
            return false;
        }
        if (!st.copy_sent && st.got_buffer && cap->wl_buf != NULL &&
            (st.buffer_done || zwlr_screencopy_manager_v1_get_version(cap->screencopy_mgr) < 3)) {
            st.copy_sent = true;
            zwlr_screencopy_frame_v1_copy(frame, cap->wl_buf);
        }
    }

    zwlr_screencopy_frame_v1_destroy(frame);
    return st.ready && !st.failed;
}

static enum spa_video_format wl_format_to_spa(uint32_t wl_fmt) {
    switch (wl_fmt) {
        case WL_SHM_FORMAT_ARGB8888:
            return SPA_VIDEO_FORMAT_BGRA;
        case WL_SHM_FORMAT_XRGB8888:
            return SPA_VIDEO_FORMAT_BGRx;
        case WL_SHM_FORMAT_ABGR8888:
            return SPA_VIDEO_FORMAT_RGBA;
        case WL_SHM_FORMAT_XBGR8888:
            return SPA_VIDEO_FORMAT_RGBx;
        default:
            return SPA_VIDEO_FORMAT_BGRx;
    }
}

typedef struct {
    struct pw_thread_loop *loop;
    struct pw_stream *stream;
    enum pw_stream_state state;
    uint32_t node_id;
    bool state_changed;
    size_t shm_size;
    uint32_t stride;
} PipeWireCast;

static void on_stream_state_changed(
    void *userdata,
    enum pw_stream_state old_state,
    enum pw_stream_state state,
    const char *error
) {
    PipeWireCast *pw = userdata;
    if (error != NULL) {
        fprintf(stderr, "veyra-screencast-helper: stream state %d -> %d (%s)\n",
                (int)old_state, (int)state, error);
    }
    pw->state = state;
    if (pw->stream != NULL) {
        uint32_t id = pw_stream_get_node_id(pw->stream);
        if (id != PW_ID_ANY) {
            pw->node_id = id;
        }
    }
    pw->state_changed = true;
    pw_thread_loop_signal(pw->loop, false);
}

static void on_stream_param_changed(
    void *userdata,
    uint32_t id,
    const struct spa_pod *param
) {
    PipeWireCast *pw = userdata;
    if (param == NULL || id != SPA_PARAM_Format) {
        return;
    }

    uint8_t pod_buf[512];
    struct spa_pod_builder b = SPA_POD_BUILDER_INIT(pod_buf, sizeof(pod_buf));
    const struct spa_pod *params[1];
    params[0] = spa_pod_builder_add_object(
        &b,
        SPA_TYPE_OBJECT_ParamBuffers, SPA_PARAM_Buffers,
        SPA_PARAM_BUFFERS_buffers, SPA_POD_CHOICE_RANGE_Int(4, 2, 8),
        SPA_PARAM_BUFFERS_blocks, SPA_POD_Int(1),
        SPA_PARAM_BUFFERS_size, SPA_POD_Int((int32_t)pw->shm_size),
        SPA_PARAM_BUFFERS_stride, SPA_POD_Int((int32_t)pw->stride),
        SPA_PARAM_BUFFERS_align, SPA_POD_Int(16),
        SPA_PARAM_BUFFERS_dataType, SPA_POD_CHOICE_FLAGS_Int((1u << SPA_DATA_MemFd))
    );
    pw_stream_update_params(pw->stream, params, 1);
}

static const struct pw_stream_events g_stream_events = {
    PW_VERSION_STREAM_EVENTS,
    .state_changed = on_stream_state_changed,
    .param_changed = on_stream_param_changed,
};

static void push_pipewire_frame(PipeWireCast *pw, const WaylandCapture *cap) {
    pw_thread_loop_lock(pw->loop);
    if (pw->state != PW_STREAM_STATE_STREAMING) {
        pw_thread_loop_unlock(pw->loop);
        return;
    }
    struct pw_buffer *buf = pw_stream_dequeue_buffer(pw->stream);
    if (buf != NULL) {
        struct spa_buffer *sbuf = buf->buffer;
        if (sbuf != NULL && sbuf->n_datas > 0 && sbuf->datas[0].data != NULL) {
            size_t max_bytes = cap->shm_size;
            if (sbuf->datas[0].maxsize > 0 && sbuf->datas[0].maxsize < max_bytes) {
                max_bytes = sbuf->datas[0].maxsize;
            }
            memcpy(sbuf->datas[0].data, cap->shm_data, max_bytes);
            if (sbuf->datas[0].chunk != NULL) {
                sbuf->datas[0].chunk->offset = 0;
                sbuf->datas[0].chunk->stride = (int32_t)cap->stride;
                sbuf->datas[0].chunk->size = (uint32_t)max_bytes;
                sbuf->datas[0].chunk->flags = SPA_CHUNK_FLAG_NONE;
            }
        }
        pw_stream_queue_buffer(pw->stream, buf);
    }
    pw_thread_loop_unlock(pw->loop);
}

static void cleanup_wayland(WaylandCapture *cap) {
    if (cap->wl_buf) wl_buffer_destroy(cap->wl_buf);
    if (cap->pool) wl_shm_pool_destroy(cap->pool);
    if (cap->shm_data && cap->shm_size > 0) munmap(cap->shm_data, cap->shm_size);
    if (cap->shm_fd >= 0) close(cap->shm_fd);
    if (cap->screencopy_mgr) zwlr_screencopy_manager_v1_destroy(cap->screencopy_mgr);
    if (cap->output) wl_output_destroy(cap->output);
    if (cap->shm) wl_shm_destroy(cap->shm);
    if (cap->registry) wl_registry_destroy(cap->registry);
    if (cap->display) wl_display_disconnect(cap->display);
}

int main(int argc, char **argv) {
    bool check_caps = false;
    int cursor_mode = 1;
    int fps = 30;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--check-caps") == 0) {
            check_caps = true;
        } else if (strcmp(argv[i], "--cursor-mode") == 0 && i + 1 < argc) {
            cursor_mode = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--fps") == 0 && i + 1 < argc) {
            fps = atoi(argv[++i]);
            if (fps < 1) fps = 1;
            if (fps > 60) fps = 60;
        }
    }

    if (check_caps) {
        pw_init(&argc, &argv);
        printf("{\"pipewire_version\":\"%s\",\"status\":\"ok\"}\n", pw_get_library_version());
        fflush(stdout);
        pw_deinit();
        return 0;
    }

    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = handle_signal;
    sigaction(SIGTERM, &sa, NULL);
    sigaction(SIGINT, &sa, NULL);

    WaylandCapture cap;
    memset(&cap, 0, sizeof(cap));
    cap.shm_fd = -1;
    cap.overlay_cursor = (cursor_mode == 2);

    cap.display = wl_display_connect(NULL);
    if (!cap.display) {
        fprintf(stderr, "veyra-screencast-helper: unable to connect to Wayland display\n");
        return 2;
    }

    cap.registry = wl_display_get_registry(cap.display);
    wl_registry_add_listener(cap.registry, &g_registry_listener, &cap);
    wl_display_roundtrip(cap.display);

    if (!cap.shm || !cap.output || !cap.screencopy_mgr) {
        fprintf(stderr, "veyra-screencast-helper: compositor missing wl_shm, wl_output, or zwlr_screencopy_manager_v1\n");
        cleanup_wayland(&cap);
        return 2;
    }

    if (!capture_one_frame(&cap, true)) {
        fprintf(stderr, "veyra-screencast-helper: initial screencopy capture failed (session locked or denied)\n");
        cleanup_wayland(&cap);
        return 2;
    }

    pw_init(&argc, &argv);

    PipeWireCast pw;
    memset(&pw, 0, sizeof(pw));
    pw.node_id = PW_ID_ANY;
    pw.shm_size = cap.shm_size;
    pw.stride = cap.stride;
    pw.loop = pw_thread_loop_new("veyra-screencast", NULL);
    if (!pw.loop) {
        fprintf(stderr, "veyra-screencast-helper: failed creating PipeWire thread loop\n");
        cleanup_wayland(&cap);
        pw_deinit();
        return 3;
    }

    pw_thread_loop_lock(pw.loop);
    pw.stream = pw_stream_new_simple(
        pw_thread_loop_get_loop(pw.loop),
        "veyra-screencast",
        pw_properties_new(
            PW_KEY_MEDIA_TYPE, "Video",
            PW_KEY_MEDIA_CATEGORY, "Source",
            PW_KEY_MEDIA_ROLE, "Screen",
            PW_KEY_MEDIA_CLASS, "Video/Source",
            PW_KEY_NODE_NAME, "veyra-screencast",
            PW_KEY_NODE_DESCRIPTION, "Veyra ScreenCast",
            NULL
        ),
        &g_stream_events,
        &pw
    );
    if (!pw.stream) {
        pw_thread_loop_unlock(pw.loop);
        pw_thread_loop_destroy(pw.loop);
        cleanup_wayland(&cap);
        pw_deinit();
        return 3;
    }

    uint8_t pod_buf[1024];
    struct spa_pod_builder b = SPA_POD_BUILDER_INIT(pod_buf, sizeof(pod_buf));
    enum spa_video_format spa_fmt = wl_format_to_spa(cap.shm_format);
    struct spa_rectangle size = SPA_RECTANGLE(cap.width, cap.height);
    struct spa_fraction def_fps = SPA_FRACTION((uint32_t)fps, 1);
    struct spa_fraction min_fps = SPA_FRACTION(0, 1);
    struct spa_fraction min_max_fps = SPA_FRACTION(1, 1);
    struct spa_fraction max_fps = SPA_FRACTION(60, 1);
    const struct spa_pod *params[1];
    if (spa_fmt == SPA_VIDEO_FORMAT_BGRA || spa_fmt == SPA_VIDEO_FORMAT_BGRx) {
        params[0] = spa_pod_builder_add_object(
            &b,
            SPA_TYPE_OBJECT_Format, SPA_PARAM_EnumFormat,
            SPA_FORMAT_mediaType, SPA_POD_Id(SPA_MEDIA_TYPE_video),
            SPA_FORMAT_mediaSubtype, SPA_POD_Id(SPA_MEDIA_SUBTYPE_raw),
            SPA_FORMAT_VIDEO_format, SPA_POD_CHOICE_ENUM_Id(
                3, spa_fmt, SPA_VIDEO_FORMAT_BGRA, SPA_VIDEO_FORMAT_BGRx
            ),
            SPA_FORMAT_VIDEO_size, SPA_POD_Rectangle(&size),
            SPA_FORMAT_VIDEO_framerate, SPA_POD_CHOICE_RANGE_Fraction(&def_fps, &min_fps, &max_fps),
            SPA_FORMAT_VIDEO_maxFramerate, SPA_POD_CHOICE_RANGE_Fraction(&def_fps, &min_max_fps, &max_fps)
        );
    } else {
        params[0] = spa_pod_builder_add_object(
            &b,
            SPA_TYPE_OBJECT_Format, SPA_PARAM_EnumFormat,
            SPA_FORMAT_mediaType, SPA_POD_Id(SPA_MEDIA_TYPE_video),
            SPA_FORMAT_mediaSubtype, SPA_POD_Id(SPA_MEDIA_SUBTYPE_raw),
            SPA_FORMAT_VIDEO_format, SPA_POD_Id(spa_fmt),
            SPA_FORMAT_VIDEO_size, SPA_POD_Rectangle(&size),
            SPA_FORMAT_VIDEO_framerate, SPA_POD_CHOICE_RANGE_Fraction(&def_fps, &min_fps, &max_fps),
            SPA_FORMAT_VIDEO_maxFramerate, SPA_POD_CHOICE_RANGE_Fraction(&def_fps, &min_max_fps, &max_fps)
        );
    }

    if (pw_stream_connect(
            pw.stream,
            PW_DIRECTION_OUTPUT,
            PW_ID_ANY,
            PW_STREAM_FLAG_DRIVER | PW_STREAM_FLAG_MAP_BUFFERS,
            params,
            1
        ) < 0) {
        pw_thread_loop_unlock(pw.loop);
        pw_stream_destroy(pw.stream);
        pw_thread_loop_destroy(pw.loop);
        cleanup_wayland(&cap);
        pw_deinit();
        return 3;
    }

    if (pw_thread_loop_start(pw.loop) < 0) {
        pw_thread_loop_unlock(pw.loop);
        pw_stream_destroy(pw.stream);
        pw_thread_loop_destroy(pw.loop);
        cleanup_wayland(&cap);
        pw_deinit();
        return 3;
    }

    for (int wait_i = 0; wait_i < 5 && g_running; wait_i++) {
        if (pw.node_id != PW_ID_ANY &&
            (pw.state == PW_STREAM_STATE_PAUSED || pw.state == PW_STREAM_STATE_STREAMING)) {
            break;
        }
        if (pw.state == PW_STREAM_STATE_ERROR) {
            break;
        }
        pw_thread_loop_timed_wait(pw.loop, 1);
    }

    uint32_t node_id = pw.node_id;
    enum pw_stream_state cur_state = pw.state;
    pw_thread_loop_unlock(pw.loop);

    if (node_id == PW_ID_ANY || cur_state == PW_STREAM_STATE_ERROR) {
        fprintf(stderr, "veyra-screencast-helper: PipeWire stream failed to expose a node id\n");
        pw_thread_loop_stop(pw.loop);
        pw_stream_destroy(pw.stream);
        pw_thread_loop_destroy(pw.loop);
        cleanup_wayland(&cap);
        pw_deinit();
        return 3;
    }

    printf("{\"node_id\":%u,\"width\":%u,\"height\":%u,\"source_type\":1}\n",
           node_id, cap.width, cap.height);
    fflush(stdout);

    int interval_ms = 1000 / fps;
    while (g_running) {
        struct pollfd pfd = {
            .fd = STDIN_FILENO,
            .events = POLLHUP | POLLERR,
            .revents = 0,
        };
        int pr = poll(&pfd, 1, interval_ms);
        if (pr > 0 && (pfd.revents & (POLLHUP | POLLERR | POLLNVAL))) {
            break;
        }
        if (!g_running) {
            break;
        }

        pw_thread_loop_lock(pw.loop);
        enum pw_stream_state s = pw.state;
        pw_thread_loop_unlock(pw.loop);
        if (s == PW_STREAM_STATE_ERROR || s == PW_STREAM_STATE_UNCONNECTED) {
            break;
        }
        if (s == PW_STREAM_STATE_STREAMING) {
            if (!capture_one_frame(&cap, false)) {
                break;
            }
            push_pipewire_frame(&pw, &cap);
        }
    }

    pw_thread_loop_stop(pw.loop);
    pw_thread_loop_lock(pw.loop);
    pw_stream_destroy(pw.stream);
    pw_thread_loop_unlock(pw.loop);
    pw_thread_loop_destroy(pw.loop);
    cleanup_wayland(&cap);
    pw_deinit();
    return 0;
}
