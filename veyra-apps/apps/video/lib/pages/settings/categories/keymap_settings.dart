import 'package:flutter/material.dart';
import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/utils/l10n_utils.dart';
import 'package:veyra_video/backend/veyra_system.dart';
import 'package:veyra_video/widgets/path_setting_card.dart';
import 'package:veyra_video/widgets/settings_message_box.dart';

class KeymapSettings extends StatefulWidget {
  const KeymapSettings({super.key});

  @override
  State<StatefulWidget> createState() => _KeymapSettingsState();
}

class _KeymapSettingsState extends State<KeymapSettings> {
  @override
  Widget build(BuildContext context) {
    final configDir = App().settings.mpvConfigPath != ''
        ? App().settings.mpvConfigPath
        : App().dataPath;
    return Scaffold(
      body: ListView(
        children: [
          Container(
            padding: const EdgeInsets.all(12),
            child: Text(
              '快捷键'.l10n,
              style: TextStyle(
                fontSize: 20,
                fontWeight: FontWeight.w500,
                color: Theme.of(context).colorScheme.secondary,
              ),
            ),
          ),
          SettingsMessageBox(
            message: '修改 input.conf 文件以自定义快捷键'.l10n,
            trailing: TextButton(
              onPressed: () {
                VeyraSystem().openLocalFolder(configDir);
              },
              child: Text('打开目录'.l10n),
            ),
          ),
          const SizedBox(height: 8),
          PathSettingCard(
            path: '$configDir/input.conf',
            actions: [
              SizedBox(
                width: 40,
                child: IconButton(
                  onPressed: () {
                    VeyraSystem().openLocalFolder(configDir);
                  },
                  icon: Icon(
                    Icons.folder_outlined,
                    color: Theme.of(context).colorScheme.onSecondaryContainer,
                  ),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
