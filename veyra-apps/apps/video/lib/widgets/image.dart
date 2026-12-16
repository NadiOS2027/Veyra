import 'dart:io';

import 'package:flutter/material.dart';

class MImageProvider {
  const MImageProvider({required this.url});
  final String url;

  ImageProvider getImage() {
    return FileImage(File(url));
  }
}

class MImage extends StatelessWidget {
  const MImage({super.key, required this.url});
  final String url;

  @override
  Widget build(BuildContext context) {
    return Image.file(
      File(url),
      width: double.maxFinite,
      fit: BoxFit.cover,
    );
  }
}
