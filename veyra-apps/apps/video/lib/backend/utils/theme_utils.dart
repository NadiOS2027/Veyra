import 'dart:io';

import 'package:flutter/material.dart';
import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/veyra_system.dart';

MaterialColor getColorTheme() {
  final idx = App().settings.themeCode.clamp(0, Colors.primaries.length - 1);
  return Colors.primaries[idx];
}

ColorScheme resolveColorScheme(Brightness brightness) {
  if (App().settings.useSystemColor) {
    final systemScheme = VeyraSystem().buildColorScheme(brightness);
    if (systemScheme != null) {
      return systemScheme;
    }
  }
  return ColorScheme.fromSeed(
    seedColor: getColorTheme(),
    brightness: brightness,
  );
}

ThemeMode resolveThemeMode() {
  final configured = App().settings.themeMode;
  if (configured == ThemeMode.system) {
    return VeyraSystem().effectiveBrightness == Brightness.dark
        ? ThemeMode.dark
        : ThemeMode.light;
  }
  return configured;
}

ThemeData getThemeData(App value, ColorScheme colorScheme) {
  final customFont = value.settings.font.trim();
  final sysFont = VeyraSystem().fontFamily.trim();
  final resolvedFont = customFont.isNotEmpty
      ? customFont
      : (sysFont.isNotEmpty ? sysFont : null);
  return ThemeData(
    pageTransitionsTheme: const PageTransitionsTheme(
      builders: {
        TargetPlatform.windows: FadeUpwardsPageTransitionsBuilder(),
        TargetPlatform.macOS: FadeUpwardsPageTransitionsBuilder(),
        TargetPlatform.linux: FadeUpwardsPageTransitionsBuilder(),
      },
    ),
    fontFamily: resolvedFont,
    fontFamilyFallback: Platform.isWindows
        ? const ['Microsoft YaHei UI']
        : const ['Noto Sans CJK SC', 'Noto Sans'],
    colorScheme: colorScheme,
    tooltipTheme: TooltipThemeData(
      decoration: BoxDecoration(
        color: colorScheme.secondary,
        borderRadius: BorderRadius.circular(6),
      ),
      textStyle: TextStyle(
        color: colorScheme.onSecondary,
        fontWeight: FontWeight.w500,
        fontSize: 12,
      ),
    ),
    dialogTheme: DialogThemeData(
      backgroundColor: colorScheme.surface,
      surfaceTintColor: Colors.transparent,
      barrierColor: colorScheme.surfaceTint.withValues(alpha: 0.1),
      shadowColor: Colors.black,
    ),
    appBarTheme: AppBarTheme(
      scrolledUnderElevation: 0,
      backgroundColor: colorScheme.surface,
    ),
    navigationRailTheme: NavigationRailThemeData(
      backgroundColor: colorScheme.appBackground,
      indicatorColor: colorScheme.primaryContainer,
    ),
    iconButtonTheme: const IconButtonThemeData(
      style: ButtonStyle(
        iconSize: WidgetStatePropertyAll(22),
      ),
    ),
    menuTheme: MenuThemeData(
      style: MenuStyle(
        backgroundColor: WidgetStatePropertyAll(colorScheme.appBackground),
        shape: WidgetStatePropertyAll(
          RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(10),
          ),
        ),
      ),
    ),
    sliderTheme: SliderThemeData(
      // ignore: deprecated_member_use
      year2023: false,
      trackHeight: 4,
      thumbSize: const WidgetStatePropertyAll(Size(4, 12)),
      overlayShape: SliderComponentShape.noOverlay,
    ),
  );
}

extension ThemeUtils on ColorScheme {
  Color get appBackground => Color.alphaBlend(
        primary.withValues(alpha: 0.04),
        surface,
      );

  Color get actionHoverColor => Color.alphaBlend(
        primary.withValues(alpha: 0.08),
        surface,
      );
}
