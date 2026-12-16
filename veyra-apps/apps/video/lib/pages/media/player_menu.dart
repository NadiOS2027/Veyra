import 'dart:io';

import 'package:flutter/material.dart';
import 'package:path/path.dart' as p;
import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/models/playitem.dart';
import 'package:veyra_video/backend/utils/l10n_utils.dart';
import 'package:veyra_video/backend/utils/time_utils.dart';
import 'package:veyra_video/backend/veyra_system.dart';
import 'package:veyra_video/widgets/menu/menu_item.dart';

List<Widget> buildPlayerMenu(BuildContext context) {
  return [
    MMenuItem(
      icon: Icons.cut,
      label: '截图'.l10n,
      onPressed: () async {
        if (App().playingTitle == 'Not Playing') return;
        var image = await App().player.screenshot();
        if (image != null) {
          var file = File(
            '${App().settings.screenshotPath}/${getCurrentTimeString()}.png',
          );
          await file.writeAsBytes(image);
        }
      },
    ),
    MMenuItem(
      icon: Icons.cut,
      label: '将当前画面设为封面'.l10n,
      onPressed: () async {
        if (App().playingTitle == 'Not Playing') return;
        var image = await App().player.screenshot();
        if (image != null && App().playingCover != null) {
          var file = File('${App().playingCover}');
          await file.writeAsBytes(image);
          final ImageProvider imageProvider = FileImage(file);
          imageProvider.evict();
        }
        App().updateStatus();
      },
    ),
    const Divider(),
    MMenuItem(
      icon: Icons.file_open_outlined,
      label: '打开文件'.l10n,
      onPressed: () async {
        final link = await VeyraSystem().pickFile(title: '打开文件'.l10n);
        if (link != null) {
          _openLink(link);
        }
      },
    ),
    MMenuItem(
      icon: Icons.folder_open,
      label: '打开文件夹'.l10n,
      onPressed: () async {
        final link = await VeyraSystem().pickDirectory(title: '打开文件夹'.l10n);
        if (link != null) {
          _openLink(link);
        }
      },
    ),
  ];
}

void _openLink(String source) {
  App().openMedia(
    PlayItem(source: source, title: p.basenameWithoutExtension(source)),
  );
}
