import 'dart:io';

import 'package:flutter/material.dart';
import 'package:veyra_video/backend/models/playlist_item.dart';
import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/utils/l10n_utils.dart';
import 'package:veyra_video/backend/veyra_system.dart';
import 'package:veyra_video/widgets/menu/menu_item.dart';

List<Widget> buildCommonPlaylistMenuItems(
  BuildContext context,
  ColorScheme colorScheme,
  PlaylistItem item,
) {
  return [
    MMenuItem(
      icon: Icons.play_circle_outline_rounded,
      label: '播放'.l10n,
      onPressed: () {
        App().openPlaylist(item, false);
      },
    ),
    MMenuItem(
      icon: Icons.shuffle,
      label: '随机播放'.l10n,
      onPressed: () {
        App().openPlaylist(
          item,
          true,
        );
      },
    ),
    MMenuItem(
      icon: Icons.share,
      label: '导出'.l10n,
      onPressed: () async {
        final originalFile = File(
          '${App().dataPath}/playlists/${item.title}.json',
        );
        String? newFilePath = await VeyraSystem().saveFile(
          title: '另存为'.l10n,
          fileName: '${item.title}.json',
        );

        if (newFilePath != null) {
          final newFile = File(newFilePath);

          await originalFile.copy(newFile.path);
          if (!context.mounted) return;
          ScaffoldMessenger.of(context).showSnackBar(
            SnackBar(
              content: Text(
                '${'已经保存到'.l10n}: $newFilePath',
              ),
            ),
          );
        }
      },
    ),
  ];
}
