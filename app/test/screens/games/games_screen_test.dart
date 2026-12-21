import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/app_state.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/flow_model.dart' show ConflictDto;
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/status.dart';
import 'package:lemusync/design/tokens/size.g.dart';
import 'package:lemusync/design/tokens/space.g.dart';
import 'package:lemusync/screens/command_line.dart';
import 'package:lemusync/screens/games/game_grid.dart';
import 'package:lemusync/screens/games/games_screen.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';

dto.GameEntry entry(
  String key, {
  String? name,
  String emulator = 'ryujinx',
  bool launchable = true,
  List<int?> streams = const [],
  String? art,
}) => dto.GameEntry(
  emulator: emulator,
  key: key,
  name: name,
  launchable: launchable,
  art: art,
  aliases: const [],
  streams: [
    for (var i = 0; i < streams.length; i++)
      dto.PlayerStreamDto(
        player: 'p$i',
        lastVersionMs: streams[i] == null ? null : BigInt.from(streams[i]!),
      ),
  ],
);

AppState st(dto.StateDto s, {Set<String> live = const {}}) =>
    AppState(connection: online, status: status(s), liveTransfers: live);

void main() {
  setUpAll(loadBrandFonts);

  group('cardStatus', () {
    final g = entry('BotW');
    test('live transfer wins, key ignores ASCII case', () {
      final s = st(dto.StateDto.paused, live: {'ryujinx/botw'});
      expect(s.cardStatus(g), LsStatus.syncing);
    });
    ConflictDto conflictOn(String emulator, String game) => ConflictDto(
      player: 'p',
      emulator: emulator,
      game: game,
      heads: const [],
    );
    test('a conflicted game is attention, case-insensitive', () {
      final s = AppState(
        connection: online,
        status: status(dto.StateDto.synced),
        conflicts: [conflictOn('RYUJINX', 'botw')],
      );
      expect(s.cardStatus(g), LsStatus.attention);
      expect(s.cardStatus(entry('other')), LsStatus.synced);
    });
    test('attention shows even while paused', () {
      final s = AppState(
        connection: online,
        status: status(dto.StateDto.paused),
        conflicts: [conflictOn('ryujinx', 'botw')],
      );
      expect(s.cardStatus(g), LsStatus.attention);
    });
    test('a live transfer wins over attention', () {
      final s = AppState(
        connection: online,
        status: status(dto.StateDto.syncing),
        liveTransfers: const {'ryujinx/botw'},
        conflicts: [conflictOn('ryujinx', 'botw')],
      );
      expect(s.cardStatus(g), LsStatus.syncing);
    });
    test('offline, paused, error are global', () {
      expect(st(dto.StateDto.offline).cardStatus(g), LsStatus.offline);
      expect(st(dto.StateDto.paused).cardStatus(g), LsStatus.paused);
      expect(st(dto.StateDto.error).cardStatus(g), LsStatus.error);
    });
    test('attention, scanning, synced, syncing show synced', () {
      for (final s in [
        dto.StateDto.attention,
        dto.StateDto.scanning,
        dto.StateDto.synced,
        dto.StateDto.syncing,
      ]) {
        expect(st(s).cardStatus(g), LsStatus.synced);
      }
    });
  });

  late FakeDaemonLink lastLink;
  late AppController lastApp;

  Future<void> pump(
    WidgetTester t,
    List<dto.GameEntry> games, {
    double width = 390,
    double scale = 1,
    String locale = 'en',
    dto.ConnectionState connection = online,
    void Function(FakeDaemonLink)? setup,
  }) async {
    t.view.physicalSize = Size(width, 800);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    final link = FakeDaemonLink();
    lastLink = link;
    setup?.call(link);
    final c = AppController(link)..start();
    lastApp = c;
    addTearDown(c.dispose);
    await feed(
      t,
      link,
      connection: connection,
      st: connection == online ? status(dto.StateDto.synced) : null,
    );
    link.emit(
      dto.LinkEvent.games(dto.GamesDto(games: games, recent: const [])),
    );
    await t.pump();
    await t.pumpWidget(
      harness(
        c,
        GamesScreen(clock: () => now),
        width: width,
        scale: scale,
        locale: locale,
      ),
    );
    await t.pump();
  }

  testWidgets(
    'one card per entry in order, Play on launchable ones, tappable',
    (t) async {
      await pump(t, [
        entry('a', name: 'Alpha'),
        entry('b', name: 'Beta'),
        entry('c'),
      ]);
      final cards = t.widgetList<GameCard>(find.byType(GameCard)).toList();
      expect(cards.map((c) => c.title), ['Alpha', 'Beta', 'c']);
      // The harness has a player and no Android picker: every card can play.
      expect(cards.every((c) => c.onPlay != null && c.onTap != null), isTrue);
    },
  );

  testWidgets('not launchable shows the no-file marker', (t) async {
    await pump(t, [entry('a', launchable: false)]);
    expect(find.text('No game file on this device'), findsOneWidget);
  });

  testWidgets('no-file line sits inside its card; cards keep one height', (
    t,
  ) async {
    await pump(t, [
      entry('a', name: 'Alpha', streams: [ago(const Duration(hours: 1))]),
      entry('b', name: 'Beta', launchable: false),
      entry('c', name: 'Gamma'),
    ], width: 900);
    final cards = find.byType(GameCard);
    final line = t.getRect(find.text('No game file on this device'));
    final card = t.getRect(cards.at(1));
    expect(card.contains(line.topLeft), isTrue);
    expect(card.contains(line.bottomRight), isTrue);
    final heights = [for (var i = 0; i < 3; i++) t.getSize(cards.at(i)).height];
    expect(heights.toSet().length, 1);
  });

  testWidgets('a wrapped no-file line still leaves one height per row', (
    t,
  ) async {
    await pump(t, [
      entry('a', name: 'Alpha'),
      entry('b', name: 'Beta', launchable: false),
    ], width: 390);
    final cards = find.byType(GameCard);
    expect(t.getSize(cards.at(0)).height, t.getSize(cards.at(1)).height);
    final line = t.getRect(find.text('No game file on this device'));
    expect(t.getRect(cards.at(1)).contains(line.bottomRight), isTrue);
  });

  testWidgets('players and last synced from streams', (t) async {
    await pump(t, [
      entry('a', streams: [ago(const Duration(hours: 3)), null]),
    ]);
    expect(find.textContaining('2 players'), findsOneWidget);
    expect(find.textContaining('3 hours ago'), findsOneWidget);
  });

  testWidgets('empty library shows the CLI line', (t) async {
    await pump(t, const []);
    expect(find.text('No games found yet'), findsOneWidget);
    expect(find.byType(CommandLine), findsOneWidget);
    expect(find.text('lemusync games'), findsOneWidget);
  });

  testWidgets('offline daemon reuses the gate', (t) async {
    await pump(t, const [], connection: const dto.ConnectionState.notRunning());
    expect(find.text('lemusync service start'), findsOneWidget);
  });

  testWidgets('1000 entries build lazily', (t) async {
    await pump(t, [for (var i = 0; i < 1000; i++) entry('g$i')]);
    expect(find.byType(GameCard), findsWidgets);
    expect(find.byType(GameCard).evaluate().length, lessThan(40));
  });

  for (final w in [390.0, 900.0, 1400.0]) {
    testWidgets('columns at $w come from the card token', (t) async {
      await pump(t, [for (var i = 0; i < 8; i++) entry('g$i')], width: w);
      final xs = {
        for (final e in find.byType(GameCard).evaluate())
          t.getTopLeft(find.byWidget(e.widget)).dx,
      };
      // Max-extent rule: columns = ceil(available / (card max + spacing)).
      final first = t.getTopLeft(find.byType(GameCard).first).dx;
      expect(first, LsSpace.lg);
      final avail = w - 2 * LsSpace.lg;
      final cols = (avail / (LsSize.cardMaxWidth + LsSpace.md)).ceil();
      expect(xs.length, cols);
      expect(gameColumns(avail), cols);
    });
  }

  test('gameColumns follows the text scale', () {
    expect(gameColumns(390 - 2 * LsSpace.lg, textScale: 2), 1);
    expect(gameColumns(1400, textScale: 2), lessThan(gameColumns(1400)));
  });

  testWidgets('at 200% text and 390 wide the grid is one card per row', (
    t,
  ) async {
    await pump(t, [for (var i = 0; i < 4; i++) entry('g$i')], scale: 2);
    final xs = {
      for (final e in find.byType(GameCard).evaluate())
        t.getTopLeft(find.byWidget(e.widget)).dx,
    };
    expect(xs.length, 1);
  });

  testWidgets('a row is as tall as its tallest cell, no fixed extent', (
    t,
  ) async {
    await pump(t, [
      entry('a', name: 'A very long game title that wraps to two lines'),
      entry('b', name: 'Short', launchable: false),
      entry('c', name: 'C'),
      entry('d', name: 'D'),
    ], width: 900);
    final cards = find.byType(GameCard);
    final row1 = [for (var i = 0; i < 3; i++) t.getRect(cards.at(i))];
    expect(row1.map((r) => r.top).toSet().length, 1);
    final bottom = row1.map((r) => r.bottom).reduce((a, b) => a > b ? a : b);
    expect(t.getRect(cards.at(3)).top, closeTo(bottom + LsSpace.md, 0.5));
  });

  testWidgets('200% text at 390 does not overflow', (t) async {
    await pump(t, [entry('a', name: 'Mario Kart 8 Deluxe')], scale: 2);
    expect(t.takeException(), isNull);
    await pump(
      t,
      [entry('a', name: 'Mario Kart 8 Deluxe', launchable: false)],
      scale: 2,
      locale: 'es',
    );
    expect(t.takeException(), isNull);
  });

  testWidgets('semantics label has title, emulator and status', (t) async {
    final h = t.ensureSemantics();
    await pump(t, [entry('a', name: 'Alpha')]);
    expect(
      find.bySemanticsLabel(RegExp('^Alpha, ryujinx, All saves synced')),
      findsOneWidget,
    );
    h.dispose();
  });

  testWidgets('cards are focusable since 3c (they open the detail)', (t) async {
    await pump(t, [entry('a'), entry('b')]);
    for (var i = 0; i < 3; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
    }
    await t.pump();
    final focus = FocusManager.instance.primaryFocus;
    expect(
      focus?.context?.findAncestorWidgetOfExactType<GameCard>(),
      isNotNull,
    );
  });

  group('search and sort', () {
    List<String> titles(WidgetTester t) => [
      for (final c in t.widgetList<GameCard>(find.byType(GameCard))) c.title,
    ];
    final lib = [
      entry('a', name: 'Alpha', streams: [100]),
      entry('b', name: 'Beta', streams: [900]),
      entry('c', name: 'Gamma'),
    ];

    testWidgets('saved sort is read on open; unknown means attention', (
      t,
    ) async {
      await pump(
        t,
        lib,
        setup: (l) => l.configValues['ui.games.sort'] = '"synced"',
      );
      await t.pumpAndSettle();
      expect(lastLink.calls, contains('config_get ui.games.sort'));
      expect(titles(t), ['Beta', 'Alpha', 'Gamma']);
    });

    testWidgets('typing filters; clear restores; empty shows the message', (
      t,
    ) async {
      await pump(t, lib);
      await t.enterText(find.byKey(const ValueKey('games-search')), 'bet');
      await t.pump();
      expect(titles(t), ['Beta']);
      await t.enterText(find.byKey(const ValueKey('games-search')), 'zzz');
      await t.pump();
      expect(find.text('No games match “zzz”'), findsOneWidget);
      await t.tap(find.widgetWithText(TextButton, 'Clear search'));
      await t.pump();
      expect(titles(t), ['Alpha', 'Beta', 'Gamma']);
    });

    testWidgets('Esc in the field clears it', (t) async {
      await pump(t, lib);
      await t.enterText(find.byKey(const ValueKey('games-search')), 'bet');
      await t.pump();
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      await t.pump();
      expect(titles(t), ['Alpha', 'Beta', 'Gamma']);
    });

    testWidgets('choosing a sort writes it; a failed write is quiet', (
      t,
    ) async {
      await pump(t, lib, setup: (l) => l.nextConfigSet = const CallOk(null));
      await t.tap(find.byKey(const ValueKey('games-sort')));
      await t.pumpAndSettle();
      await t.tap(find.text('Last synced').last);
      await t.pumpAndSettle();
      expect(lastLink.calls, contains('config_set ui.games.sort synced'));
      expect(titles(t), ['Beta', 'Alpha', 'Gamma']);

      lastLink.nextConfigSet = const CallFailed(
        dto.ConnectionState.failed(code: 'x', message: ''),
      );
      await t.tap(find.byKey(const ValueKey('games-sort')));
      await t.pumpAndSettle();
      await t.tap(find.text('Name').last);
      await t.pumpAndSettle();
      expect(find.text("Couldn't save the sort order."), findsOneWidget);
      expect(titles(t), ['Alpha', 'Beta', 'Gamma']);
    });

    testWidgets('a status change does not reorder; a new game does', (t) async {
      await pump(t, lib);
      expect(titles(t), ['Alpha', 'Beta', 'Gamma']);
      lastLink.nextConflicts = const CallOk([
        ConflictDto(player: 'p', emulator: 'ryujinx', game: 'c', heads: []),
      ]);
      lastLink.emit(
        dto.LinkEvent.status(status(dto.StateDto.attention, conflicts: 1)),
      );
      await t.pump();
      await lastApp.refreshConflicts();
      await t.pump();
      expect(titles(t), ['Alpha', 'Beta', 'Gamma']);
      lastLink.emit(
        dto.LinkEvent.games(
          dto.GamesDto(
            games: [
              ...lib,
              entry('d', name: 'Bravo'),
            ],
            recent: const [],
          ),
        ),
      );
      await t.pump();
      await t.pump();
      // The new game recomputes the order, so Gamma (in conflict) now leads.
      expect(titles(t).take(3), ['Gamma', 'Alpha', 'Beta']);
    });

    testWidgets('200 % text and narrow width: no overflow', (t) async {
      await pump(t, lib, width: 320, scale: 2);
      expect(t.takeException(), isNull);
    });
  });
}
