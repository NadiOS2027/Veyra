// SPDX-License-Identifier: MIT
#include "wayland_screencopy.hpp"
#include "wlr-screencopy-unstable-v1-client-protocol.h"

#include <QProcess>
#include <QTemporaryFile>

#include <wayland-client.h>

#include <algorithm>
#include <chrono>
#include <cstring>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sys/mman.h>
#include <unistd.h>

namespace veyra::capture {

namespace {

struct OutputBindingData {
    WaylandScreencopy* owner = nullptr;
    uint32_t globalName = 0;
};

void outputGeometry(void* data, wl_output* /*out*/, int32_t x, int32_t y, int32_t /*pw*/, int32_t /*ph*/,
    int32_t /*subpixel*/, const char* /*make*/, const char* /*model*/, int32_t /*transform*/) {
    auto* info = static_cast<OutputInfo*>(data);
    info->geometry.moveTo(x, y);
}

void outputMode(void* data, wl_output* /*out*/, uint32_t flags, int32_t width, int32_t height, int32_t /*refresh*/) {
    auto* info = static_cast<OutputInfo*>(data);
    if (flags & WL_OUTPUT_MODE_CURRENT) {
        info->widthPx = width;
        info->heightPx = height;
        info->geometry.setSize(QSize(width, height));
    } else if (info->widthPx == 0 || info->heightPx == 0) {
        info->widthPx = width;
        info->heightPx = height;
    }
}

void outputDone(void* /*data*/, wl_output* /*out*/) {
}

void outputScale(void* data, wl_output* /*out*/, int32_t factor) {
    auto* info = static_cast<OutputInfo*>(data);
    if (factor > 0)
        info->scale = factor;
}

void outputName(void* data, wl_output* /*out*/, const char* name) {
    auto* info = static_cast<OutputInfo*>(data);
    if (name)
        info->name = QString::fromUtf8(name);
}

void outputDescription(void* /*data*/, wl_output* /*out*/, const char* /*description*/) {
}

const wl_output_listener kOutputListener = {
    outputGeometry,
    outputMode,
    outputDone,
    outputScale,
    outputName,
    outputDescription,
};

struct FrameWaitState {
    bool gotBuffer = false;
    bool bufferDone = false;
    bool copySent = false;
    bool ready = false;
    bool failed = false;
    bool yInvert = false;
    uint32_t format = 0;
    uint32_t width = 0;
    uint32_t height = 0;
    uint32_t stride = 0;
};

void frameBuffer(void* data, zwlr_screencopy_frame_v1* /*frame*/,
    uint32_t format, uint32_t width, uint32_t height, uint32_t stride) {
    auto* st = static_cast<FrameWaitState*>(data);
    st->gotBuffer = true;
    st->format = format;
    st->width = width;
    st->height = height;
    st->stride = stride;
}

void frameFlags(void* data, zwlr_screencopy_frame_v1* /*frame*/, uint32_t flags) {
    auto* st = static_cast<FrameWaitState*>(data);
    st->yInvert = (flags & ZWLR_SCREENCOPY_FRAME_V1_FLAGS_Y_INVERT) != 0;
}

void frameReady(void* data, zwlr_screencopy_frame_v1* /*frame*/,
    uint32_t /*tvSecHi*/, uint32_t /*tvSecLo*/, uint32_t /*tvNsec*/) {
    auto* st = static_cast<FrameWaitState*>(data);
    st->ready = true;
}

void frameFailed(void* data, zwlr_screencopy_frame_v1* /*frame*/) {
    auto* st = static_cast<FrameWaitState*>(data);
    st->failed = true;
}

void frameDamage(void* /*data*/, zwlr_screencopy_frame_v1* /*frame*/,
    uint32_t /*x*/, uint32_t /*y*/, uint32_t /*w*/, uint32_t /*h*/) {
}

void frameLinuxDmabuf(void* /*data*/, zwlr_screencopy_frame_v1* /*frame*/,
    uint32_t /*format*/, uint32_t /*width*/, uint32_t /*height*/) {
}

void frameBufferDone(void* data, zwlr_screencopy_frame_v1* /*frame*/) {
    auto* st = static_cast<FrameWaitState*>(data);
    st->bufferDone = true;
}

const zwlr_screencopy_frame_v1_listener kFrameListener = {
    frameBuffer,
    frameFlags,
    frameReady,
    frameFailed,
    frameDamage,
    frameLinuxDmabuf,
    frameBufferDone,
};

const wl_registry_listener kRegistryListener = {
    nullptr,
    nullptr,
};

} // namespace

WaylandScreencopy::WaylandScreencopy() {
    ensureConnected();
}

WaylandScreencopy::~WaylandScreencopy() {
    disconnectDisplay();
}

void WaylandScreencopy::onRegistryGlobal(void* data, wl_registry* reg, uint32_t name, const char* iface, uint32_t version) {
    auto* self = static_cast<WaylandScreencopy*>(data);
    if (!self || !iface)
        return;
    if (std::strcmp(iface, wl_shm_interface.name) == 0 && !self->m_shm) {
        self->m_shm = static_cast<wl_shm*>(wl_registry_bind(reg, name, &wl_shm_interface, 1));
    } else if (std::strcmp(iface, zwlr_screencopy_manager_v1_interface.name) == 0 && !self->m_screencopyMgr) {
        self->m_screencopyVersion = std::min(version, 3u);
        self->m_screencopyMgr = static_cast<zwlr_screencopy_manager_v1*>(
            wl_registry_bind(reg, name, &zwlr_screencopy_manager_v1_interface, self->m_screencopyVersion));
    } else if (std::strcmp(iface, wl_output_interface.name) == 0) {
        for (const OutputInfo& existing : std::as_const(self->m_outputs)) {
            if (existing.globalName == name)
                return;
        }
        const uint32_t ver = std::min(version, 4u);
        OutputInfo info;
        info.globalName = name;
        info.output = static_cast<wl_output*>(wl_registry_bind(reg, name, &wl_output_interface, ver));
        self->m_outputs.push_back(info);
        OutputInfo* stablePtr = &self->m_outputs.back();
        if (stablePtr->output)
            wl_output_add_listener(stablePtr->output, &kOutputListener, stablePtr);
    }
}

void WaylandScreencopy::onRegistryGlobalRemove(void* data, wl_registry* /*reg*/, uint32_t name) {
    auto* self = static_cast<WaylandScreencopy*>(data);
    if (!self)
        return;
    for (auto it = self->m_outputs.begin(); it != self->m_outputs.end();) {
        if (it->globalName == name) {
            if (it->output)
                wl_output_destroy(it->output);
            it = self->m_outputs.erase(it);
        } else {
            ++it;
        }
    }
}

bool WaylandScreencopy::ensureConnected() {
    if (m_display)
        return true;

    m_display = wl_display_connect(nullptr);
    if (!m_display)
        return false;

    static const wl_registry_listener listener = {
        WaylandScreencopy::onRegistryGlobal,
        WaylandScreencopy::onRegistryGlobalRemove,
    };

    m_registry = wl_display_get_registry(m_display);
    wl_registry_add_listener(m_registry, &listener, this);
    wl_display_roundtrip(m_display);
    if (!m_outputs.empty())
        wl_display_roundtrip(m_display);

    Q_UNUSED(kRegistryListener);
    return true;
}

void WaylandScreencopy::disconnectDisplay() {
    releaseShmBuffer();
    for (OutputInfo& info : m_outputs) {
        if (info.output)
            wl_output_destroy(info.output);
    }
    m_outputs.clear();
    if (m_screencopyMgr) {
        zwlr_screencopy_manager_v1_destroy(m_screencopyMgr);
        m_screencopyMgr = nullptr;
    }
    if (m_shm) {
        wl_shm_destroy(m_shm);
        m_shm = nullptr;
    }
    if (m_registry) {
        wl_registry_destroy(m_registry);
        m_registry = nullptr;
    }
    if (m_display) {
        wl_display_disconnect(m_display);
        m_display = nullptr;
    }
}

bool WaylandScreencopy::isScreencopySupported() {
    return ensureConnected() && m_screencopyMgr != nullptr && m_shm != nullptr && !m_outputs.empty();
}

QList<OutputInfo> WaylandScreencopy::outputs() {
    ensureConnected();
    QList<OutputInfo> list;
    list.reserve(static_cast<qsizetype>(m_outputs.size()));
    for (const OutputInfo& out : m_outputs)
        list.append(out);
    return list;
}

void WaylandScreencopy::releaseShmBuffer() {
    if (m_slot.buffer) {
        wl_buffer_destroy(m_slot.buffer);
        m_slot.buffer = nullptr;
    }
    if (m_slot.pool) {
        wl_shm_pool_destroy(m_slot.pool);
        m_slot.pool = nullptr;
    }
    if (m_slot.data && m_slot.data != MAP_FAILED) {
        munmap(m_slot.data, m_slot.size);
        m_slot.data = nullptr;
    }
    if (m_slot.fd >= 0) {
        ::close(m_slot.fd);
        m_slot.fd = -1;
    }
    m_slot = ShmSlot{};
}

bool WaylandScreencopy::ensureShmBuffer(uint32_t format, uint32_t width, uint32_t height, uint32_t stride) {
    const size_t neededSize = static_cast<size_t>(stride) * static_cast<size_t>(height);
    if (neededSize == 0)
        return false;

    if (m_slot.buffer && m_slot.format == format && m_slot.width == width
        && m_slot.height == height && m_slot.stride == stride && m_slot.size >= neededSize) {
        return true;
    }

    releaseShmBuffer();

    const int fd = memfd_create("veyra-capture-shm", MFD_CLOEXEC);
    if (fd < 0)
        return false;
    if (ftruncate(fd, static_cast<off_t>(neededSize)) != 0) {
        ::close(fd);
        return false;
    }
    void* map = mmap(nullptr, neededSize, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (map == MAP_FAILED) {
        ::close(fd);
        return false;
    }

    wl_shm_pool* pool = wl_shm_create_pool(m_shm, fd, static_cast<int32_t>(neededSize));
    if (!pool) {
        munmap(map, neededSize);
        ::close(fd);
        return false;
    }
    wl_buffer* buffer = wl_shm_pool_create_buffer(
        pool,
        0,
        static_cast<int32_t>(width),
        static_cast<int32_t>(height),
        static_cast<int32_t>(stride),
        format);
    if (!buffer) {
        wl_shm_pool_destroy(pool);
        munmap(map, neededSize);
        ::close(fd);
        return false;
    }

    m_slot.format = format;
    m_slot.width = width;
    m_slot.height = height;
    m_slot.stride = stride;
    m_slot.size = neededSize;
    m_slot.fd = fd;
    m_slot.data = map;
    m_slot.pool = pool;
    m_slot.buffer = buffer;
    return true;
}

const OutputInfo* WaylandScreencopy::selectOutput(const QString& preferredName) const {
    if (m_outputs.empty())
        return nullptr;
    if (!preferredName.isEmpty()) {
        for (const OutputInfo& out : m_outputs) {
            if (out.name == preferredName)
                return &out;
        }
    }
    return &m_outputs.front();
}

GrabResult WaylandScreencopy::grabOutput(const QString& preferredOutputName, bool includeCursor) {
    const auto t0 = std::chrono::steady_clock::now();
    GrabResult res;

    if (!isScreencopySupported()) {
        return grabViaGrimFallback(preferredOutputName, includeCursor);
    }

    // Pump any pending registry/output events quickly before capturing
    wl_display_dispatch_pending(m_display);

    const OutputInfo* target = selectOutput(preferredOutputName);
    if (!target || !target->output) {
        res.error = QStringLiteral("No active Wayland output available for capture");
        return res;
    }
    res.outputName = target->name;
    res.outputScale = std::max(1, target->scale);

    zwlr_screencopy_frame_v1* frame = zwlr_screencopy_manager_v1_capture_output(
        m_screencopyMgr,
        includeCursor ? 1 : 0,
        target->output);
    if (!frame) {
        res.error = QStringLiteral("Failed to create zwlr_screencopy_frame_v1");
        return res;
    }

    FrameWaitState st;
    zwlr_screencopy_frame_v1_add_listener(frame, &kFrameListener, &st);
    wl_display_flush(m_display);

    const int wlFd = wl_display_get_fd(m_display);
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::milliseconds(600);

    auto waitEvents = [&]() -> bool {
        if (wl_display_dispatch_pending(m_display) < 0)
            return false;
        while (!st.ready && !st.failed) {
            if (!st.copySent && st.gotBuffer && (st.bufferDone || m_screencopyVersion < 3)) {
                if (!ensureShmBuffer(st.format, st.width, st.height, st.stride)) {
                    res.error = QStringLiteral("Failed allocating memfd wl_shm capture buffer");
                    return false;
                }
                st.copySent = true;
                zwlr_screencopy_frame_v1_copy(frame, m_slot.buffer);
                wl_display_flush(m_display);
            }

            const auto now = std::chrono::steady_clock::now();
            if (now >= deadline) {
                res.error = QStringLiteral("Timed out waiting for Wayland screencopy frame");
                return false;
            }
            const int remMs = static_cast<int>(
                std::chrono::duration_cast<std::chrono::milliseconds>(deadline - now).count());

            while (wl_display_prepare_read(m_display) != 0) {
                if (wl_display_dispatch_pending(m_display) < 0)
                    return false;
                if (st.ready || st.failed) {
                    return true;
                }
            }
            wl_display_flush(m_display);

            pollfd pfd{};
            pfd.fd = wlFd;
            pfd.events = POLLIN;
            const int pr = ::poll(&pfd, 1, std::max(1, remMs));
            if (pr <= 0) {
                wl_display_cancel_read(m_display);
                if (pr < 0 && errno == EINTR)
                    continue;
                res.error = QStringLiteral("Wayland screencopy poll failed or timed out");
                return false;
            }
            if (wl_display_read_events(m_display) < 0)
                return false;
            if (wl_display_dispatch_pending(m_display) < 0)
                return false;
        }
        return true;
    };

    const bool loopOk = waitEvents();
    zwlr_screencopy_frame_v1_destroy(frame);
    wl_display_flush(m_display);

    if (st.failed) {
        res.lockedOrDenied = true;
        res.error = QStringLiteral("Screen capture denied or session locked (screencopy failed)");
        return res;
    }
    if (!loopOk || !st.ready || !m_slot.data || st.width == 0 || st.height == 0) {
        if (res.error.isEmpty())
            res.error = QStringLiteral("Incomplete screencopy frame");
        return res;
    }

    QImage outImg(static_cast<int>(st.width), static_cast<int>(st.height), QImage::Format_RGB32);
    if (outImg.isNull()) {
        res.error = QStringLiteral("Failed allocating QImage for captured frame");
        return res;
    }

    const auto* srcBase = static_cast<const uint8_t*>(m_slot.data);
    const size_t rowBytes = static_cast<size_t>(st.width) * 4u;
    const bool convertRgbaToBgra = (st.format == WL_SHM_FORMAT_ABGR8888 || st.format == WL_SHM_FORMAT_XBGR8888);

    if (!st.yInvert && !convertRgbaToBgra && static_cast<size_t>(outImg.bytesPerLine()) == st.stride) {
        std::memcpy(outImg.bits(), srcBase, rowBytes * st.height);
    } else {
        for (uint32_t y = 0; y < st.height; ++y) {
            const uint32_t srcY = st.yInvert ? (st.height - 1u - y) : y;
            const uint8_t* srcRow = srcBase + static_cast<size_t>(srcY) * st.stride;
            uint8_t* dstRow = outImg.scanLine(static_cast<int>(y));
            if (!convertRgbaToBgra) {
                std::memcpy(dstRow, srcRow, rowBytes);
            } else {
                for (uint32_t x = 0; x < st.width; ++x) {
                    dstRow[x * 4 + 0] = srcRow[x * 4 + 2];
                    dstRow[x * 4 + 1] = srcRow[x * 4 + 1];
                    dstRow[x * 4 + 2] = srcRow[x * 4 + 0];
                    dstRow[x * 4 + 3] = 255;
                }
            }
        }
    }

    const auto t1 = std::chrono::steady_clock::now();
    res.ok = true;
    res.image = std::move(outImg);
    res.grabMs = std::chrono::duration<double, std::milli>(t1 - t0).count();
    return res;
}

GrabResult WaylandScreencopy::grabViaGrimFallback(const QString& preferredOutputName, bool includeCursor) {
    const auto t0 = std::chrono::steady_clock::now();
    GrabResult res;

    QTemporaryFile tmp(QStringLiteral("/tmp/veyra-capture-XXXXXX.png"));
    if (!tmp.open()) {
        res.error = QStringLiteral("Failed to create temporary capture file");
        return res;
    }
    const QString path = tmp.fileName();
    tmp.close();

    QStringList args;
    if (includeCursor)
        args << QStringLiteral("-c");
    if (!preferredOutputName.isEmpty())
        args << QStringLiteral("-o") << preferredOutputName;
    args << path;

    QProcess grim;
    grim.start(QStringLiteral("grim"), args);
    if (!grim.waitForFinished(3000) || grim.exitCode() != 0) {
        res.lockedOrDenied = (grim.exitCode() != 0);
        res.error = QString::fromUtf8(grim.readAllStandardError()).trimmed();
        if (res.error.isEmpty())
            res.error = QStringLiteral("grim fallback failed");
        QFile::remove(path);
        return res;
    }

    QImage img(path);
    QFile::remove(path);
    if (img.isNull()) {
        res.error = QStringLiteral("Captured image could not be decoded");
        return res;
    }

    const auto t1 = std::chrono::steady_clock::now();
    res.ok = true;
    res.image = img.convertToFormat(QImage::Format_RGB32);
    res.outputName = preferredOutputName;
    res.grabMs = std::chrono::duration<double, std::milli>(t1 - t0).count();
    return res;
}

} // namespace veyra::capture
