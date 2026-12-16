import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

class VeyraMonetScheme {
  const VeyraMonetScheme({
    required this.brightness,
    required this.colors,
  });

  final Brightness brightness;
  final Map<String, Color> colors;

  Color? operator [](String key) => colors[key];
}

class VeyraSystem extends ChangeNotifier {
  static final VeyraSystem _instance = VeyraSystem._internal();
  factory VeyraSystem() => _instance;
  VeyraSystem._internal();

  static const MethodChannel _channel = MethodChannel('org.veyra.Video/system');

  bool _initialized = false;
  bool _isNadiOs = false;
  String _serviceLanguage = '';
  String _serviceColorScheme = '';
  String _fontFamily = '';
  Color _accentFallback = const Color(0xFFF48FB1);
  VeyraMonetScheme? _monetScheme;
  StreamSubscription<FileSystemEvent>? _schemeWatcher;

  bool get isNadiOs => _isNadiOs;

  bool get isChinese {
    if (_serviceLanguage.isNotEmpty) {
      return _serviceLanguage.toLowerCase().startsWith('zh');
    }
    final locale = Platform.localeName;
    if (locale.isNotEmpty) {
      return locale.toLowerCase().startsWith('zh');
    }
    return WidgetsBinding.instance.platformDispatcher.locale.languageCode
        .toLowerCase()
        .startsWith('zh');
  }

  String get appTitle => resolveAppTitle(
        isNadiOs: _isNadiOs,
        isChinese: isChinese,
      );

  bool get hasMonetScheme => _monetScheme != null;

  Brightness get effectiveBrightness {
    if (_monetScheme != null) {
      return _monetScheme!.brightness;
    }
    if (_serviceColorScheme == 'light') return Brightness.light;
    if (_serviceColorScheme == 'dark') return Brightness.dark;
    return WidgetsBinding.instance.platformDispatcher.platformBrightness;
  }

  String get fontFamily => _fontFamily;

  static bool detectNadiOs(String osReleaseContent, {String envOsId = ''}) {
    final trimmedEnv = envOsId.trim().toLowerCase();
    if (trimmedEnv.isNotEmpty) {
      return trimmedEnv == 'nadios';
    }
    for (final rawLine in const LineSplitter().convert(osReleaseContent)) {
      final line = rawLine.trim();
      if (line.startsWith('ID=')) {
        final val = _unquote(line.substring(3)).toLowerCase();
        if (val == 'nadios') return true;
      } else if (line.startsWith('NAME=')) {
        final val = _unquote(line.substring(5)).trim();
        if (val == 'Nadi OS') return true;
      }
    }
    return false;
  }

  static String resolveAppTitle({
    required bool isNadiOs,
    required bool isChinese,
  }) {
    final localized = isChinese ? '视频' : 'Videos';
    return isNadiOs ? localized : 'Veyra $localized';
  }

  static Color? parseHexColor(String? raw) {
    if (raw == null) return null;
    var s = raw.trim();
    if (s.isEmpty) return null;
    if (s.startsWith('#')) s = s.substring(1);
    if (s.length == 6) {
      s = 'FF$s';
    }
    if (s.length != 8) return null;
    final value = int.tryParse(s, radix: 16);
    return value == null ? null : Color(value);
  }

  static VeyraMonetScheme? parseMonetSchemeJson(String jsonStr) {
    if (jsonStr.trim().isEmpty) return null;
    try {
      final decoded = jsonDecode(jsonStr);
      if (decoded is! Map<String, dynamic>) return null;
      final coloursObj = decoded['colours'];
      if (coloursObj is! Map) return null;

      final colors = <String, Color>{};
      coloursObj.forEach((k, v) {
        final c = parseHexColor(v?.toString());
        if (c != null) {
          colors[k.toString()] = c;
        }
      });
      if (!colors.containsKey('primary') || !colors.containsKey('surface')) {
        return null;
      }
      final mode = decoded['mode']?.toString().toLowerCase();
      final brightness =
          mode == 'light' ? Brightness.light : Brightness.dark;
      return VeyraMonetScheme(brightness: brightness, colors: colors);
    } catch (_) {
      return null;
    }
  }

