import 'package:flutter/material.dart';

import '../../app/app_controller.dart';
import '../../app/app_scope.dart';
import '../../app/app_state.dart';
import '../../app/call_result.dart';
import '../../app/config_value.dart';
import '../../app/shortcuts.dart' show FindRequests, FindScope;
import '../../bridge/link/art_model.dart' show ArtFetchDto;
import '../../bridge/link/config_model.dart' show ConfigValueDto;
import '../../bridge/link/model.dart' as dto;
import '../../design/components/empty_state.dart';
import '../../design/components/game_card.dart';
import '../../design/components/ls_banner.dart';
import '../../design/status.dart';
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
import 'games_toolbar.dart';
import 'games_view.dart';

/// Games: the library as cards. A card opens the game's detail: a pushed
/// full-screen route below `LsSize.breakpointExpanded`, a side pane from it
/// (navigation spec, Adaptive containers). Same steps either way.
class GamesScreen extends StatefulWidget {
  const GamesScreen({super.key, this.clock = DateTime.now});

  final Clock clock;

  @override
  State<GamesScreen> createState() => _GamesScreenState();
}

class _GamesScreenState extends State<GamesScreen> with WidgetsBindingObserver {
  final _search = TextEditingController();
  final _searchFocus = FocusNode();
  GamesSort _sort = GamesSort.attention;

  /// The cached order as game ids. Recomputed only on open, resume, a sort
  /// or search change and a change of the id set (D77); status updates
  /// repaint in place.
  List<String> _order = const [];
  Set<String> _ids = const {};
  bool _dirty = true;

  /// The game shown in the side pane, as (emulator, key).
  (String, String)? _pane;

  /// The pushed detail route and its game, while one is open.
  Route<void>? _route;
  (String, String)? _routeGame;

  /// What had focus when the pane opened; Close gives it back.
  FocusNode? _opener;
  bool? _wasWide;

  /// `art.download` was unset when the screen opened: ask once, inline.
  bool _askArt = false;
  bool _artStarted = false;
  FindRequests? _finds;

