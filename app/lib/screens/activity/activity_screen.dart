import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/call_result.dart';
import '../../bridge/link/activity_model.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/activity_list.dart';
import '../../design/components/empty_state.dart';
import '../../design/components/error_state.dart';
import '../../design/icons.dart';
import '../../design/status.dart';
import '../../design/tokens/space.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../command_line.dart';
import '../connection_gate.dart';
import '../home/home_screen.dart' show Clock;
import '../home/status_mapper.dart' show relative;
import 'activity_controller.dart';

/// Activity: what happened on this device, newest first, with kind filters.
/// Fetched on open, on a filter, on Retry and when `last_sync_ms` changes
/// (no polling; activity spec, Read model).
class ActivityScreen extends StatefulWidget {
  const ActivityScreen({super.key, this.clock = DateTime.now});

  final Clock clock;

  @override
  State<ActivityScreen> createState() => _ActivityScreenState();
}

class _ActivityScreenState extends State<ActivityScreen> {
  ActivityController? _c;
  BigInt? _stamp;
  bool _fetched = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final app = AppScope.of(context);
    final c = _c ??= ActivityController(app.link)
      ..addListener(() => setState(() {}));
    final stamp = app.state.status?.lastSyncMs;
    // Offline there is nothing to ask; the first online build fetches.
    if (!app.state.online) return;
    if (!_fetched || stamp != _stamp) {
      _fetched = true;
      _stamp = stamp;
      c.load();
    }
  }

  @override
  void dispose() {
    _c?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = _c!;
    return ConnectionGate(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _Filters(selected: c.filter, onSelect: c.setFilter),
          Expanded(
            child: _Body(controller: c, clock: widget.clock, l: l),
          ),
        ],
      ),
    );
  }
}

class _Filters extends StatelessWidget {
  const _Filters({required this.selected, required this.onSelect});

  final ActivityKindDto? selected;
  final ValueChanged<ActivityKindDto?> onSelect;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final options = <(ActivityKindDto?, String)>[
      (null, l.activityFilterAll),
      (ActivityKindDto.sync_, l.activityFilterSync),
      (ActivityKindDto.conflict, l.activityFilterConflict),
      (ActivityKindDto.restore, l.activityFilterRestore),
      (ActivityKindDto.error, l.activityFilterError),
    ];
    return Semantics(
      container: true,
      label: l.activityFilterSemantics,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(
          LsSpace.lg,
          LsSpace.lg,
          LsSpace.lg,
          0,
        ),
        child: Wrap(
          spacing: LsSpace.sm,
          runSpacing: LsSpace.sm,
          children: [
            for (final (kind, label) in options)
              ChoiceChip(
                label: Text(label),
                selected: selected == kind,
                onSelected: (_) => onSelect(kind),
              ),
          ],
        ),
      ),
    );
  }
}

class _Body extends StatelessWidget {
  const _Body({required this.controller, required this.clock, required this.l});

  final ActivityController controller;
  final Clock clock;
  final AppLocalizations l;

  @override
  Widget build(BuildContext context) {
    final result = controller.result;
    return switch (result) {
      null => const Center(child: CircularProgressIndicator()),
      CallFailed(:final state) => _Centered([
        ErrorState(
          title: l.activityLoadFailedTitle,
          body: l.homeFailedBody(_code(state)),
        ),
        const CommandLine(command: 'lemusync logs'),
        Center(
          child: FilledButton(
            onPressed: controller.load,
            child: Text(l.actionRetry),
          ),
        ),
      ]),
      CallOk(:final value) when value.isEmpty =>
        controller.filter == null
            ? _Centered([
                EmptyState(
                  title: l.activityEmptyTitle,
                  body: l.activityEmptyBody,
                ),
                const CommandLine(command: 'lemusync activity'),
              ])
            : _Centered([
                EmptyState(
                  title: l.activityEmptyFilteredTitle,
                  body: l.activityEmptyFilteredBody,
                ),
              ]),
      CallOk(:final value) => ActivityList(
        semanticLabel: l.activityListSemantics,
        rows: [for (final e in value) _rowFor(e)],
      ),
    };
  }

  static String _code(dto.ConnectionState s) =>
      s is dto.ConnectionState_Failed ? s.code : 'unavailable';

  ActivityRow _rowFor(ActivityEntryDto e) {
    final subtitle = [?e.game, ?e.player].join(' · ');
    final when = relative(l, clock(), e.tsMs.toInt());
    final (status, icon, title) = switch (e.kind) {
      ActivityKindDto.sync_ => (
        LsStatus.synced,
        LsIcons.synced,
        l.activityKindSync,
      ),
      ActivityKindDto.conflict => (
        LsStatus.attention,
        LsIcons.attention,
        l.activityKindConflict,
      ),
      ActivityKindDto.restore => (
        LsStatus.synced,
        LsIcons.restore,
        l.activityKindRestore,
      ),
      ActivityKindDto.resolve => (
        LsStatus.synced,
        LsIcons.synced,
        l.activityKindResolve,
      ),
      ActivityKindDto.error => (
        LsStatus.error,
        LsIcons.error,
        _errorText(e.code),
      ),
    };
    return ActivityRow(
      status: status,
      icon: icon,
      title: title,
      subtitle: subtitle.isEmpty ? null : subtitle,
      when: when,
    );
  }

  String _errorText(String? code) => switch (code) {
    'backend_offline' => l.activityErrorOffline,
    'backend_auth' => l.activityErrorAuth,
    'backend_quota' => l.activityErrorQuota,
    'backend' => l.activityErrorBackend,
    'sync_timeout' => l.activityErrorTimeout,
    _ => l.activityErrorOther(code ?? 'unknown'),
  };
}

class _Centered extends StatelessWidget {
  const _Centered(this.children);

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Center(
    child: SingleChildScrollView(
      padding: const EdgeInsets.all(LsSpace.lg),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: LsSpace.md,
        children: children,
      ),
    ),
  );
}
