import 'package:flutter/material.dart';

import '../icons.dart';
import '../tokens/colors.g.dart';
import '../tokens/shape.g.dart';
import '../tokens/size.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';

/// Where: a device's icon and name. [mark] (for example "This device") is
/// words after the name, so the device the app runs on is never marked by
/// colour alone. The name wraps at large text sizes.
class DeviceChip extends StatelessWidget {
  const DeviceChip({super.key, required this.name, this.mark});

  final String name;
  final String? mark;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final here = mark != null;
    return Row(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.center,
      spacing: LsSpace.sm,
      children: [
        DecoratedBox(
          decoration: BoxDecoration(
            color: here ? c.accent : c.surfaceSunken,
            borderRadius: BorderRadius.circular(LsShape.radiusPill),
          ),
          child: Padding(
            padding: const EdgeInsets.all(LsSpace.sm),
            child: Icon(
              LsIcons.devices,
              size: LsSize.iconMd,
              color: here ? c.onAccent : c.onSurface,
            ),
          ),
        ),
        Flexible(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(name, style: LsType.title.copyWith(color: c.onSurface)),
              if (here)
                Text(
                  mark!,
                  style: LsType.caption.copyWith(color: c.onSurfaceMuted),
                ),
            ],
          ),
        ),
      ],
    );
  }
}