  bool _isWide(BuildContext context) =>
      MediaQuery.sizeOf(context).width >= LsSize.breakpointExpanded;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _finds?.removeListener(_searchFocus.requestFocus);
    _search.dispose();
    _searchFocus.dispose();
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed && mounted) {
      _loadSort(AppScope.of(context), resume: true);
    }
  }

  /// Reads `ui.games.sort`. Unknown or unreadable keeps the current order.
  Future<void> _loadSort(AppController app, {bool resume = false}) async {
    try {
      final r = await app.link.configGet('ui.games.sort');
      if (!mounted) return;
      final next = r is CallOk<ConfigValueDto>
          ? GamesSort.parse(r.value.decoded())
          : _sort;
      setState(() {
        _sort = next;
        _dirty = true;
      });
    } on Object {
      if (mounted && resume) setState(() => _dirty = true);
    }
  }

  Future<void> _chooseSort(GamesSort sort) async {
    final app = AppScope.of(context);
    final messenger = ScaffoldMessenger.maybeOf(context);
    final failed = AppLocalizations.of(context).gamesSortSaveError;
    setState(() {
      _sort = sort;
      _dirty = true;
    });
    var ok = false;
    try {
      ok = await app.link.configSet('ui.games.sort', [sort.config]) is CallOk;
    } on Object {
      ok = false;
    }
    if (!ok && mounted) {
      messenger?.showSnackBar(SnackBar(content: Text(failed)));
    }
  }

  void _query(String _) => setState(() => _dirty = true);

  void _clearSearch() {
    if (_search.text.isEmpty) return;
    _search.clear();
    _query('');
  }

  /// The ordered games: the cached order, refreshed with the current entries.
  List<dto.GameEntry> _view(AppState state) {
    final games = state.games;
    final ids = {for (final g in games) '${g.emulator}/${g.key}'};
    if (_dirty || ids.length != _ids.length || !ids.containsAll(_ids)) {
      _ids = ids;
      _dirty = false;
      _order = [
        for (final g in gamesView(
          games,
          query: _search.text,
          sort: _sort,
          statusOf: state.cardStatus,
        ))
          '${g.emulator}/${g.key}',
      ];
    }
    final byId = {for (final g in games) '${g.emulator}/${g.key}': g};
    return [for (final id in _order) ?byId[id]];
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final finds = FindScope.maybeOf(context);
    if (finds != _finds) {
      _finds?.removeListener(_searchFocus.requestFocus);
      _finds = finds?..addListener(_searchFocus.requestFocus);
    }
    if (!_artStarted) {
      _artStarted = true;
      _loadArt(AppScope.of(context));
      _loadSort(AppScope.of(context));
    }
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

  /// Reads `art.download`: unset shows the banner, `true` fetches in the
  /// background. Failures stay quiet: art is cosmetic.
  Future<void> _loadArt(AppController app) async {
    try {
      final r = await app.link.configGet('art.download');
      if (!mounted || r is! CallOk<ConfigValueDto>) return;
      final v = r.value.decoded();
      if (v == null) {
        setState(() => _askArt = true);
      } else if (v == true) {
        await _fetchArt(app);
      }
    } on Object {
      // Quiet.
    }
  }

  Future<void> _fetchArt(AppController app) async {
    try {
      final r = await app.link.artFetch();
      if (r is CallOk<ArtFetchDto> && r.value.fetched > 0) await app.refresh();
    } on Object {
      // Quiet.
    }
  }

  Future<void> _answerArt(bool on) async {
    final app = AppScope.of(context);
    try {
      final r = await app.link.configSet('art.download', [on.toString()]);
      if (!mounted || r is! CallOk) return;
      setState(() => _askArt = false);
      if (on) await _fetchArt(app);
    } on Object {
      // Quiet: the banner stays and can be answered again.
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
    final game = _pane;
    setState(() => _pane = null);
    final opener = _opener;
    _opener = null;
    if (opener?.context?.mounted ?? false) {
      opener!.requestFocus();
    } else if (game != null) {
      // A resize rebuilt the grid, so the card that opened the pane is a new
      // one: focus that game's card instead.
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _focusCard(game);
      });
    }
  }

  void _focusCard((String, String) game) {
    Element? card;
    void visit(Element e) {
      if (card != null) return;
      final w = e.widget;
      if (w is GameCard && w.emulatorId == game.$1 && w.gameKey == game.$2) {
        card = e;
        return;
      }
      e.visitChildren(visit);
    }

    (context as Element).visitChildren(visit);
    Element? inner;
    void first(Element e) {
      if (inner != null) return;
      if (e.widget is Text) {
        inner = e;
        return;
      }
      e.visitChildren(first);
    }

    card?.visitChildren(first);
    if (inner != null) Focus.maybeOf(inner!)?.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final state = AppScope.of(context).state;
    final l = AppLocalizations.of(context);
    final wide = _isWide(context);
    final pane = wide ? _pane : null;
    final view = _view(state);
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
        : view.isEmpty
        ? Center(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(LsSpace.lg),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                spacing: LsSpace.md,
                children: [
                  Text(
                    l.gamesSearchNone(_search.text),
                    textAlign: TextAlign.center,
                  ),
                  TextButton(
                    onPressed: _clearSearch,
                    child: Text(l.gamesSearchClear),
                  ),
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
                  games: view,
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
                if (_askArt)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(
                      LsSpace.lg,
                      LsSpace.lg,
                      LsSpace.lg,
                      0,
                    ),
                    child: LsBanner(
                      key: const ValueKey('art-banner'),
                      tone: LsStatus.synced,
                      message: l.gamesArtBanner,
                      actionLabel: l.gamesArtTurnOn,
                      onAction: () => _answerArt(true),
                      detail: Align(
                        alignment: AlignmentDirectional.centerStart,
                        child: TextButton(
                          key: const ValueKey('art-not-now'),
                          onPressed: () => _answerArt(false),
                          child: Text(l.gamesArtNotNow),
                        ),
                      ),
                    ),
                  ),
                const Padding(
                  padding: EdgeInsets.symmetric(horizontal: LsSpace.lg),
                  child: PlayResultBanner(),
                ),
                if (state.games.isNotEmpty)
                  GamesToolbar(
                    search: _search,
                    searchFocus: _searchFocus,
                    sort: _sort,
                    onQuery: _query,
                    onClear: _clearSearch,
                    onSort: _chooseSort,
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
