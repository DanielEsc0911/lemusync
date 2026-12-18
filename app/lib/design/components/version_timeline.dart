import 'package:flutter/material.dart';

import '../../l10n/generated/app_localizations.dart';
import '../icons.dart';
import '../tokens/colors.g.dart';
import '../tokens/size.g.dart';
import '../tokens/space.g.dart';
import '../tokens/type.g.dart';
import 'ls_surface.dart';

/// One row of a [VersionTimeline]; every text is preformatted by the caller.
class TimelineVersion {
  const TimelineVersion({
    required this.id,
    required this.device,
    required this.when,
    required this.size,
    this.current = false,
  });

  final String id;
  final String device;

  /// For example "2 min ago".
  final String when;

  /// For example "1.2 MB".
  final String size;

  /// The version this device has now.
  final bool current;
}

/// A save's history, newest first, built lazily. Needs a bounded height (put
/// it in an `Expanded` or a `SizedBox`); inside a scrolling page use
/// [SliverVersionTimeline]. The current version has a marker and no Restore.
class VersionTimeline extends StatelessWidget {
  const VersionTimeline({
    super.key,
    required this.versions,
    required this.onRestore,
  });

  final List<TimelineVersion> versions;
  final ValueChanged<TimelineVersion> onRestore;

  @override
  Widget build(BuildContext context) => CustomScrollView(
    slivers: [SliverVersionTimeline(versions: versions, onRestore: onRestore)],
  );
}

/// The sliver form of [VersionTimeline], for a `CustomScrollView` that holds
/// several timelines or other content. Rows are built lazily.
class SliverVersionTimeline extends StatelessWidget {
  const SliverVersionTimeline({
    super.key,
    required this.versions,
    required this.onRestore,
  });

  final List<TimelineVersion> versions;
  final ValueChanged<TimelineVersion> onRestore;

  @override
  Widget build(BuildContext context) => SliverList.builder(
    itemCount: versions.length,
    itemBuilder: (context, i) => Padding(
      padding: const EdgeInsets.only(bottom: LsSpace.sm),
      child: _Row(version: versions[i], onRestore: onRestore),
    ),
  );
}

class _Row extends StatelessWidget {
  const _Row({required this.version, required this.onRestore});

  final TimelineVersion version;
  final ValueChanged<TimelineVersion> onRestore;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    final l = AppLocalizations.of(context);
    final label = [
      version.device,
      version.when,
      version.size,
      if (version.current) l.timelineCurrent,
    ].join(', ');
    return LsSurface(
      level: LsSurfaceLevel.raised,
      padding: const EdgeInsets.all(LsSpace.md),
      child: Wrap(
        crossAxisAlignment: WrapCrossAlignment.center,
        alignment: WrapAlignment.spaceBetween,
        spacing: LsSpace.md,
        runSpacing: LsSpace.sm,
        children: [
          Semantics(
            container: true,
            label: label,
            child: ExcludeSemantics(
              child: Row(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: LsSpace.sm,
                children: [
                  Icon(
                    version.current ? LsIcons.synced : LsIcons.history,
                    size: LsSize.iconMd,
                    color: version.current ? c.synced : c.onSurfaceMuted,
                  ),
                  Flexible(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          version.device,
                          style: LsType.title.copyWith(color: c.onSurface),
                        ),
                        Text(
                          '${version.when} · ${version.size}',
                          style: LsType.caption.copyWith(
                            color: c.onSurfaceMuted,
                          ),
                        ),
                        if (version.current)
                          Text(
                            l.timelineCurrent,
                            style: LsType.caption.copyWith(color: c.synced),
                          ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
          if (!version.current)
            Semantics(
              label: l.timelineRestoreFor(version.device, version.when),
              button: true,
              excludeSemantics: true,
              child: OutlinedButton(
                onPressed: () => onRestore(version),
                child: Text(l.timelineRestore),
              ),
            ),
        ],
      ),
    );
  }
}
