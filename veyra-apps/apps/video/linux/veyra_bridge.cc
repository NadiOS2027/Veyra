#include "veyra_bridge.h"

#include <gio/gio.h>
#include <gdk/gdk.h>
#include <string.h>

namespace {

struct VeyraBridge {
  GtkWindow* window = nullptr;
  FlMethodChannel* channel = nullptr;
  GDBusConnection* bus = nullptr;
  guint config_sub_id = 0;
  guint owner_sub_id = 0;
  GFileMonitor* dir_monitor = nullptr;
  guint32 screensaver_cookie = 0;
  gboolean destroyed = FALSE;
};

static gboolean is_wayland_display() {
  GdkDisplay* display = gdk_display_get_default();
  if (!display) return FALSE;
  const char* name = g_type_name(G_TYPE_FROM_INSTANCE(display));
  return name && g_str_has_prefix(name, "GdkWayland");
}

static gchar* resolve_veyra_state_dir() {
  const char* xdg_state = g_getenv("XDG_STATE_HOME");
  if (xdg_state && xdg_state[0] != '\0') {
    return g_build_filename(xdg_state, "veyra", nullptr);
  }
  return g_build_filename(g_get_home_dir(), ".local", "state", "veyra", nullptr);
}

static void on_get_all_finished(GObject* source, GAsyncResult* res, gpointer user_data) {
  auto* bridge = static_cast<VeyraBridge*>(user_data);
  if (bridge->destroyed || !bridge->channel) {
    return;
  }
  g_autoptr(GError) error = nullptr;
  g_autoptr(GVariant) result = g_dbus_connection_call_finish(
      G_DBUS_CONNECTION(source), res, &error);
  if (!result || error) {
    return;
  }
  const gchar* json = nullptr;
  if (g_variant_is_of_type(result, G_VARIANT_TYPE("(s)"))) {
    g_variant_get(result, "(&s)", &json);
  }
  if (json && json[0] != '\0') {
    g_autoptr(FlValue) arg = fl_value_new_string(json);
    fl_method_channel_invoke_method(bridge->channel, "onConfigChanged", arg,
                                    nullptr, nullptr, nullptr);
  }
}

static void fetch_config_async(VeyraBridge* bridge) {
  if (!bridge->bus || bridge->destroyed) return;
  g_dbus_connection_call(
      bridge->bus,
      "org.veyra.Services1",
      "/org/veyra/Services1/Config",
      "org.veyra.Services1.Config",
      "GetAll",
      nullptr,
      G_VARIANT_TYPE("(s)"),
      G_DBUS_CALL_FLAGS_NONE,
      1500,
      nullptr,
      on_get_all_finished,
      bridge);
}

static void on_dbus_config_changed(GDBusConnection*,
                                   const gchar*,
                                   const gchar*,
                                   const gchar*,
                                   const gchar*,
                                   GVariant* parameters,
                                   gpointer user_data) {
  auto* bridge = static_cast<VeyraBridge*>(user_data);
  if (bridge->destroyed || !bridge->channel || !parameters) return;
  if (g_variant_is_of_type(parameters, G_VARIANT_TYPE("(ass)"))) {
    g_autoptr(GVariantIter) iter = nullptr;
    const gchar* json = nullptr;
    g_variant_get(parameters, "(as&s)", &iter, &json);
    if (json && json[0] != '\0') {
      g_autoptr(FlValue) arg = fl_value_new_string(json);
      fl_method_channel_invoke_method(bridge->channel, "onConfigChanged", arg,
                                      nullptr, nullptr, nullptr);
    }
  }
}

static void on_dbus_owner_changed(GDBusConnection*,
                                  const gchar*,
                                  const gchar*,
                                  const gchar*,
                                  const gchar*,
                                  GVariant* parameters,
                                  gpointer user_data) {
  auto* bridge = static_cast<VeyraBridge*>(user_data);
  if (bridge->destroyed || !parameters) return;
  if (g_variant_is_of_type(parameters, G_VARIANT_TYPE("(sss)"))) {
    const gchar* name = nullptr;
    const gchar* old_owner = nullptr;
    const gchar* new_owner = nullptr;
    g_variant_get(parameters, "(&s&s&s)", &name, &old_owner, &new_owner);
    if (name && g_strcmp0(name, "org.veyra.Services1") == 0 &&
        new_owner && new_owner[0] != '\0') {
      fetch_config_async(bridge);
    }
  }
}

static void on_state_dir_changed(GFileMonitor*,
                                 GFile* file,
                                 GFile* other_file,
                                 GFileMonitorEvent,
                                 gpointer user_data) {
  auto* bridge = static_cast<VeyraBridge*>(user_data);
  if (bridge->destroyed || !bridge->channel) return;
  auto matches_scheme = [](GFile* f) -> gboolean {
    if (!f) return FALSE;
    g_autofree gchar* base = g_file_get_basename(f);
    return base && g_strcmp0(base, "scheme.json") == 0;
  };
  if (matches_scheme(file) || matches_scheme(other_file)) {
    fl_method_channel_invoke_method(bridge->channel, "onSchemeChanged", nullptr,
                                    nullptr, nullptr, nullptr);
  }
}

struct FileDialogCtx {
  GtkFileChooserNative* native = nullptr;
  FlMethodCall* call = nullptr;
};

static void on_file_dialog_response(GtkNativeDialog* dialog,
                                    gint response_id,
                                    gpointer user_data) {
  auto* ctx = static_cast<FileDialogCtx*>(user_data);
  g_autoptr(FlValue) result = fl_value_new_null();
  if (response_id == GTK_RESPONSE_ACCEPT) {
    g_autofree gchar* path = gtk_file_chooser_get_filename(GTK_FILE_CHOOSER(dialog));
    if (path) {
      result = fl_value_new_string(path);
    }
  }
  fl_method_call_respond_success(ctx->call, result, nullptr);
  g_object_unref(ctx->call);
  g_object_unref(ctx->native);
  g_free(ctx);
}

static void handle_file_dialog(VeyraBridge* bridge,
                               FlMethodCall* method_call,
                               GtkFileChooserAction action) {
  FlValue* args = fl_method_call_get_args(method_call);
  const gchar* title = "Select";
  const gchar* file_name = nullptr;
  FlValue* exts = nullptr;
  if (args && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
    FlValue* t = fl_value_lookup_string(args, "title");
    if (t && fl_value_get_type(t) == FL_VALUE_TYPE_STRING) {
      title = fl_value_get_string(t);
    }
    FlValue* fn = fl_value_lookup_string(args, "fileName");
    if (fn && fl_value_get_type(fn) == FL_VALUE_TYPE_STRING) {
      file_name = fl_value_get_string(fn);
    }
    exts = fl_value_lookup_string(args, "extensions");
  }

  GtkFileChooserNative* native = gtk_file_chooser_native_new(
      title,
      bridge->window,
      action,
      nullptr,
      nullptr);

  if (action == GTK_FILE_CHOOSER_ACTION_SAVE) {
    gtk_file_chooser_set_do_overwrite_confirmation(GTK_FILE_CHOOSER(native), TRUE);
    if (file_name && file_name[0] != '\0') {
      gtk_file_chooser_set_current_name(GTK_FILE_CHOOSER(native), file_name);
    }
  }

  if (exts && fl_value_get_type(exts) == FL_VALUE_TYPE_LIST &&
      fl_value_get_length(exts) > 0) {
    GtkFileFilter* filter = gtk_file_filter_new();
    gtk_file_filter_set_name(filter, title);
    const size_t n = fl_value_get_length(exts);
    for (size_t i = 0; i < n; ++i) {
      FlValue* item = fl_value_get_list_value(exts, i);
      if (item && fl_value_get_type(item) == FL_VALUE_TYPE_STRING) {
        g_autofree gchar* pat = g_strdup_printf("*.%s", fl_value_get_string(item));
        gtk_file_filter_add_pattern(filter, pat);
      }
    }
    gtk_file_chooser_add_filter(GTK_FILE_CHOOSER(native), filter);
    GtkFileFilter* all_filter = gtk_file_filter_new();
    gtk_file_filter_set_name(all_filter, "*");
    gtk_file_filter_add_pattern(all_filter, "*");
    gtk_file_chooser_add_filter(GTK_FILE_CHOOSER(native), all_filter);
  }

  auto* ctx = g_new0(FileDialogCtx, 1);
  ctx->native = native;
  ctx->call = FL_METHOD_CALL(g_object_ref(method_call));
  g_signal_connect(native, "response", G_CALLBACK(on_file_dialog_response), ctx);
  gtk_native_dialog_show(GTK_NATIVE_DIALOG(native));
}

static void on_inhibit_finished(GObject* source, GAsyncResult* res, gpointer user_data) {
  auto* bridge = static_cast<VeyraBridge*>(user_data);
  if (bridge->destroyed) return;
  g_autoptr(GError) error = nullptr;
  g_autoptr(GVariant) ret = g_dbus_connection_call_finish(
      G_DBUS_CONNECTION(source), res, &error);
  if (ret && !error && g_variant_is_of_type(ret, G_VARIANT_TYPE("(u)"))) {
    g_variant_get(ret, "(u)", &bridge->screensaver_cookie);
  }
}

static void set_wakelock(VeyraBridge* bridge, gboolean enable) {
  if (!bridge->bus || bridge->destroyed) return;
  if (enable) {
    if (bridge->screensaver_cookie != 0) return;
    g_dbus_connection_call(
        bridge->bus,
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
        "Inhibit",
        g_variant_new("(ss)", "org.veyra.Video", "Playing video"),
        G_VARIANT_TYPE("(u)"),
        G_DBUS_CALL_FLAGS_NONE,
        1500,
        nullptr,
        on_inhibit_finished,
        bridge);
  } else if (bridge->screensaver_cookie != 0) {
    guint32 cookie = bridge->screensaver_cookie;
    bridge->screensaver_cookie = 0;
    g_dbus_connection_call(
        bridge->bus,
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
        "UnInhibit",
        g_variant_new("(u)", cookie),
        nullptr,
        G_DBUS_CALL_FLAGS_NONE,
        1500,
        nullptr,
        nullptr,
        nullptr);
  }
}

static void handle_method_call(FlMethodChannel*,
                               FlMethodCall* method_call,
                               gpointer user_data) {
  auto* bridge = static_cast<VeyraBridge*>(user_data);
  const gchar* method = fl_method_call_get_name(method_call);
  FlValue* args = fl_method_call_get_args(method_call);

  if (g_strcmp0(method, "getConfigJson") == 0) {
    if (!bridge->bus) {
      g_autoptr(FlValue) empty = fl_value_new_string("");
      fl_method_call_respond_success(method_call, empty, nullptr);
      return;
    }
    g_autoptr(GError) error = nullptr;
    g_autoptr(GVariant) result = g_dbus_connection_call_sync(
        bridge->bus,
        "org.veyra.Services1",
        "/org/veyra/Services1/Config",
        "org.veyra.Services1.Config",
        "GetAll",
        nullptr,
        G_VARIANT_TYPE("(s)"),
        G_DBUS_CALL_FLAGS_NONE,
        1500,
        nullptr,
        &error);
    const gchar* json = "";
    if (result && !error && g_variant_is_of_type(result, G_VARIANT_TYPE("(s)"))) {
      g_variant_get(result, "(&s)", &json);
    }
    g_autoptr(FlValue) val = fl_value_new_string(json ? json : "");
    fl_method_call_respond_success(method_call, val, nullptr);
    return;
  }

  if (g_strcmp0(method, "setTitle") == 0) {
    if (bridge->window && args && fl_value_get_type(args) == FL_VALUE_TYPE_STRING) {
      gtk_window_set_title(bridge->window, fl_value_get_string(args));
    }
    fl_method_call_respond_success(method_call, nullptr, nullptr);
    return;
  }

  if (g_strcmp0(method, "setFullscreen") == 0) {
    if (bridge->window && args && fl_value_get_type(args) == FL_VALUE_TYPE_BOOL) {
      if (fl_value_get_bool(args)) {
        gtk_window_fullscreen(bridge->window);
      } else {
        gtk_window_unfullscreen(bridge->window);
      }
    }
    fl_method_call_respond_success(method_call, nullptr, nullptr);
    return;
  }

  if (g_strcmp0(method, "toggleMaximize") == 0) {
    if (bridge->window) {
      if (gtk_window_is_maximized(bridge->window)) {
        gtk_window_unmaximize(bridge->window);
      } else {
        gtk_window_maximize(bridge->window);
      }
    }
    fl_method_call_respond_success(method_call, nullptr, nullptr);
    return;
  }

  if (g_strcmp0(method, "minimize") == 0) {
    if (bridge->window) {
      gtk_window_iconify(bridge->window);
    }
    fl_method_call_respond_success(method_call, nullptr, nullptr);
    return;
  }

  if (g_strcmp0(method, "close") == 0) {
    if (bridge->window) {
      gtk_window_close(bridge->window);
    }
    fl_method_call_respond_success(method_call, nullptr, nullptr);
    return;
  }

  if (g_strcmp0(method, "startDrag") == 0) {
    if (bridge->window && is_wayland_display()) {
      GdkDisplay* display = gdk_display_get_default();
      GdkSeat* seat = display ? gdk_display_get_default_seat(display) : nullptr;
      GdkDevice* pointer = seat ? gdk_seat_get_pointer(seat) : nullptr;
      if (pointer) {
        gint root_x = 0, root_y = 0;
        gdk_device_get_position(pointer, nullptr, &root_x, &root_y);
        gtk_window_begin_move_drag(bridge->window, 1, root_x, root_y, GDK_CURRENT_TIME);
      }
    }
    fl_method_call_respond_success(method_call, nullptr, nullptr);
    return;
  }

  if (g_strcmp0(method, "setWakelock") == 0) {
    gboolean enable = (args && fl_value_get_type(args) == FL_VALUE_TYPE_BOOL)
                          ? fl_value_get_bool(args)
                          : FALSE;
    set_wakelock(bridge, enable);
    fl_method_call_respond_success(method_call, nullptr, nullptr);
    return;
  }

  if (g_strcmp0(method, "pickFile") == 0) {
    handle_file_dialog(bridge, method_call, GTK_FILE_CHOOSER_ACTION_OPEN);
    return;
  }

  if (g_strcmp0(method, "pickDirectory") == 0) {
    handle_file_dialog(bridge, method_call, GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER);
    return;
  }

  if (g_strcmp0(method, "saveFile") == 0) {
    handle_file_dialog(bridge, method_call, GTK_FILE_CHOOSER_ACTION_SAVE);
    return;
  }

  fl_method_call_respond_not_implemented(method_call, nullptr);
}

static void on_view_destroy(GtkWidget*, gpointer user_data) {
  auto* bridge = static_cast<VeyraBridge*>(user_data);
  bridge->destroyed = TRUE;
  set_wakelock(bridge, FALSE);
  if (bridge->bus) {
    if (bridge->config_sub_id) {
      g_dbus_connection_signal_unsubscribe(bridge->bus, bridge->config_sub_id);
      bridge->config_sub_id = 0;
    }
    if (bridge->owner_sub_id) {
      g_dbus_connection_signal_unsubscribe(bridge->bus, bridge->owner_sub_id);
      bridge->owner_sub_id = 0;
    }
    g_object_unref(bridge->bus);
    bridge->bus = nullptr;
  }
  if (bridge->dir_monitor) {
    g_file_monitor_cancel(bridge->dir_monitor);
    g_object_unref(bridge->dir_monitor);
    bridge->dir_monitor = nullptr;
  }
  if (bridge->channel) {
    fl_method_channel_set_method_call_handler(bridge->channel, nullptr, nullptr, nullptr);
    g_object_unref(bridge->channel);
    bridge->channel = nullptr;
  }
  g_free(bridge);
}

}  // namespace

