import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../app/call_result.dart';
import '../../bridge/link/flow_model.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/confirm_dialog.dart';
import '../../design/components/emulator_mark.dart';
import '../../design/components/game_hero.dart';
import '../../design/components/ls_banner.dart';
import '../../design/components/progress_ring.dart';
import '../../design/icons.dart';
import '../../design/status.dart';
import '../../design/tokens/colors.g.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../design/tokens/type.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../call_error.dart';
import '../flows/play_sheet.dart';
import '../flows/resolve.dart';
import '../flows/restore.dart';
import '../home/home_screen.dart' show Clock;
import '../home/status_mapper.dart';
import 'art_picker.dart';
import 'game_manage.dart';
import 'stream_section.dart';

/// Builds the trailing actions of one player's stream (Resolve, Play and lease
/// actions, Tasks 7 and 8).
typedef StreamActionsBuilder = Widget? Function(
  BuildContext context,
  String player,
);

/// A pushed full-screen game detail (below 1200 dp): the same [GameDetail]
/// under an app bar with Back.
class GameDetailPage extends StatelessWidget {
  const GameDetailPage({
    super.key,
    required this.emulator,
    required this.gameKey,
    this.clock = DateTime.now,
  });

  final String emulator;
  final String gameKey;
  final Clock clock;

  @override
  Widget build(BuildContext context) {
    final game = _find(AppScope.of(context).state.games, emulator, gameKey);
    return Scaffold(
      appBar: AppBar(title: Text(gameTitle(game?.name, gameKey))),
      body: SafeArea(
        child: GameDetail(
          emulator: emulator,
          gameKey: gameKey,
          clock: clock,
          showTitle: false,
        ),
      ),
    );
  }
}

dto.GameEntry? _find(List<dto.GameEntry> games, String emulator, String key) {
  for (final g in games) {
    if (g.emulator == emulator && g.key == key) return g;
  }
  return null;
}

/// One game: a section per player stream (lease, history, Restore). Loads
/// history and leases on open and when `last_sync_ms` changes (no polling).
/// [onClose] shows a Close button (the side pane); [streamActions] fills the
/// trailing slot of each stream.
class GameDetail extends StatefulWidget {
  const GameDetail({
    super.key,
    required this.emulator,
    required this.gameKey,
    this.clock = DateTime.now,
    this.onClose,
    this.showTitle = true,
    this.streamActions,
    this.artChooser,
    this.onRename,
    this.onAliases,
    this.onInfo,
  });

  final String emulator;
  final String gameKey;
  final Clock clock;

  /// Replaces the system file chooser of the image picker (tests).
  final ArtFileChooser? artChooser;

  /// Menu actions; null uses the game_manage dialogs (tests inject their own).
  final void Function(dto.GameEntry game)? onRename;
  final void Function(dto.GameEntry game)? onAliases;
  final void Function(dto.GameEntry game)? onInfo;
  final VoidCallback? onClose;
  final bool showTitle;
  final StreamActionsBuilder? streamActions;

  @override
  State<GameDetail> createState() => _GameDetailState();
}

class _GameDetailState extends State<GameDetail> {
  RestoreController? _restore;
  final Map<String, CallResult<HistoryDto>?> _history = {};
  CallResult<List<LeaseDto>>? _leases;
  BigInt? _stamp;
  bool _first = true;
  int _generation = 0;

