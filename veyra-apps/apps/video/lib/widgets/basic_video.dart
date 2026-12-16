import 'dart:async';

import 'package:flutter/material.dart';
import 'package:media_kit_video/basic/video_controller.dart';
import 'package:path/path.dart' as p;
import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/models/playitem.dart';
import 'package:veyra_video/backend/utils/l10n_utils.dart';
import 'package:veyra_video/backend/veyra_system.dart';

/// A `media_kit_video` local Video Widget for Veyra Video.
class BasicVideo extends StatefulWidget {
  const BasicVideo({
    super.key,
    required this.controller,
  });

  final BasicVideoController controller;

  @override
  State<BasicVideo> createState() => _BasicVideoState();
}

class _BasicVideoState extends State<BasicVideo> {
  final _subscriptions = <StreamSubscription>[];
  late int? _width = widget.controller.player.state.width;
  late int? _height = widget.controller.player.state.height;
  late bool _visible = (_width ?? 0) > 0 && (_height ?? 0) > 0;

  @override
  void initState() {
    super.initState();
    _subscriptions.addAll(
      [
        widget.controller.player.stream.width.listen(
          (value) {
            _width = value;
            final visible = (_width ?? 0) > 0 && (_height ?? 0) > 0;
            if (_visible != visible) {
              setState(() {
                _visible = visible;
              });
            }
          },
        ),
        widget.controller.player.stream.height.listen(
          (value) {
            _height = value;
            final visible = (_width ?? 0) > 0 && (_height ?? 0) > 0;
            if (_visible != visible) {
              setState(() {
                _visible = visible;
              });
            }
          },
        ),
      ],
    );
  }

  @override
  void dispose() {
    for (final subscription in _subscriptions) {
      subscription.cancel();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constrain) {
        var factor = MediaQuery.of(context).devicePixelRatio;
        App().voHeight = (constrain.maxHeight * factor).toInt();
        App().voWidth = (constrain.maxWidth * factor).toInt();
        return ValueListenableBuilder<int?>(
          valueListenable: widget.controller.id,
          builder: (context, id, _) {
            return ValueListenableBuilder<Rect?>(
              valueListenable: widget.controller.rect,
              builder: (context, rect, _) {
                if (id != null && rect != null && _visible) {
                  return FittedBox(
                    child: SizedBox(
                      width: rect.width,
                      height: rect.height,
                      child: Texture(textureId: id),
                    ),
                  );
                }
                return Center(
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    children: [
                      TextButton.icon(
                        onPressed: () async {
                          final link = await VeyraSystem().pickFile(
                            title: '打开文件'.l10n,
                          );
                          if (link != null) {
                            App().openMedia(
                              PlayItem(
                                source: link,
                                title: p.basenameWithoutExtension(link),
                              ),
                            );
                          }
                        },
                        icon: const Icon(
                          Icons.file_open_outlined,
                          color: Colors.white,
                        ),
                        label: Text(
                          '打开文件'.l10n,
                          style: const TextStyle(color: Colors.white),
                        ),
                      ),
                      TextButton.icon(
                        onPressed: () async {
                          final link = await VeyraSystem().pickDirectory(
                            title: '打开文件夹'.l10n,
                          );
                          if (link != null) {
                            App().openMedia(
                              PlayItem(
                                source: link,
                                title: p.basename(link),
                              ),
                            );
                          }
                        },
                        icon: const Icon(
                          Icons.folder_open,
                          color: Colors.white,
                        ),
                        label: Text(
                          '打开文件夹'.l10n,
                          style: const TextStyle(color: Colors.white),
                        ),
                      ),
                    ],
                  ),
                );
              },
            );
          },
        );
      },
    );
  }
}