void veyra_bridge_attach(FlView* view, GtkWindow* window) {
  auto* bridge = g_new0(VeyraBridge, 1);
  bridge->window = window;

  FlEngine* engine = fl_view_get_engine(view);
  FlBinaryMessenger* messenger = fl_engine_get_binary_messenger(engine);
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  bridge->channel = fl_method_channel_new(
      messenger, "org.veyra.Video/system", FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(
      bridge->channel, handle_method_call, bridge, nullptr);

  g_autoptr(GError) bus_err = nullptr;
  bridge->bus = g_bus_get_sync(G_BUS_TYPE_SESSION, nullptr, &bus_err);
  if (bridge->bus && !bus_err) {
    bridge->config_sub_id = g_dbus_connection_signal_subscribe(
        bridge->bus,
        "org.veyra.Services1",
        "org.veyra.Services1.Config",
        "ConfigChanged",
        "/org/veyra/Services1/Config",
        nullptr,
        G_DBUS_SIGNAL_FLAGS_NONE,
        on_dbus_config_changed,
        bridge,
        nullptr);
    bridge->owner_sub_id = g_dbus_connection_signal_subscribe(
        bridge->bus,
        "org.freedesktop.DBus",
        "org.freedesktop.DBus",
        "NameOwnerChanged",
        "/org/freedesktop/DBus",
        "org.veyra.Services1",
        G_DBUS_SIGNAL_FLAGS_NONE,
        on_dbus_owner_changed,
        bridge,
        nullptr);
  }

  g_autofree gchar* state_dir = resolve_veyra_state_dir();
  g_mkdir_with_parents(state_dir, 0755);
  g_autoptr(GFile) dir = g_file_new_for_path(state_dir);
  g_autoptr(GError) mon_err = nullptr;
  bridge->dir_monitor = g_file_monitor_directory(dir, G_FILE_MONITOR_NONE, nullptr, &mon_err);
  if (bridge->dir_monitor && !mon_err) {
    g_signal_connect(bridge->dir_monitor, "changed", G_CALLBACK(on_state_dir_changed), bridge);
  }

  g_signal_connect(view, "destroy", G_CALLBACK(on_view_destroy), bridge);
}