  /// An art file that failed to load: the page then has no banner.
  String? _failedArt;
  List<String> _loadedPlayers = const [];

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final c = AppScope.of(context);
    _restore ??= RestoreController(
      c.link,
      emulator: widget.emulator,
      game: widget.gameKey,
    )..addListener(() => setState(() {}));
    final stamp = c.state.status?.lastSyncMs;
    final players = _players();
    if (_first || stamp != _stamp || !listEquals(players, _loadedPlayers)) {
      _first = false;
      _stamp = stamp;
      _loadedPlayers = players;
      _load();
    }
  }

  @override
  void dispose() {
    _restore?.dispose();
    super.dispose();
  }

  List<String> _players() {
    final g = _find(
      AppScope.of(context).state.games,
      widget.emulator,
      widget.gameKey,
    );
    return [
      for (final s in g?.streams ?? const <dto.PlayerStreamDto>[]) s.player,
    ];
  }

  Future<void> _load() async {
    final link = AppScope.of(context).link;
    final gen = ++_generation;
    final players = _players();
    final leases = link.leases();
    await Future.wait([
      for (final p in players)
        link
            .history(player: p, emulator: widget.emulator, game: widget.gameKey)
            .then((r) {
              if (mounted && gen == _generation) {
                setState(() => _history[p] = r);
              }
            }),
      leases.then((r) {
        if (mounted && gen == _generation) setState(() => _leases = r);
      }),
    ]);
  }

  LeaseDto? _leaseOf(String player) {
    final r = _leases;
    if (r is! CallOk<List<LeaseDto>>) return null;
    for (final l in r.value) {
      // Held elsewhere, or ours and no longer renewed (Release).
      if ((!l.ours || !l.live) &&
          l.player == player &&
          l.emulator == widget.emulator &&
          l.game == widget.gameKey) {
        return l;
      }
    }
    return null;
  }

  Future<void> _onRestore(String player, VersionDto v) async {
    final l = AppLocalizations.of(context);
    final now = widget.clock();
    final yes = await ConfirmDialog.show(
      context,
      title: l.restoreConfirmTitle,
      body: l.restoreConfirmBody(
        v.device,
        relative(l, now, v.createdMs.toInt()),
      ),
      confirmLabel: l.timelineRestore,
    );
    if (!yes || !mounted) return;
    final ok = await _restore!.restore(player, v.id);
    if (!mounted) return;
    if (ok) {
      // D63: on Android the save waits in the mirror until Apply.
      unawaited(AppScope.foldersOf(context)?.refresh());
      await _load();
    }
  }

  ConflictDto? _conflictOf(String player) {
    for (final k in AppScope.of(context).state.conflicts) {
      if (k.player == player &&
          k.emulator.toLowerCase() == widget.emulator.toLowerCase() &&
          k.game.toLowerCase() == widget.gameKey.toLowerCase()) {
        return k;
      }
    }
    return null;
  }

  Future<void> _onRelease() async {
    final l = AppLocalizations.of(context);
    final yes = await ConfirmDialog.show(
      context,
      title: l.leaseReleaseTitle,
      body: l.leaseReleaseBody,
      confirmLabel: l.leaseRelease,
      destructive: true,
    );
    if (!yes || !mounted) return;
    final r = await AppScope.of(context).link.leaseRelease(widget.gameKey);
    if (!mounted) return;
    if (r is CallFailed<int>) {
      ScaffoldMessenger.maybeOf(context)
          ?.showSnackBar(SnackBar(content: Text(setupErrorText(l, r.state))));
    }
    await _load();
  }

  /// The one owner of a stream's action slot: Resolve when conflicted, Play
  /// (as this stream's player, no picker), Release for this device's stale lease, then the
  /// caller's actions. A Wrap, so Spanish at 390 px never overflows.
  Widget? _trailing(String player) {
    final k = _conflictOf(player);
    final extra = widget.streamActions?.call(context, player);
    final game = _find(
      AppScope.of(context).state.games,
      widget.emulator,
      widget.gameKey,
    );
    final play = game != null && canPlay(context, game);
    final lease = _leaseOf(player);
    final release = lease != null && lease.ours && !lease.live;
    if (k == null && extra == null && !play && !release) return null;
    return Wrap(
      spacing: LsSpace.sm,
      runSpacing: LsSpace.sm,
      alignment: WrapAlignment.end,
      children: [
        if (k != null)
          FilledButton(
            onPressed: () => openResolveFor(context, k, clock: widget.clock),
            child: Text(AppLocalizations.of(context).resolveAction),
          ),
        if (play)
          FilledButton(
            onPressed: () =>
                playGame(context, game, player: player, clock: widget.clock),
            child: Text(AppLocalizations.of(context).gamePlay),
          ),
        if (release)
          OutlinedButton(
            onPressed: _onRelease,
            child: Text(AppLocalizations.of(context).leaseRelease),
          ),
        ?extra,
      ],
    );
  }

  Future<void> _changeBanner() async {
    final app = AppScope.of(context);
    final changed = await showArtPicker(
      context,
      emulator: widget.emulator,
      gameKey: widget.gameKey,
      chooser: widget.artChooser,
      banner: true,
    );
    if (changed) await app.refresh();
  }

  double _menuDx = 0;
  double _menuWidth = LsSize.breakpointMedium / 2;

  /// Sizes and shifts the menu so it ends at the button's end and stays
  /// [LsSpace.lg] inside the window, whatever the text scale.
  void _placeMenu(BuildContext anchor) {
    final box = anchor.findRenderObject() as RenderBox?;
    if (box == null || !box.hasSize) return;
    final screen = MediaQuery.sizeOf(anchor).width;
    final scale = MediaQuery.textScalerOf(anchor).scale(1);
    final width = ((LsSize.breakpointMedium / 2) * scale).clamp(
      0.0,
      screen - 2 * LsSpace.lg,
    );
    final rect = box.localToGlobal(Offset.zero) & box.size;
    final right = rect.right.clamp(width + LsSpace.lg, screen - LsSpace.lg);
    setState(() {
      _menuWidth = width;
      _menuDx = right - width - rect.left;
    });
  }

  /// The three-dot game menu (D79), null until the game is known.
  Widget? _menu(dto.GameEntry? game) {
    if (game == null) return null;
    final l = AppLocalizations.of(context);
    final label = l.gameMenuTooltip(gameTitle(game.name, widget.gameKey));
    // The dialogs refresh the app themselves on success.
    final rename =
        widget.onRename ?? (g) => unawaited(showRenameGame(context, g));
    final aliases =
        widget.onAliases ?? (g) => unawaited(showGameAliases(context, g));
    final info =
        widget.onInfo ??
        (g) => unawaited(showGameInfo(context, g, clock: widget.clock));
    final itemPad = ButtonStyle(
      padding: const WidgetStatePropertyAll(
        EdgeInsets.symmetric(horizontal: LsSpace.md),
      ),
      minimumSize: WidgetStatePropertyAll(Size(_menuWidth, LsSize.target)),
      maximumSize: WidgetStatePropertyAll(Size(_menuWidth, double.infinity)),
    );
    return MenuAnchor(
      alignmentOffset: Offset(_menuDx, 0),
      menuChildren: [
        MenuItemButton(
          style: itemPad,
          onPressed: _changeBanner,
          child: Text(l.gameMenuChangeBanner),
        ),
        MenuItemButton(
          style: itemPad,
          onPressed: () => rename(game),
          child: Text(l.gameMenuRename),
        ),
        MenuItemButton(
          style: itemPad,
          onPressed: () => aliases(game),
          child: Text(l.gameMenuAliases),
        ),
        MenuItemButton(
          style: itemPad,
          onPressed: () => info(game),
          child: Text(l.gameMenuInfo),
        ),
      ],
      builder: (context, controller, _) => IconButton(
        tooltip: label,
        constraints: const BoxConstraints(
          minWidth: LsSize.target,
          minHeight: LsSize.target,
        ),
        onPressed: () {
          if (controller.isOpen) {
            controller.close();
            return;
          }
          _placeMenu(context);
          controller.open();
        },
        icon: Icon(LsIcons.more, semanticLabel: label),
      ),
    );
  }

  String? _cli(String player) {
    if (AppScope.pickerOf(context)?.needsApply == true) return null;
    return 'lemusync history ${widget.gameKey} --emu ${widget.emulator} '
        '--as $player';
  }

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final c = Theme.of(context).extension<LsColors>()!;
    final state = AppScope.of(context).state;
    final game = _find(state.games, widget.emulator, widget.gameKey);
    final players = _players();
    final restore = _restore!;
    final android = AppScope.pickerOf(context)?.needsApply == true;
    final now = widget.clock();
    final restoreError = restore.error;
    final art = game?.banner;
    final hero = art != null && art != _failedArt;
    final canPlayNow =
        game != null && game.streams.isEmpty && canPlay(context, game);
    return CustomScrollView(
      slivers: [
        if (hero)
          SliverToBoxAdapter(
            child: GameHero(
              art: art,
              emulator: widget.emulator,
              emulatorId: widget.emulator,
              title: widget.showTitle
                  ? gameTitle(game?.name, widget.gameKey)
                  : null,
              onArtFailed: () {
                if (mounted) setState(() => _failedArt = art);
              },
              actions: [
                if (canPlayNow)
                  FilledButton(
                    onPressed: () =>
                        playGame(context, game, clock: widget.clock),
                    child: Text(playLabel(context)),
                  ),
              ],
              trailing: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  ?_menu(game),
                  if (widget.onClose != null)
                    IconButton(
                      tooltip: l.detailClose,
                      onPressed: widget.onClose,
                      icon: const Icon(Icons.close),
                    ),
                ],
              ),
            ),
          ),
        SliverPadding(
          padding: const EdgeInsets.all(LsSpace.lg),
          sliver: SliverMainAxisGroup(
            slivers: [
              if (!hero)
                SliverToBoxAdapter(
                  child: Row(
                    children: [
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            if (widget.showTitle)
                              Semantics(
                                header: true,
                                child: Text(
                                  gameTitle(game?.name, widget.gameKey),
                                  style: LsType.headline.copyWith(
                                    color: c.onSurface,
                                  ),
                                ),
                              ),
                            Row(
                              spacing: LsSpace.xs,
                              children: [
                                EmulatorMark(
                                  emulator: widget.emulator,
                                  size: LsSize.iconMd,
                                ),
                                Flexible(
                                  child: Text(
                                    widget.emulator,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: LsType.caption.copyWith(
                                      color: c.onSurfaceMuted,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ],
                        ),
                      ),
                      if (game != null &&
                          game.streams.isEmpty &&
                          canPlay(context, game))
                        FilledButton(
                          onPressed: () =>
                              playGame(context, game, clock: widget.clock),
                          child: Text(playLabel(context)),
                        ),
                      ?_menu(game),
                      if (widget.onClose != null)
                        IconButton(
                          tooltip: l.detailClose,
                          onPressed: widget.onClose,
                          icon: const Icon(Icons.close),
                        ),
                    ],
                  ),
                ),
              if (restore.busy)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.only(top: LsSpace.md),
                    child: Row(
                      spacing: LsSpace.sm,
                      children: [
                        const ProgressRing(),
                        Text(
                          l.restoreBusy,
                          style: LsType.body.copyWith(color: c.onSurface),
                        ),
                      ],
                    ),
                  ),
                ),
              if (restore.done)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.only(top: LsSpace.md),
                    child: LsBanner(
                      tone: LsStatus.synced,
                      message: android ? l.flowAfterApply : l.restoreDone,
                    ),
                  ),
                ),
              if (restoreError != null)
                SliverToBoxAdapter(
                  child: Padding(
                    padding: const EdgeInsets.only(top: LsSpace.md),
                    child: SetupError(
                      state: restoreError,
                      cli: _cli(restore.player ?? ''),
                    ),
                  ),
                ),
              for (final p in players)
                StreamSection(
                  key: ValueKey('stream-$p'),
                  player: p,
                  history: _history[p],
                  lease: _leaseOf(p),
                  now: now,
                  cli: _cli(p),
                  trailing: _trailing(p),
                  onRetry: _load,
                  onRestore: (v) => _onRestore(p, v),
                ),
            ],
          ),
        ),
      ],
    );
  }
}
