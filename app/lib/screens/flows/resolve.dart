import 'dart:async';

import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/call_result.dart';
import '../../app/daemon_link.dart';
import '../../app/format.dart';
import '../../bridge/link/flow_model.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/confirm_dialog.dart';
import '../../design/components/conflict_compare.dart';
import '../../design/components/ls_banner.dart';
import '../../design/components/progress_ring.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../home/home_screen.dart' show Clock;
import '../home/status_mapper.dart';

/// Runs one resolve of a conflicted stream and holds what the screen shows:
/// busy, the result of the last run. Calls only `DaemonLink.resolve`; the
/// daemon keeps the other heads in history (sync-model, Conflicts).
class ResolveController extends ChangeNotifier {
  ResolveController(this._link);

  final DaemonLink _link;
  bool _busy = false;
  bool _disposed = false;
  CallResult<MovedDto>? _result;

  bool get busy => _busy;
  CallResult<MovedDto>? get result => _result;

  dto.ConnectionState? get error => switch (_result) {
    CallFailed(:final state) => state,
    _ => null,
  };

  bool get done => _result is CallOk<MovedDto>;

  /// Keeps head [keep] (a `HeadDto.version`) of [c]'s stream. Ignored while
  /// busy or once done. True when it worked.
  Future<bool> resolve(ConflictDto c, String keep) async {
    if (_busy || done) return false;
    _busy = true;
    _result = null;
    notifyListeners();
    final r = await _link.resolve(
      player: c.player,
      emulator: c.emulator,
      game: c.game,
      keep: keep,
    );
    _busy = false;
    _result = r;
    if (!_disposed) notifyListeners();
    return r is CallOk<MovedDto>;
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}

bool _same(ConflictDto a, ConflictDto b) =>
    a.player == b.player &&
    a.emulator.toLowerCase() == b.emulator.toLowerCase() &&
    a.game.toLowerCase() == b.game.toLowerCase();

/// Opens the resolve flow: the compare screen for one conflict, a list first
/// for several (navigation spec, Resolve conflict).
Future<void> openResolve(BuildContext context, {Clock clock = DateTime.now}) {
  final all = AppScope.of(context).state.conflicts;
  if (all.isEmpty) return Future.value();
  return Navigator.of(context).push<void>(
    MaterialPageRoute(
      builder: (_) => all.length == 1
          ? ResolvePage(conflict: all.first, clock: clock)
          : ConflictListPage(clock: clock),
    ),
  );
}

/// Opens the compare screen for one stream.
Future<void> openResolveFor(
  BuildContext context,
  ConflictDto conflict, {
  Clock clock = DateTime.now,
}) => Navigator.of(context).push<void>(
  MaterialPageRoute(
    builder: (_) => ResolvePage(conflict: conflict, clock: clock),
  ),
);

/// The conflicts, one row each; a tap opens its compare screen.
class ConflictListPage extends StatelessWidget {
  const ConflictListPage({super.key, this.clock = DateTime.now});

  final Clock clock;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final list = AppScope.of(context).state.conflicts;
    return Scaffold(
      appBar: AppBar(title: Text(l.resolveListTitle)),
      body: SafeArea(
        child: Align(
          alignment: Alignment.topCenter,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              maxWidth: LsSize.breakpointMedium,
            ),
            child: list.isEmpty
                ? Padding(
                    padding: const EdgeInsets.all(LsSpace.lg),
                    child: Text(
                      l.resolveNone,
                      style: LsType.body.copyWith(color: c.onSurfaceMuted),
                    ),
                  )
                : ListView(
                    padding: const EdgeInsets.all(LsSpace.lg),
                    children: [
                      for (final k in list)
                        ListTile(
                          key: ValueKey(
                            'conflict-${k.emulator}-${k.game}-'
                            '${k.player}',
                          ),
                          title: Text(gameTitle(k.name, k.game)),
                          subtitle: Text(
                            '${k.emulator} · ${l.detailPlayerHeading(k.player)}',
                          ),
                          trailing: const Icon(Icons.chevron_right),
                          onTap: () => openResolveFor(context, k, clock: clock),
                        ),
                    ],
                  ),
          ),
        ),
      ),
    );
  }
}

