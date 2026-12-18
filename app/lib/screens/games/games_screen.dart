import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/empty_state.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../command_line.dart';
import '../connection_gate.dart';
import '../flows/play_result_banner.dart';
import '../flows/play_sheet.dart';
import '../home/home_screen.dart' show Clock;
import 'game_detail.dart';
import 'game_grid.dart';

/// Games: the library as cards. A card opens the game's detail: a pushed
/// full-screen route below `LsSize.breakpointExpanded`, a side pane from it
/// (navigation spec, Adaptive containers). Same steps either way.
class GamesScreen extends StatefulWidget {
  const GamesScreen({super.key, this.clock = DateTime.now});

  final Clock clock;

  @override
  State<GamesScreen> createState() => _GamesScreenState();
}

class _GamesScreenState extends State<GamesScreen> {
  /// The game shown in the side pane, as (emulator, key).
  (String, String)? _pane;

  /// The pushed detail route and its game, while one is open.
  Route<void>? _route;
  (String, String)? _routeGame;

  /// What had focus when the pane opened; Close gives it back.
  FocusNode? _opener;
  bool? _wasWide;

  bool _isWide(BuildContext context) =>
      MediaQuery.sizeOf(context).width >= LsSize.breakpointExpanded;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final wide = _isWide(context);
    final was = _wasWide;
    _wasWide = wide;
    if (was == null || was == wide) return;
    // Crossing 1200 dp keeps the user on the same game's detail.
    if (!wide && _pane != null) {
      final game = _pane!;
      _pane = null;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _push(game.$1, game.$2);
      });
    } else if (wide && _route != null) {
      final route = _route!;
      _pane = _routeGame;
      _route = null;
      _routeGame = null;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (route.isActive) route.navigator?.removeRoute(route);
      });
    }
  }

  void _push(String emulator, String key) {
    final route = MaterialPageRoute<void>(
      builder: (_) =>
          GameDetailPage(emulator: emulator, gameKey: key, clock: widget.clock),
    );
    _route = route;
    _routeGame = (emulator, key);
    Navigator.of(context).push(route).whenComplete(() {
      if (_route == route) {
        _route = null;
        _routeGame = null;
      }
    });
  }

  void _open(dto.GameEntry game) {
    if (_isWide(context)) {
      _opener = FocusManager.instance.primaryFocus;
      setState(() => _pane = (game.emulator, game.key));
      return;
    }
    _push(game.emulator, game.key);
  }

  void _play(dto.GameEntry game) =>
      playGame(context, game, clock: widget.clock);

  void _close() {
    setState(() => _pane = null);
    final opener = _opener;
    _opener = null;
    if (opener != null && opener.context != null) opener.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context).state;
    final l = AppLocalizations.of(context);
    final wide = _isWide(context);
    final pane = wide ? _pane : null;
    final grid = state.games.isEmpty
        ? Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(LsSpace.lg),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  EmptyState(title: l.gamesEmptyTitle, body: l.gamesEmptyBody),
                  const CommandLine(command: 'lemusync games'),
                ],
              ),
            ),
          )
        : CustomScrollView(
            slivers: [
              SliverPadding(
                padding: const EdgeInsets.all(LsSpace.lg),
                sliver: GameGridSliver(
                  state: state,
                  now: widget.clock(),
                  onOpen: _open,
                  onPlay:
                      AppScope.pickerOf(context)?.needsApply == true ||
                          state.players.isEmpty
                      ? null
                      : _play,
                  selected: pane,
                ),
              ),
            ],
          );
    return ConnectionGate(
      // One Row either way, so the grid keeps its state (scroll, focus) when
      // the pane opens and closes.
      child: Row(
        children: [
          Expanded(
            flex: 3,
            child: Column(
              children: [
                const Padding(
                  padding: EdgeInsets.symmetric(horizontal: LsSpace.lg),
                  child: PlayResultBanner(),
                ),
                Expanded(child: grid),
              ],
            ),
          ),
          if (pane != null) ...[
            const VerticalDivider(width: LsSize.bevel),
            Expanded(
              flex: 2,
              child: GameDetail(
                key: ValueKey('pane-${pane.$1}/${pane.$2}'),
                emulator: pane.$1,
                gameKey: pane.$2,
                clock: widget.clock,
                onClose: _close,
              ),
            ),
          ],
        ],
      ),
    );
  }
}
