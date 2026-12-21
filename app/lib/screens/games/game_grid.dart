import 'package:flutter/material.dart';

import '../../app/app_state.dart';
import '../../bridge/link/model.dart' as dto;
import '../../design/components/game_card.dart';
import '../../design/status.dart';
import '../../design/tokens/size.g.dart';
import '../../design/tokens/space.g.dart';
import '../../l10n/generated/app_localizations.dart';
import '../home/status_mapper.dart';

/// The library as a lazy grid of read-only cards, in the order given. Card
/// width is capped by `LsSize.cardMaxWidth`; the column count follows from
/// the available width ([gameColumns]). Rows are built lazily and each row is
/// as tall as its tallest cell, so cards of one row line up and rows never
/// leave a fixed-height gap or clip at large text sizes. A sliver, so the
/// screen can put things above it.
class GameGridSliver extends StatefulWidget {
  const GameGridSliver({
    super.key,
    required this.state,
    required this.now,
    this.games,
    this.onOpen,
    this.onPlay,
    this.selected,
    this.focusGame,
    this.focusNode,
  });

  final AppState state;
  final DateTime now;

  /// The games to show, in order; null shows `state.games` as they are.
  final List<dto.GameEntry>? games;

  /// Opens a game's detail (the card's tap and Enter). Give a callback with a
  /// stable identity, as cells are reused while their inputs are equal.
  final ValueChanged<dto.GameEntry>? onOpen;

  /// Plays a game (the card's Play button); null hides it (Android, no
  /// players). Only launchable games get the button. Stable identity too.
  final ValueChanged<dto.GameEntry>? onPlay;

  /// The game open in the side pane, as (emulator, key); its card is marked.
  final (String, String)? selected;

  /// The game whose card gets [focusNode], as (emulator, key).
  final (String, String)? focusGame;
  final FocusNode? focusNode;

  @override
  State<GameGridSliver> createState() => _GameGridSliverState();
}

class _GameGridSliverState extends State<GameGridSliver> {
  /// The last cell built for each game, reused while its inputs are equal.
  final Map<String, _Cell> _cells = {};

  _Cell _cell(
    dto.GameEntry game,
    LsStatus status,
    String? lastSynced,
    bool reserveNote,
  ) {
    final fresh = _Cell(
      game: game,
      onOpen: widget.onOpen,
      onPlay: widget.onPlay,
      selected: widget.selected == (game.emulator, game.key),
      focusNode: widget.focusGame == (game.emulator, game.key)
          ? widget.focusNode
          : null,
      status: status,
      lastSynced: lastSynced,
      reserveNote: reserveNote,
    );
    final id = '${game.emulator}/${game.key}';
    final old = _cells[id];
    if (old != null && old.sameInputs(fresh)) return old;
    return _cells[id] = fresh;
  }

  @override
  Widget build(BuildContext context) {
    final state = widget.state;
    final now = widget.now;
    final games = widget.games ?? state.games;
    final l = AppLocalizations.of(context);
    final reserveNote = games.any((g) => !g.launchable);
    // Forget cells of games that left the library, so the cache stays the
    // size of the library.
    if (_cells.length > games.length) {
      final ids = {for (final g in games) '${g.emulator}/${g.key}'};
      _cells.removeWhere((id, _) => !ids.contains(id));
    }
    return SliverLayoutBuilder(
      builder: (context, constraints) {
        final cols = gameColumns(
          constraints.crossAxisExtent,
          textScale: MediaQuery.textScalerOf(context).scale(1),
        );
        final rows = (games.length + cols - 1) ~/ cols;
        return SliverList.separated(
          itemCount: rows,
          separatorBuilder: (_, _) => const SizedBox(height: LsSpace.md),
          itemBuilder: (context, r) => IntrinsicHeight(
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: LsSpace.md,
              children: [
                for (var i = r * cols; i < (r + 1) * cols; i++)
                  Expanded(
                    child: i < games.length
                        ? _cell(
                            games[i],
                            state.cardStatus(games[i]),
                            _lastSyncedText(l, now, games[i]),
                            reserveNote,
                          )
                        : const SizedBox.shrink(),
                  ),
              ],
            ),
          ),
        );
      },
    );
  }
}

/// The relative time of the game's newest version, as text; null when no
/// stream has one. Text, not [now], is what a cell compares, so a cell whose
/// text did not change is not rebuilt.
String? _lastSyncedText(AppLocalizations l, DateTime now, dto.GameEntry game) {
  int? best;
  for (final s in game.streams) {
    final ms = s.lastVersionMs?.toInt();
    if (ms != null && (best == null || ms > best)) best = ms;
  }
  return best == null ? null : relative(l, now, best);
}

/// One card. [GameGridSliver] hands out the same instance while the inputs
/// are the same, so Flutter keeps the built cell when something else changed
/// (a live transfer of another game): the rebuild budget of the perf test.
class _Cell extends StatelessWidget {
  const _Cell({
    required this.game,
    required this.onOpen,
    required this.onPlay,
    required this.selected,
    required this.focusNode,
    required this.status,
    required this.lastSynced,
    required this.reserveNote,
  });

  final dto.GameEntry game;
  final ValueChanged<dto.GameEntry>? onOpen;
  final ValueChanged<dto.GameEntry>? onPlay;
  final bool selected;
  final FocusNode? focusNode;
  final LsStatus status;
  final String? lastSynced;
  final bool reserveNote;

  bool sameInputs(_Cell other) =>
      game == other.game &&
      onOpen == other.onOpen &&
      onPlay == other.onPlay &&
      selected == other.selected &&
      focusNode == other.focusNode &&
      status == other.status &&
      lastSynced == other.lastSynced &&
      reserveNote == other.reserveNote;

  @override
  Widget build(BuildContext context) {
    final l = AppLocalizations.of(context);
    final players = game.streams.length;
    final emulator = players == 0
        ? game.emulator
        : '${game.emulator} · ${l.gamesPlayers(players)}';
    return GameCard(
      title: gameTitle(game.name, game.key),
      emulator: emulator,
      emulatorId: game.emulator,
      gameKey: game.key,
      art: game.art,
      status: status,
      lastSynced: lastSynced,
      note: game.launchable ? null : l.gamesNoFile,
      reserveNote: reserveNote,
      selected: selected,
      focusNode: focusNode,
      onPlay: onPlay == null || !game.launchable ? null : () => onPlay!(game),
      onTap: onOpen == null ? null : () => onOpen!(game),
    );
  }
}

/// Columns for [width] under the max-extent rule: every card at most
/// `LsSize.cardMaxWidth` (grown with [textScale], capped at 2x) wide,
/// `LsSpace.md` apart.
int gameColumns(double width, {double textScale = 1}) =>
    (width / (LsSize.cardMaxWidth * textScale.clamp(1.0, 2.0) + LsSpace.md))
        .ceil()
        .clamp(1, 1 << 20);