/// Compare the heads of one conflicted stream, choose, confirm, resolve.
class ResolvePage extends StatefulWidget {
  const ResolvePage({
    super.key,
    required this.conflict,
    this.clock = DateTime.now,
  });

  final ConflictDto conflict;
  final Clock clock;

  @override
  State<ResolvePage> createState() => _ResolvePageState();
}

class _ResolvePageState extends State<ResolvePage> {
  ResolveController? _ctl;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _ctl ??= ResolveController(AppScope.of(context).link)
      ..addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _ctl?.dispose();
    super.dispose();
  }

  /// The freshest copy of this conflict, else the one the page opened with.
  ConflictDto _current() {
    for (final k in AppScope.of(context).state.conflicts) {
      if (_same(k, widget.conflict)) return k;
    }
    return widget.conflict;
  }

  Future<void> _choose(ConflictDto k, CompareHead h) async {
    final l = AppLocalizations.of(context);
    final yes = await ConfirmDialog.show(
      context,
      title: l.resolveConfirmTitle,
      body: l.resolveConfirmBody(h.device, h.when),
      confirmLabel: l.resolveConfirmKeep,
    );
    if (!yes || !mounted) return;
    final app = AppScope.of(context);
    final folders = AppScope.foldersOf(context);
    final ok = await _ctl!.resolve(k, h.id);
    if (!ok) return;
    // D63: on Android the save waits in the mirror until Apply.
    unawaited(folders?.refresh());
    unawaited(app.refreshConflicts());
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final ctl = _ctl!;
    final k = _current();
    final now = widget.clock();
    final android = AppScope.pickerOf(context)?.needsApply == true;
    final error = ctl.error;
    final name = gameTitle(k.name, k.game);
    final heads = [
      for (final h in k.heads)
        CompareHead(
          id: h.version,
          device: h.device,
          when: relative(l, now, h.createdMs.toInt()),
          size: formatBytes(h.bytes),
          files: h.files,
        ),
    ];
    return Scaffold(
      appBar: AppBar(title: Text(l.resolveTitle)),
      body: SafeArea(
        child: Align(
          alignment: Alignment.topCenter,
          child: ConstrainedBox(
            constraints: const BoxConstraints(
              maxWidth: LsSize.breakpointExpanded,
            ),
            child: ListView(
              padding: const EdgeInsets.all(LsSpace.lg),
              children: [
                Semantics(
                  header: true,
                  child: Text(
                    name,
                    style: LsType.headline.copyWith(color: c.onSurface),
                  ),
                ),
                Padding(
                  padding: const EdgeInsets.only(
                    top: LsSpace.xs,
                    bottom: LsSpace.md,
                  ),
                  child: Text(
                    l.resolveIntro(k.player, name),
                    style: LsType.body.copyWith(color: c.onSurfaceMuted),
                  ),
                ),
                if (ctl.busy)
                  Row(
                    spacing: LsSpace.sm,
                    children: [
                      const ProgressRing(),
                      Text(
                        l.resolveBusy,
                        style: LsType.body.copyWith(color: c.onSurface),
                      ),
                    ],
                  )
                else if (ctl.done) ...[
                  LsBanner(
                    tone: LsStatus.synced,
                    message: android ? l.flowAfterApply : l.resolveDone,
                    actionLabel: l.flowDone,
                    onAction: () => Navigator.of(context).maybePop(),
                  ),
                ] else ...[
                  if (error != null)
                    Padding(
                      padding: const EdgeInsets.only(bottom: LsSpace.md),
                      child: SetupError(
                        state: error,
                        cli: android ? null : 'lemusync conflicts',
                      ),
                    ),
                  ConflictCompare(heads: heads, onChoose: (h) => _choose(k, h)),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
