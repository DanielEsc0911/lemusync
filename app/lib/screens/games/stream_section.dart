import 'package:flutter/material.dart';

import '../../app/call_result.dart';
import '../../bridge/link/flow_model.dart';
import '../../design/components/lease_badge.dart';
import '../../design/components/version_timeline.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../home/status_mapper.dart';
import '../setup/setup_widgets.dart';

/// "1.4 MB" from a byte count.
String formatBytes(BigInt bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  var v = bytes.toDouble();
  var u = 0;
  while (v >= 1000 && u < units.length - 1) {
    v /= 1000;
    u++;
  }
  return u == 0 ? '$bytes B' : '${v.toStringAsFixed(1)} ${units[u]}';
}

/// One player's stream on the game detail: its heading with a trailing action
/// slot (Resolve, Play and lease actions live there, Tasks 7 and 8), the lease
/// held elsewhere, and the history as a sliver timeline.
class StreamSection extends StatelessWidget {
  const StreamSection({
    super.key,
    required this.player,
    required this.history,
    required this.lease,
    required this.now,
    required this.onRestore,
    required this.onRetry,
    this.trailing,
    this.cli,
  });

  final String player;

  /// Null while loading.
  final CallResult<HistoryDto>? history;

  /// This stream's lease when another device holds it.
  final LeaseDto? lease;
  final DateTime now;
  final void Function(VersionDto version) onRestore;
  final VoidCallback onRetry;

  /// Trailing actions of this stream; empty until Tasks 7 and 8.
  final Widget? trailing;

  /// The CLI line for a failed load; null where there is no terminal.
  final String? cli;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final h = history;
    final lease = this.lease;
    final head = Padding(
      padding: const EdgeInsets.only(top: LsSpace.lg, bottom: LsSpace.sm),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.sm,
        children: [
          Row(
            children: [
              Expanded(
                child: Semantics(
                  header: true,
                  child: Text(
                    l.detailPlayerHeading(player),
                    style: LsType.title.copyWith(color: c.onSurface),
                  ),
                ),
              ),
              ?trailing,
            ],
          ),
          if (lease != null)
            LeaseBadge(
              device: lease.device,
              age: relative(l, now, lease.renewedMs.toInt()),
              stale: !lease.live,
            ),
        ],
      ),
    );
    return SliverMainAxisGroup(
      slivers: [
        SliverToBoxAdapter(child: head),
        switch (h) {
          null => SliverToBoxAdapter(
            child: Text(
              l.detailLoading,
              style: LsType.body.copyWith(color: c.onSurfaceMuted),
            ),
          ),
          CallFailed(:final state) => SliverToBoxAdapter(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: LsSpace.sm,
              children: [
                SetupError(state: state, cli: cli),
                OutlinedButton(onPressed: onRetry, child: Text(l.actionRetry)),
              ],
            ),
          ),
          CallOk(:final value) when value.versions.isEmpty =>
            SliverToBoxAdapter(
              child: Text(
                l.detailEmpty,
                style: LsType.body.copyWith(color: c.onSurfaceMuted),
              ),
            ),
          CallOk(:final value) => SliverVersionTimeline(
            versions: [
              for (final v in value.versions)
                TimelineVersion(
                  id: v.id,
                  device: v.device,
                  when: relative(l, now, v.createdMs.toInt()),
                  size: formatBytes(v.bytes),
                  current: v.head,
                ),
            ],
            onRestore: (t) =>
                onRestore(value.versions.firstWhere((v) => v.id == t.id)),
          ),
        },
      ],
    );
  }
}
