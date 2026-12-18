import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/app_state.dart';
import '../../app/folder_picker.dart';
import '../../app/folders.dart' show androidEmulatorId;
import '../../design/components/empty_state.dart';
import '../../design/components/ls_banner.dart';
import '../../design/components/status_hero.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../command_line.dart';
import '../connection_gate.dart';
import '../flows/play_result_banner.dart';
import '../flows/resolve.dart';
import '../setup/setup_flow.dart';
import 'apply_banner.dart';
import 'recent_games.dart';
import 'status_mapper.dart';

/// The current time; a parameter so tests are exact.
typedef Clock = DateTime Function();

/// Home: the live status hero, what needs attention, and recent games.
/// Read-only except Sync now.
class HomeScreen extends StatefulWidget {
  const HomeScreen({super.key, this.clock = DateTime.now});

  final Clock clock;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  bool _syncPending = false;
  FolderPicker? _picker;
  Future<bool>? _hasDolphin;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final picker = AppScope.pickerOf(context);
    if (_picker == picker) return;
    _picker = picker;
    _checkDolphinGrant();
  }

  void _checkDolphinGrant() {
    final picker = _picker;
    _hasDolphin = picker?.needsApply == true
        ? picker!.hasEmulatorFolder(androidEmulatorId)
        : null;
  }

  /// Review: with no list yet (a failed or pending fetch) fetch it first,
  /// then open the flow; a failure stays on screen with Retry.
  Future<void> _review() async {
    final app = AppScope.of(context);
    if (app.state.conflicts.isEmpty) await app.refreshConflicts();
    if (!mounted) return;
    await openResolve(context, clock: widget.clock);
  }

  Future<void> _openSetup({bool resumeDolphin = false}) async {
    await SetupFlow.open(context, resumeDolphin: resumeDolphin);
    if (mounted) setState(_checkDolphinGrant);
  }

  Future<void> _syncNow() async {
    if (_syncPending) return;
    setState(() => _syncPending = true);
    try {
      await AppScope.of(context).syncNow();
    } finally {
      if (mounted) setState(() => _syncPending = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final controller = AppScope.of(context);
    final state = controller.state;
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final now = widget.clock();
    final status = state.status;

    return ConnectionGate(
      child: Align(
        alignment: Alignment.topCenter,
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: LsSize.breakpointMedium),
          child: CustomScrollView(
            slivers: [
              SliverPadding(
                padding: const EdgeInsets.all(LsSpace.lg),
                sliver: SliverMainAxisGroup(
                  slivers: [
                    SliverList.list(
                      children: [
                        if (state.notSetUp)
                          ..._notSetUp(l)
                        else if (status != null)
                          ..._live(state, l, c, now),
                      ],
                    ),
                    if (state.notSetUp)
                      const SliverToBoxAdapter(child: SizedBox.shrink())
                    else if (state.recent.isEmpty)
                      const SliverToBoxAdapter(child: RecentGamesEmpty())
                    else
                      RecentGamesSliver(recent: state.recent, now: now),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  List<Widget> _notSetUp(AppLocalizations l) {
    // Mobile has no terminal: the CLI lines show only where there is one.
    final cli = AppScope.pickerOf(context)?.needsApply != true;
    return [
      EmptyState(title: l.homeNotSetUpTitle, body: l.homeNotSetUpBody),
      _SetupButton(label: l.homeSetUpButton, onPressed: _openSetup),
      if (cli) ...[
        _Lead(l.setupCliLead),
        const _Commands(['lemusync init', 'lemusync join']),
      ],
    ];
  }

  List<Widget> _live(
    AppState state,
    AppLocalizations l,
    LsColors c,
    DateTime now,
  ) {
    final status = state.status!;
    final folders = AppScope.foldersOf(context);
    final lsStatus = heroFor(state, l).status;
    final canSync = state.online && lsStatus != LsStatus.error;
    final lastSync = status.lastSyncMs;
    final session = state.session;
    // Attention shows each fact as its own banner below, so the hero does not
    // repeat them.
    HeroModel heroNow() => heroFor(
      state,
      l,
      pendingForEmulator: folders?.enabled == true ? folders!.pending : 0,
    );

    return [
      const PlayResultBanner(),
      if (state.players.isEmpty && state.loaded) ...[
        _Lead(l.homeFinishSetUpBody),
        _SetupButton(label: l.homeFinishSetUpButton, onPressed: _openSetup),
        const SizedBox(height: LsSpace.md),
      ] else if (state.online &&
          state.players.isNotEmpty &&
          _hasDolphin != null)
        FutureBuilder<bool>(
          future: _hasDolphin,
          builder: (context, grant) =>
              grant.connectionState == ConnectionState.done
              ? _SetupButton(
                  label: grant.data == false
                      ? l.homeFinishSetUpButton
                      : l.homeDolphinSetupButton,
                  onPressed: () => _openSetup(resumeDolphin: true),
                )
              : const SizedBox.shrink(),
        ),
      RepaintBoundary(
        child: ListenableBuilder(
          listenable: folders ?? _noChange,
          builder: (context, _) {
            final hero = heroNow();
            return StatusHero(
              status: lsStatus,
              detail: lsStatus == LsStatus.attention ? null : hero.detail,
              uploads: hero.uploads,
              downloads: hero.downloads,
              onSync: canSync ? _syncNow : null,
              syncPending: _syncPending,
            );
          },
        ),
      ),
      if (lsStatus == LsStatus.synced && lastSync != null)
        _Caption(l.homeLastSync(relative(l, now, lastSync.toInt()))),
      if (session != null && !state.playing)
        _Caption(
          l.homePlaying(gameTitle(session.name, session.game), session.player),
        ),
      if (lsStatus == LsStatus.error) ...[
        const SizedBox(height: LsSpace.md),
        _Lead(l.homeErrorCli),
        const _Commands(['lemusync doctor']),
      ],
      if (status.conflicts > 0) ...[
        const SizedBox(height: LsSpace.md),
        LsBanner(
          tone: LsStatus.attention,
          message: l.homeConflicts(status.conflicts),
          actionLabel: state.conflicts.isEmpty && state.conflictsError != null
              ? l.actionRetry
              : l.homeConflictsReview,
          detail: state.conflicts.isEmpty && state.conflictsError != null
              ? Text(
                  setupErrorText(l, state.conflictsError!),
                  style: LsType.caption.copyWith(
                    color: Theme.of(context)
                        .extension<LsColors>()!
                        .onSurfaceMuted,
                  ),
                )
              : null,
          onAction: _review,
        ),
        if (AppScope.pickerOf(context)?.needsApply != true) ...[
          _Lead(l.homeConflictsCli),
          const _Commands(['lemusync conflicts']),
        ],
      ],
      if (status.foreignLeases > 0) ...[
        const SizedBox(height: LsSpace.md),
        LsBanner(
          tone: LsStatus.attention,
          message: l.homeLeases(status.foreignLeases),
        ),
        _Lead(l.homeLeasesCli),
        const _Commands(['lemusync lease status']),
      ],
      const ApplyBanner(),
    ];
  }
}

class _SetupButton extends StatelessWidget {
  const _SetupButton({required this.label, required this.onPressed});

  final String label;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: LsSpace.sm),
    child: Align(
      alignment: Alignment.centerLeft,
      child: FilledButton(onPressed: onPressed, child: Text(label)),
    ),
  );
}

class _Caption extends StatelessWidget {
  const _Caption(this.text);

  final String text;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    return Padding(
      padding: const EdgeInsets.only(top: LsSpace.sm),
      child: Text(
        text,
        style: LsType.caption.copyWith(color: c.onSurfaceMuted),
      ),
    );
  }
}

class _Lead extends StatelessWidget {
  const _Lead(this.text);

  final String text;

  @override
  Widget build(BuildContext context) {
    final c = Theme.of(context).extension<LsColors>()!;
    return Padding(
      padding: const EdgeInsets.only(top: LsSpace.sm, bottom: LsSpace.xs),
      child: Text(text, style: LsType.body.copyWith(color: c.onSurfaceMuted)),
    );
  }
}

class _Commands extends StatelessWidget {
  const _Commands(this.commands);

  final List<String> commands;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: LsSpace.xs,
    children: [for (final c in commands) CommandLine(command: c)],
  );
}

/// A listenable that never fires, for when there is no folders controller.
final _noChange = ValueNotifier<int>(0);