  static ColorScheme colorSchemeFromMonet(
    VeyraMonetScheme scheme,
    Brightness targetBrightness,
  ) {
    final primary = scheme['primary']!;
    final base = ColorScheme.fromSeed(
      seedColor: primary,
      brightness: targetBrightness,
    );
    if (scheme.brightness != targetBrightness) {
      return base;
    }
    final surface = scheme['surface'] ?? base.surface;
    final onSurface = scheme['onSurface'] ?? base.onSurface;
    return base.copyWith(
      brightness: targetBrightness,
      primary: primary,
      onPrimary: scheme['onPrimary'] ?? base.onPrimary,
      primaryContainer: scheme['primaryContainer'] ?? base.primaryContainer,
      onPrimaryContainer:
          scheme['onPrimaryContainer'] ?? base.onPrimaryContainer,
      secondary: scheme['secondary'] ?? base.secondary,
      onSecondary: scheme['onSecondary'] ?? base.onSecondary,
      secondaryContainer:
          scheme['secondaryContainer'] ?? base.secondaryContainer,
      onSecondaryContainer:
          scheme['onSecondaryContainer'] ?? base.onSecondaryContainer,
      tertiary: scheme['tertiary'] ?? base.tertiary,
      onTertiary: scheme['onTertiary'] ?? base.onTertiary,
      tertiaryContainer:
          scheme['tertiaryContainer'] ?? base.tertiaryContainer,
      onTertiaryContainer:
          scheme['onTertiaryContainer'] ?? base.onTertiaryContainer,
      surface: surface,
      onSurface: onSurface,
      onSurfaceVariant: scheme['onSurfaceVariant'] ?? base.onSurfaceVariant,
      outline: scheme['outline'] ?? base.outline,
      outlineVariant: scheme['outlineVariant'] ?? base.outlineVariant,
      surfaceContainerLowest:
          scheme['surfaceContainerLowest'] ?? base.surfaceContainerLowest,
      surfaceContainerLow:
          scheme['surfaceContainerLow'] ?? base.surfaceContainerLow,
      surfaceContainer: scheme['surfaceContainer'] ?? base.surfaceContainer,
      surfaceContainerHigh:
          scheme['surfaceContainerHigh'] ?? base.surfaceContainerHigh,
      surfaceContainerHighest:
          scheme['surfaceContainerHighest'] ?? base.surfaceContainerHighest,
    );
  }

  ColorScheme? buildColorScheme(Brightness targetBrightness) {
    final scheme = _monetScheme;
    if (scheme != null) {
      return colorSchemeFromMonet(scheme, targetBrightness);
    }
    return ColorScheme.fromSeed(
      seedColor: _accentFallback,
      brightness: targetBrightness,
    );
  }

  Future<void> init() async {
    if (_initialized) return;
    _initialized = true;

    await _detectOsRelease();
    _channel.setMethodCallHandler(_onNativeCall);

    await _loadSchemeFile(notify: false);
    await _watchSchemeDir();

    try {
      final configJson =
          await _channel.invokeMethod<String>('getConfigJson') ?? '';
      if (configJson.isNotEmpty) {
        _applyServicesConfigJson(configJson, notify: false);
      }
    } catch (_) {}

    await setTitle(appTitle);
  }

  Future<void> _onNativeCall(MethodCall call) async {
    if (call.method == 'onConfigChanged') {
      final jsonStr = call.arguments as String? ?? '';
      if (jsonStr.isNotEmpty) {
        _applyServicesConfigJson(jsonStr, notify: true);
      }
    } else if (call.method == 'onSchemeChanged') {
      await _loadSchemeFile(notify: true);
    }
  }

  Future<void> _detectOsRelease() async {
    final envId = Platform.environment['VEYRA_OS_ID'] ?? '';
    final envName = Platform.environment['VEYRA_OS_NAME'] ?? '';
    if (envId.isNotEmpty || envName.isNotEmpty) {
      _isNadiOs = detectNadiOs(
        'ID=$envId\nNAME=$envName',
        envOsId: envId,
      );
      return;
    }
    try {
      final f = File('/etc/os-release');
      if (await f.exists()) {
        _isNadiOs = detectNadiOs(await f.readAsString());
      }
    } catch (_) {}
  }

  String _resolveSchemePath() {
    final xdgState = Platform.environment['XDG_STATE_HOME'];
    final base = (xdgState != null && xdgState.isNotEmpty)
        ? xdgState
        : '${Platform.environment['HOME'] ?? '/tmp'}/.local/state';
    return '$base/veyra/scheme.json';
  }

