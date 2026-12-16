// SPDX-License-Identifier: MIT
#pragma once

#include <QImage>
#include <QList>
#include <QRect>
#include <QString>

#include <cstdint>
#include <deque>

struct wl_display;
struct wl_registry;
struct wl_shm;
struct wl_shm_pool;
struct wl_buffer;
struct wl_output;
struct zwlr_screencopy_manager_v1;

namespace veyra::capture {

struct OutputInfo {
    uint32_t globalName = 0;
    wl_output* output = nullptr;
    QString name;
    QRect geometry;
    int widthPx = 0;
    int heightPx = 0;
    int scale = 1;
};

struct GrabResult {
    bool ok = false;
    bool lockedOrDenied = false;
    QImage image;
    QString outputName;
    int outputScale = 1;
    double grabMs = 0.0;
    QString error;
};

/// Fast resident Wayland `zwlr_screencopy_manager_v1` client with reusable `memfd` shm buffers.
class WaylandScreencopy {
public:
    WaylandScreencopy();
    ~WaylandScreencopy();

    WaylandScreencopy(const WaylandScreencopy&) = delete;
    WaylandScreencopy& operator=(const WaylandScreencopy&) = delete;

    [[nodiscard]] bool isScreencopySupported();
    [[nodiscard]] QList<OutputInfo> outputs();
    [[nodiscard]] GrabResult grabOutput(const QString& preferredOutputName = QString(), bool includeCursor = false);
    [[nodiscard]] GrabResult grabViaGrimFallback(const QString& preferredOutputName = QString(), bool includeCursor = false);

private:
    struct ShmSlot {
        uint32_t format = 0;
        uint32_t width = 0;
        uint32_t height = 0;
        uint32_t stride = 0;
        size_t size = 0;
        int fd = -1;
        void* data = nullptr;
        wl_shm_pool* pool = nullptr;
        wl_buffer* buffer = nullptr;
    };

    bool ensureConnected();
    void disconnectDisplay();
    bool ensureShmBuffer(uint32_t format, uint32_t width, uint32_t height, uint32_t stride);
    void releaseShmBuffer();
    const OutputInfo* selectOutput(const QString& preferredName) const;

    static void onRegistryGlobal(void* data, wl_registry* reg, uint32_t name, const char* iface, uint32_t version);
    static void onRegistryGlobalRemove(void* data, wl_registry* reg, uint32_t name);

    wl_display* m_display = nullptr;
    wl_registry* m_registry = nullptr;
    wl_shm* m_shm = nullptr;
    zwlr_screencopy_manager_v1* m_screencopyMgr = nullptr;
    uint32_t m_screencopyVersion = 0;
    std::deque<OutputInfo> m_outputs;
    ShmSlot m_slot;
};

} // namespace veyra::capture
