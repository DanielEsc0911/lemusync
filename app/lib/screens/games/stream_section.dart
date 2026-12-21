import 'package:flutter/material.dart';

import '../../app/call_result.dart';
import '../../app/format.dart';
import '../../bridge/link/flow_model.dart';
import '../../design/components/lease_badge.dart';
import '../../design/components/version_timeline.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../home/status_mapper.dart';

/// One player's stream on the game detail: its heading with a trailing action
/// slot (Resolve, Play and lease actions live there, Tasks 7 and 8), the lease
/// held elsewhere, and the history as a sliver timeline.
class StreamSection extends StatefulWidget {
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
  State<StreamSection> createState() => _StreamSectionState();
}

/// How many versions are full rows while collapsed.
const _shortHistory = 2;

class _StreamSectionState extends State<StreamSection> {
  bool _expanded = false;

  @override
  void didUpdateWidget(StreamSection old) {
    super.didUpdateWidget(old);
    final h = widget.history;
    if (_expanded &&
        h is CallOk<HistoryDto> &&
        h.value.versions.length <= _shortHistory) {
      _expanded = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final w = widget;
    final player = w.player;
    final history = w.history;
    final now = w.now;
    final cli = w.cli;
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final h = history;
    final lease = w.lease;
    final head = Padding(
      padding: const EdgeInsets.only(top: LsSpace.lg, bottom: LsSpace.sm),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: LsSpace.sm,
        children: [
          // A Wrap, not a Row: the trailing actions are a Wrap too and would
          // get an unbounded width in a Row (overflow at 200 % text, 320 px).
          LayoutBuilder(
            builder: (context, box) => SizedBox(
              width: box.maxWidth,
              child: Wrap(
                alignment: WrapAlignment.spaceBetween,
                crossAxisAlignment: WrapCrossAlignment.center,
                runSpacing: LsSpace.sm,
                children: [
                  ConstrainedBox(
                    constraints: BoxConstraints(maxWidth: box.maxWidth),
                    child: Semantics(
                      header: true,
                      child: Text(
                        l.detailPlayerHeading(player),
                        style: LsType.title.copyWith(color: c.onSurface),
                      ),
                    ),
                  ),
                  if (w.trailing != null)
                    ConstrainedBox(
                      constraints: BoxConstraints(maxWidth: box.maxWidth),
                      child: w.trailing,
                    ),
                ],
              ),
            ),
          ),
          if (lease != null)
            LeaseBadge(
              device: lease.device,
              age: relative(l, now, lease.renewedMs.toInt()),
              stale: !lease.live,
              ours: lease.ours,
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
                OutlinedButton(
                  onPressed: w.onRetry,
                  child: Text(l.actionRetry),
                ),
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
          CallOk(:final value) => SliverMainAxisGroup(
            slivers: [
              SliverVersionTimeline(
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
                limit: _expanded ? null : _shortHistory,
                onRestore: (t) {
                  final v = value.versions.where((v) => v.id == t.id);
                  if (v.isNotEmpty) w.onRestore(v.first);
                },
              ),
              if (value.versions.length > _shortHistory)
                SliverToBoxAdapter(
                  child: Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(
                        minHeight: LsSize.target,
                      ),
                      child: TextButton(
                        onPressed: () => setState(() => _expanded = !_expanded),
                        child: Text(
                          _expanded
                              ? l.historyShowLess
                              : l.historyShowMore(
                                  value.versions.length - _shortHistory,
                                ),
                        ),
                      ),
                    ),
                  ),
                ),
            ],
          ),
        },
      ],
    );
  }
}
