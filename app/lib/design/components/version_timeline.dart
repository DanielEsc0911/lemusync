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
    this.limit,
  });

  final List<TimelineVersion> versions;
  final ValueChanged<TimelineVersion> onRestore;

  /// See [SliverVersionTimeline.limit].
  final int? limit;

  @override
  Widget build(BuildContext context) => CustomScrollView(
    slivers: [
      SliverVersionTimeline(
        versions: versions,
        onRestore: onRestore,
        limit: limit,
      ),
    ],
  );
}

/// The sliver form of [VersionTimeline], for a `CustomScrollView` that holds
/// several timelines or other content. Rows are built lazily.
///
/// With a [limit] smaller than the list, only [limit] rows are full; the next
/// version shows as a faded peek (about half a row, no pointer, no semantics).
/// The current version is never hidden: when it is not among the newest
/// [limit], it takes the last full slot.
class SliverVersionTimeline extends StatelessWidget {
  const SliverVersionTimeline({
    super.key,
    required this.versions,
    required this.onRestore,
    this.limit,
  });

  final List<TimelineVersion> versions;
  final ValueChanged<TimelineVersion> onRestore;

  /// Null shows every version.
  final int? limit;

  @override
  Widget build(BuildContext context) {
    final max = limit;
    if (max == null || versions.length <= max) {
      return SliverList.builder(
        itemCount: versions.length,
        itemBuilder: (context, i) =>
            _gap(_Row(version: versions[i], onRestore: onRestore)),
      );
    }
    final full = [...versions.take(max)];
    final head = versions.indexWhere((v) => v.current);
    if (head >= max) full[max - 1] = versions[head];
    final peek = versions.firstWhere((v) => !full.contains(v));
    return SliverList.builder(
      itemCount: full.length + 1,
      itemBuilder: (context, i) => i < full.length
          ? _gap(
              _Row(
                key: i == 0 ? const ValueKey('timeline-row-0') : null,
                version: full[i],
                onRestore: onRestore,
              ),
            )
          : _Peek(version: peek, onRestore: onRestore),
    );
  }
}

Widget _gap(Widget row) => Padding(
  padding: const EdgeInsets.only(bottom: LsSpace.sm),
  child: row,
);

/// A row clipped to half its height and faded into the page surface. A
/// gradient on the foreground, not Opacity or ShaderMask (design-system
/// Performance).
class _Peek extends StatelessWidget {
  const _Peek({required this.version, required this.onRestore});

  final TimelineVersion version;
  final ValueChanged<TimelineVersion> onRestore;

  @override
  Widget build(BuildContext context) {
    final surface = Theme.of(context).extension<LsColors>()!.surface;
    return ExcludeFocus(
      key: const ValueKey('timeline-peek'),
      child: ExcludeSemantics(
        child: IgnorePointer(
          child: Container(
            foregroundDecoration: BoxDecoration(
              gradient: LinearGradient(
                begin: Alignment.topCenter,
                end: Alignment.bottomCenter,
                colors: [
                  surface.withAlpha(0), // brand-literal-ok: transparent fade stop. Same RGB at alpha 0, not
                  // Colors.transparent (black at 0), so the gradient has no grey fringe.
                  surface,
                ],
              ),
            ),
            child: ClipRect(
              child: Align(
                alignment: Alignment.topCenter,
                heightFactor: 0.5,
                child: SizedBox(
                  width: double.infinity,
                  child: _Row(version: version, onRestore: onRestore),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _Row extends StatelessWidget {
  const _Row({super.key, required this.version, required this.onRestore});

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