  Future<void> _watchSchemeDir() async {
    try {
      final schemeFile = File(_resolveSchemePath());
      final dir = schemeFile.parent;
      if (!await dir.exists()) {
        await dir.create(recursive: true);
      }
      _schemeWatcher = dir.watch().listen((event) {
        if (event.path.endsWith('/scheme.json') ||
            event.path.endsWith('scheme.json')) {
          _loadSchemeFile(notify: true);
        }
      });
    } catch (_) {}
  }

  Future<void> _loadSchemeFile({required bool notify}) async {
    try {
      final file = File(_resolveSchemePath());
      if (!await file.exists()) return;
      final parsed = parseMonetSchemeJson(await file.readAsString());
      if (parsed == null) return;
      _monetScheme = parsed;
      if (notify) {
        notifyListeners();
      }
    } catch (_) {}
  }

  void _applyServicesConfigJson(String jsonStr, {required bool notify}) {
    try {
      final decoded = jsonDecode(jsonStr);
      if (decoded is! Map<String, dynamic>) return;
      bool changed = false;

      final shell = decoded['shell'];
      if (shell is Map) {
        final nextLang = (shell['language'] ?? '').toString();
        if (nextLang != _serviceLanguage) {
          _serviceLanguage = nextLang;
          changed = true;
          unawaited(setTitle(appTitle));
        }
      }

      final appCfg = decoded['appearance'];
      if (appCfg is Map) {
        final nextScheme = (appCfg['color_scheme'] ?? '').toString();
        if (nextScheme != _serviceColorScheme) {
          _serviceColorScheme = nextScheme;
          changed = true;
        }
        final nextFont = (appCfg['font_family'] ?? '').toString();
        if (nextFont != _fontFamily) {
          _fontFamily = nextFont;
          changed = true;
        }
        final nextAccent = parseHexColor(appCfg['accent_color']?.toString());
        if (nextAccent != null && nextAccent != _accentFallback) {
          _accentFallback = nextAccent;
          changed = true;
        }
      }

      unawaited(_loadSchemeFile(notify: notify));
      if (changed && notify) {
        notifyListeners();
      }
    } catch (_) {}
  }

  Future<void> setTitle(String title) async {
    try {
      await _channel.invokeMethod<void>('setTitle', title);
    } catch (_) {}
  }

  Future<void> setFullscreen(bool fullscreen) async {
    try {
      await _channel.invokeMethod<void>('setFullscreen', fullscreen);
    } catch (_) {}
  }

  Future<void> toggleMaximize() async {
    try {
      await _channel.invokeMethod<void>('toggleMaximize');
    } catch (_) {}
  }

  Future<void> minimize() async {
    try {
      await _channel.invokeMethod<void>('minimize');
    } catch (_) {}
  }

  Future<void> closeWindow() async {
    try {
      await _channel.invokeMethod<void>('close');
    } catch (_) {}
  }

  Future<void> startDrag() async {
    try {
      await _channel.invokeMethod<void>('startDrag');
    } catch (_) {}
  }

  Future<void> setWakelock(bool enabled) async {
    try {
      await _channel.invokeMethod<void>('setWakelock', enabled);
    } catch (_) {}
  }

  Future<String?> pickFile({
    String title = 'Select file',
    List<String>? extensions,
  }) async {
    try {
      return await _channel.invokeMethod<String>('pickFile', {
        'title': title,
        if (extensions != null) 'extensions': extensions,
      });
    } catch (_) {
      return null;
    }
  }

  Future<String?> pickDirectory({String title = 'Select folder'}) async {
    try {
      return await _channel.invokeMethod<String>('pickDirectory', {
        'title': title,
      });
    } catch (_) {
      return null;
    }
  }

  Future<String?> saveFile({
    String title = 'Save file',
    String? fileName,
  }) async {
    try {
      return await _channel.invokeMethod<String>('saveFile', {
        'title': title,
        if (fileName != null) 'fileName': fileName,
      });
    } catch (_) {
      return null;
    }
  }

  Future<void> openLocalFolder(String path) async {
    if (path.isEmpty) return;
    try {
      await Process.start(
        'xdg-open',
        [path],
        mode: ProcessStartMode.detached,
      );
    } catch (_) {}
  }

  static String _unquote(String s) {
    final v = s.trim();
    if (v.length >= 2 &&
        ((v.startsWith('"') && v.endsWith('"')) ||
            (v.startsWith("'") && v.endsWith("'")))) {
      return v.substring(1, v.length - 1);
    }
    return v;
  }

  @override
  void dispose() {
    _schemeWatcher?.cancel();
    super.dispose();
  }
}
