import 'package:flutter/material.dart';

import '../icons.dart';
import '../tokens/colors.g.dart';

/// Profile ids that ship an icon in `assets/emulators/<id>.png`.
const _bundled = {'dolphin', 'cemu'};

/// The emulator's icon, or the gamepad when the profile has none. It is
/// decoration: the emulator name is always in the text beside it.
class EmulatorMark extends StatelessWidget {
  const EmulatorMark({super.key, required this.emulator, required this.size});

  /// The profile id, for example `cemu`.
  final String emulator;
  final double size;

  @override
  Widget build(BuildContext context) {
    final id = emulator.toLowerCase();
    if (!_bundled.contains(id)) {
      final c = Theme.of(context).extension<LsColors>();
      return ExcludeSemantics(
        child: Icon(LsIcons.gamepad, size: size, color: c?.onSurfaceMuted),
      );
    }
    final px = (size * MediaQuery.devicePixelRatioOf(context)).ceil();
    return ExcludeSemantics(
      child: Image.asset(
        'assets/emulators/$id.png',
        width: size,
        height: size,
        cacheWidth: px,
        filterQuality: FilterQuality.medium,
      ),
    );
  }
}
