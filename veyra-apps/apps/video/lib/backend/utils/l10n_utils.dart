import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/veyra_system.dart';

extension L10n on String {
  static String resolveLanguageCode(String setting, bool systemIsChinese) {
    if (setting == 'system' || setting.isEmpty) {
      return systemIsChinese ? 'zh_hans' : 'en_us';
    }
    return setting;
  }

  String _translate() {
    final lang = resolveLanguageCode(
      App().settings.language,
      VeyraSystem().isChinese,
    );
    return (translations[lang]?[this]) ?? this;
  }

  String get l10n => _translate();

  static final Map<String, Map<String, String>> translations = {};

  static Future<void> init() async {
    var languages = jsonDecode(
      await rootBundle.loadString('l10n/manifest.json'),
    );

    for (var lang in languages) {
      var data = await rootBundle.loadString("l10n/$lang.json");
      Map<String, dynamic> translationData = jsonDecode(data);
      translations[lang] = translationData.map(
        (k, v) => MapEntry(k, v.toString()),
      );
    }
  }
}

extension ListTranslation on List<String> {
  List<String> _translate() {
    return List.generate(length, (index) => this[index].l10n);
  }

  List<String> get l10n => _translate();
}
