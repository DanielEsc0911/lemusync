import 'package:flutter/material.dart';

import '../../l10n/generated/app_localizations.dart';
import '../icons.dart';
import '../tokens/colors.g.dart';
import '../tokens/size.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';

/// Who holds a game's lease: "In use on {device} · {age}". A stale lease (one
/// that stopped renewing) changes icon and says so in words, never by colour
/// alone.
class LeaseBadge extends StatelessWidget {
  const LeaseBadge({
    super.key,
    required this.device,
    required this.age,
    required this.stale,
    this.ours = false,
  });

  final String device;

  /// Preformatted time since the last renewal, for example "2 min".
  final String age;
  final bool stale;

  /// This device's own stale lease: says it is not renewed from here.
  final bool ours;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final l = AppLocalizations.of(context);
    final text = ours
        ? l.leaseOursStale(age)
        : stale
        ? l.leaseStale(device, age)
        : l.leaseInUse(device, age);
    return Semantics(
      container: true,
      label: text,
      child: ExcludeSemantics(
        child: Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: LsSpace.xs,
          children: [
            Icon(
              stale ? LsIcons.stale : LsIcons.lock,
              size: LsSize.iconSm,
              color: stale ? c.onSurfaceMuted : c.attention,
            ),
            Flexible(
              child: Text(
                text,
                style: LsType.caption.copyWith(color: c.onSurfaceMuted),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
