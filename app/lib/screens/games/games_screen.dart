import 'package:flutter/material.dart';

import '../../app/app_scope.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/empty_state.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../command_line.dart';
import '../connection_gate.dart';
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

  void _open(dto.GameEntry game) {
    if (MediaQuery.sizeOf(context).width >= LsSize.breakpointExpanded) {
      setState(() => _pane = (game.emulator, game.key));
      return;
    }
    Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => GameDetailPage(
          emulator: game.emulator,
          gameKey: game.key,
          clock: widget.clock,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context).state;
    final l = AppLocalizations.of(context);
    final wide = MediaQuery.sizeOf(context).width >= LsSize.breakpointExpanded;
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
                ),
              ),
            ],
          );
    return ConnectionGate(
      child: pane == null
          ? grid
          : Row(
              children: [
                Expanded(flex: 3, child: grid),
                const VerticalDivider(width: LsSize.bevel),
                Expanded(
                  flex: 2,
                  child: GameDetail(
                    key: ValueKey('pane-${pane.$1}/${pane.$2}'),
                    emulator: pane.$1,
                    gameKey: pane.$2,
                    clock: widget.clock,
                    onClose: () => setState(() => _pane = null),
                  ),
                ),
              ],
            ),
    );
  }
}
