import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/library_helper.dart';
import 'package:veyra_video/backend/utils/l10n_utils.dart';
import 'package:veyra_video/backend/veyra_system.dart';

void main() {
  test('Nadi OS branding omits Veyra prefix while other distros keep it', () {
    const nadiRelease = 'NAME="Nadi OS"\nID=nadios\nID_LIKE=nixos\n';
    const otherRelease = 'NAME="Arch Linux"\nID=arch\n';

    expect(VeyraSystem.detectNadiOs(nadiRelease), isTrue);
    expect(VeyraSystem.detectNadiOs(otherRelease), isFalse);

    expect(
      VeyraSystem.resolveAppTitle(isNadiOs: true, isChinese: true),
      '视频',
    );
    expect(
      VeyraSystem.resolveAppTitle(isNadiOs: true, isChinese: false),
      'Videos',
    );
    expect(
      VeyraSystem.resolveAppTitle(isNadiOs: false, isChinese: true),
      'Veyra 视频',
    );
    expect(
      VeyraSystem.resolveAppTitle(isNadiOs: false, isChinese: false),
      'Veyra Videos',
    );
  });

  test('Monet scheme.json parsing applies exact dark and light tokens', () {
    const darkJson = '''
    {
      "name": "veyra",
      "mode": "dark",
      "colours": {
        "primary": "#ff6b9d",
        "onPrimary": "#ffffff",
        "primaryContainer": "#6e1b3a",
        "onPrimaryContainer": "#ffd9e3",
        "surface": "#121318",
        "onSurface": "#f2eef2"
      }
    }
    ''';
    final parsedDark = VeyraSystem.parseMonetSchemeJson(darkJson);
    expect(parsedDark, isNotNull);
    expect(parsedDark!.brightness, Brightness.dark);

    final darkCs = VeyraSystem.colorSchemeFromMonet(parsedDark, Brightness.dark);
    expect(darkCs.primary, const Color(0xFFFF6B9D));
    expect(darkCs.surface, const Color(0xFF121318));

    const lightJson = '''
    {
      "name": "veyra",
      "mode": "light",
      "colours": {
        "primary": "#006a60",
        "onPrimary": "#ffffff",
        "surface": "#f5fbf7",
        "onSurface": "#171d1b"
      }
    }
    ''';
    final parsedLight = VeyraSystem.parseMonetSchemeJson(lightJson);
    expect(parsedLight, isNotNull);
    expect(parsedLight!.brightness, Brightness.light);

    final lightCs = VeyraSystem.colorSchemeFromMonet(parsedLight, Brightness.light);
    expect(lightCs.primary, const Color(0xFF006A60));
    expect(lightCs.surface, const Color(0xFFF5FBF7));
  });

  test('L10n resolves system language live and translates UI strings', () async {
    TestWidgetsFlutterBinding.ensureInitialized();
    final enRaw = await File('l10n/en_us.json').readAsString();
    final enMap = (jsonDecode(enRaw) as Map<String, dynamic>)
        .map((k, v) => MapEntry(k, v.toString()));
    L10n.translations['en_us'] = enMap;

    expect(L10n.resolveLanguageCode('system', true), 'zh_hans');
    expect(L10n.resolveLanguageCode('system', false), 'en_us');

    App().settings.language = 'zh_hans';
    expect('播放列表'.l10n, '播放列表');
    expect('跟随系统配色（莫奈）'.l10n, '跟随系统配色（莫奈）');

    App().settings.language = 'en_us';
    expect('返回'.l10n, 'Back');
    expect('播放列表'.l10n, 'Playlists');
    expect('跟随系统配色（莫奈）'.l10n, 'Follow System Colors (Monet)');
    expect('打开文件'.l10n, 'Open File');
    expect('恢复默认设置'.l10n, 'Reset Settings');
  });

  test('LibraryHelper.normalizeLocalPath allows local/file URIs and rejects URLs', () {
    expect(
      LibraryHelper.normalizeLocalPath('/home/nadi/Videos/clip.mp4'),
      '/home/nadi/Videos/clip.mp4',
    );
    expect(
      LibraryHelper.normalizeLocalPath('file:///home/nadi/Videos/My%20Clip.mkv'),
      '/home/nadi/Videos/My Clip.mkv',
    );
    expect(
      LibraryHelper.normalizeLocalPath('https://example.com/stream.m3u8'),
      isNull,
    );
    expect(
      LibraryHelper.normalizeLocalPath('http://127.0.0.1:8080/video.mp4'),
      isNull,
    );
    expect(
      LibraryHelper.normalizeLocalPath('rtsp://camera.local/live'),
      isNull,
    );
  });
}
