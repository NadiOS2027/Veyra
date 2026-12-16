import 'package:flutter/material.dart';
import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/constants.dart' as constants;
import 'package:veyra_video/backend/utils/l10n_utils.dart';
import 'package:veyra_video/backend/veyra_system.dart';

class AboutPage extends StatefulWidget {
  const AboutPage({super.key});

  @override
  State<StatefulWidget> createState() => _AboutPageState();
}

class _AboutPageState extends State<AboutPage> {
  String libmpvVersion = 'unknown';
  String ffmpegVersion = 'unknown';
  String libassVersion = 'unknown';

  @override
  void initState() {
    super.initState();
    _init();
  }

  void _init() async {
    var libmpvVer = await App().player.getProperty('mpv-version');
    var ffmpegVer = await App().player.getProperty('ffmpeg-version');
    var libassVer = await App().player.getProperty('libass-version');
    if (!mounted) return;
    setState(() {
      libmpvVersion = libmpvVer;
      ffmpegVersion = ffmpegVer;
      libassVersion = libassVer;
    });
  }

  @override
  Widget build(BuildContext context) {
    ColorScheme colorScheme = Theme.of(context).colorScheme;
    return Scaffold(
      body: ListView(
        children: [
          Container(
            padding: const EdgeInsets.all(12),
            child: Text(
              '关于'.l10n,
              style: TextStyle(
                fontSize: 20,
                fontWeight: FontWeight.w500,
                color: Theme.of(context).colorScheme.secondary,
              ),
            ),
          ),
          Card(
            elevation: 0,
            shape: const RoundedRectangleBorder(
              borderRadius: BorderRadius.all(Radius.circular(30)),
            ),
            color: colorScheme.primaryContainer.withValues(alpha: 0.3),
            child: SizedBox(
              height: 180,
              child: Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  Icon(
                    constants.appIcon,
                    size: 72,
                    color: colorScheme.primary,
                  ),
                  const SizedBox(width: 14),
                  Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        VeyraSystem().appTitle,
                        style: TextStyle(
                          fontSize: 34,
                          color: colorScheme.primary,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                      Text(
                        '${constants.version} · ${'本地视频播放器'.l10n}',
                        style: TextStyle(
                          color: colorScheme.primary,
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 16),
          Container(
            padding: const EdgeInsets.all(12),
            child: Text(
              '关于与致谢'.l10n,
              style: TextStyle(
                fontSize: 20,
                fontWeight: FontWeight.w500,
                color: Theme.of(context).colorScheme.secondary,
              ),
            ),
          ),
          ListTile(
            leading: const Icon(Icons.info_outline),
            title: Text('依赖库版本'.l10n),
            trailing: const Icon(Icons.open_in_new),
            onTap: () {
              App().dialog(
                (context) => AlertDialog(
                  content: SelectableText(
                    'libmpv: $libmpvVersion\n'
                    'ffmpeg: $ffmpegVersion\n'
                    'libass: $libassVersion',
                  ),
                ),
              );
            },
          ),
          ListTile(
            leading: const Icon(Icons.code),
            title: Text('基于 Playboy (Apache-2.0) 与 media_kit (MIT) 构建'.l10n),
            subtitle: Text('仅保留本地媒体播放与系统集成功能'.l10n),
          ),
          ListTile(
            leading: const Icon(Icons.note_outlined),
            title: Text('许可证'.l10n),
            trailing: const Icon(Icons.open_in_new),
            onTap: () {
              showLicensePage(
                context: context,
                applicationName: VeyraSystem().appTitle,
                applicationVersion: constants.version,
              );
            },
          ),
        ],
      ),
    );
  }
}
