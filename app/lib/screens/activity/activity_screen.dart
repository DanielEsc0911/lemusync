import 'dart:async';
import 'dart:math';

import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/call_result.dart';
import '../../bridge/link/activity_model.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/activity_list.dart';
import '../../design/components/empty_state.dart';
import '../../design/components/error_state.dart';
import '../../design/components/progress_ring.dart';
import '../../design/icons.dart';
import '../../design/status.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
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
  bool _wasOnline = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final app = AppScope.of(context);
    final c = _c ??= ActivityController(app.link);
    final online = app.state.online;
    final stamp = app.state.status?.lastSyncMs;
    final cameBack = online && !_wasOnline;
    _wasOnline = online;
    // Offline there is nothing to ask; the first online build fetches, and
    // so does every return from offline (the answer may be stale or failed).
    if (!online) return;
    if (!_fetched || cameBack || stamp != _stamp) {
      _fetched = true;
      _stamp = stamp;
      // Not inside the build phase: the load notifies its listeners.
      scheduleMicrotask(c.load);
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
      child: ListenableBuilder(
        listenable: c,
        builder: (context, _) => Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            _Capped(
              child: _Filters(selected: c.filter, onSelect: c.setFilter),
            ),
            _Capped(
              child: SizedBox(
                height: _barHeight,
                // Reduced motion: no moving bar; the dimmed list says it.
                child:
                    c.loading &&
                        c.result != null &&
                        !MediaQuery.disableAnimationsOf(context)
                    ? const LinearProgressIndicator()
                    : null,
              ),
            ),
            if (c.refreshFailure != null && !c.loading)
              _Capped(
                child: _RefreshHint(
                  text: l.activityRefreshFailed,
                  retry: l.actionRetry,
                  onRetry: c.load,
                ),
              ),
            Expanded(
              child: _Body(controller: c, clock: widget.clock, l: l),
            ),
          ],
        ),
      ),
    );
  }
}

const double _barHeight = 3;

/// Content width like Home: capped at the medium breakpoint and centred.
class _Capped extends StatelessWidget {
  const _Capped({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Align(
    alignment: Alignment.topCenter,
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: LsSize.breakpointMedium),
      child: SizedBox(width: double.infinity, child: child),
    ),
  );
}

class _RefreshHint extends StatelessWidget {
  const _RefreshHint({
    required this.text,
    required this.retry,
    required this.onRetry,
  });

  final String text;
  final String retry;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: LsSpace.lg),
    child: Row(
      children: [
        Expanded(child: Text(text, style: LsType.caption)),
        TextButton(onPressed: onRetry, child: Text(retry)),
      ],
    ),
  );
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
      null => const Center(child: ProgressRing()),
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
      CallOk(:final value) => Opacity(
        // The old list stays while the answer is on its way.
        opacity: controller.loading ? 0.5 : 1,
        child: LayoutBuilder(
          builder: (context, box) {
            final gutter =
                max(0.0, (box.maxWidth - LsSize.breakpointMedium) / 2) +
                LsSpace.lg;
            return ActivityList(
              semanticLabel: l.activityListSemantics,
              // Cap inside the scroll view so the scrollbar stays at the edge.
              padding: EdgeInsets.fromLTRB(
                gutter,
                LsSpace.lg,
                gutter,
                LsSpace.lg,
              ),
              rows: [for (final e in value) _rowFor(e)],
            );
          },
        ),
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
    'secrets_unavailable' => l.activityErrorSecrets,
    'emulator_running' => l.activityErrorEmulatorRunning,
    _ => l.activityErrorOther(code ?? 'unknown'),
  };
}

class _Centered extends StatelessWidget {
  const _Centered(this.children);

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final minHeight = box.maxHeight - 2 * LsSpace.lg;
      return SingleChildScrollView(
        padding: const EdgeInsets.all(LsSpace.lg),
        child: ConstrainedBox(
          constraints: BoxConstraints(minHeight: minHeight),
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(
                maxWidth: LsSize.breakpointMedium,
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: LsSpace.md,
                children: children,
              ),
            ),
          ),
        ),
      );
    },
  );
}
