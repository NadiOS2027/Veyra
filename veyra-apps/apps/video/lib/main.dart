import 'package:flutter/material.dart';
import 'package:media_kit/media_kit.dart';

import 'package:veyra_video/backend/app.dart';
import 'package:veyra_video/backend/keymap_helper.dart';
import 'package:veyra_video/backend/library_helper.dart';
import 'package:veyra_video/backend/utils/l10n_utils.dart';
import 'package:veyra_video/backend/veyra_system.dart';
import 'package:veyra_video/pages/home.dart';

void main(List<String> arguments) async {
  WidgetsFlutterBinding.ensureInitialized();
  MediaKit.ensureInitialized();

  await VeyraSystem().init();
  await App().init();
  await L10n.init();
  await VeyraSystem().setTitle(VeyraSystem().appTitle);
  KeyMapHelper.init();

  if (arguments.isNotEmpty) {
    final mediaToOpen = LibraryHelper.normalizeLocalPath(arguments[0]);
    if (mediaToOpen != null) {
      App().openMedia(await LibraryHelper.getItemFromFile(mediaToOpen));
      runApp(const HomePage(playerView: true));
      return;
    }
  }
  runApp(const HomePage(playerView: false));
}
