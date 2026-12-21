import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/bridge/link/activity_model.dart';
import 'package:lemusync/bridge/link/devices_model.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/play.dart';
import 'package:lemusync/design/components/activity_list.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/components/status_hero.dart';
import 'package:lemusync/main.dart';
import 'package:lemusync/screens/flows/play_sheet.dart';
import 'package:lemusync/screens/games/games_screen.dart';
import 'package:lemusync/screens/home/home_screen.dart';

import '../screens/games/games_screen_test.dart' show entry;
import '../screens/harness.dart';
import '../support/fake_link.dart';
import '../support/fonts.dart';

/// Counts rebuilds by widget type while [body] runs.
Future<Map<Type, int>> _count(Future<void> Function() body) async {
  final counts = <Type, int>{};
  final previous = debugOnRebuildDirtyWidget;
  debugOnRebuildDirtyWidget = (element, builtOnce) {
    counts.update(element.widget.runtimeType, (n) => n + 1, ifAbsent: () => 1);
  };
  try {
    await body();
  } finally {
    debugOnRebuildDirtyWidget = previous;
  }
  return counts;
}

/// Rebuilds of the sheet: its public widget and its private body.
int _sheet(Map<Type, int> counts) => counts.entries
    .where((e) => {'PlaySheet', '_Body'}.contains(e.key.toString()))
    .fold(0, (a, e) => a + e.value);

dto.ProgressDto _progress(String game, int done) => dto.ProgressDto(
  player: 'Daniel',
  emulator: 'ryujinx',
  game: game,
  phase: dto.PhaseDto.uploading,
  filesDone: done,
  filesTotal: 500,
  bytesDone: BigInt.from(done),
  bytesTotal: BigInt.from(500),
);

void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;
  late AppController c;

  Future<void> start(
    WidgetTester t,
    Widget screen, {
    bool noArt = false,
  }) async {
    t.view.physicalSize = const Size(1200, 900);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    link = FakeDaemonLink();
    c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.syncing, uploads: 1));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          // Art on every card: the budget below holds with images.
          games: [
            for (var i = 0; i < 40; i++)
              entry(
                'g$i',
                name: 'Game $i',
                art: noArt
                    ? null
                    : File(
                        i.isEven
                            ? 'test/fixtures/art/horizontal.png'
                            : 'test/fixtures/art/vertical.png',
                      ).absolute.path,
              ),
          ],
          recent: [for (var i = 0; i < 8; i++) recentGame('g$i', name: 'G$i')],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(harness(c, screen, width: 1200, height: 900));
    await t.pump();
  }

  testWidgets('a repeated identical StatusChanged rebuilds nothing', (t) async {
    await start(t, HomeScreen(clock: () => now));
    final same = status(dto.StateDto.syncing, uploads: 1);
    final counts = await _count(() async {
      for (var i = 0; i < 20; i++) {
        link.emit(dto.LinkEvent.status(same));
        await t.pump();
      }
    });
    expect(counts, isEmpty);
  });

  testWidgets('200 Progress events: Games rebuilds one card at most', (
    t,
  ) async {
    await start(t, GamesScreen(clock: () => now));
    expect(t.widgetList(find.byType(GameCard)).length, greaterThan(4));
    final counts = await _count(() async {
      for (var i = 0; i < 200; i++) {
        link.emit(dto.LinkEvent.progress(_progress('g1', i)));
        await t.pump();
      }
    });
    expect(counts[GameCard] ?? 0, lessThanOrEqualTo(1), reason: '$counts');
  });

  testWidgets('200 Progress events, 40 cards without art: one card at most', (
    t,
  ) async {
    await start(t, GamesScreen(clock: () => now), noArt: true);
    expect(t.widgetList(find.byType(GameCard)).length, greaterThan(4));
    final counts = await _count(() async {
      for (var i = 0; i < 200; i++) {
        link.emit(dto.LinkEvent.progress(_progress('g1', i)));
        await t.pump();
      }
    });
    expect(counts[GameCard] ?? 0, lessThanOrEqualTo(1), reason: '$counts');
  });

  testWidgets('Games: typing five characters and a sort change stay bounded', (
    t,
  ) async {
    await start(t, GamesScreen(clock: () => now));
    link.nextConfigSet = const CallOk(null);
    final field = find.byKey(const ValueKey('games-search'));
    final counts = await _count(() async {
      for (final text in ['g', 'ga', 'gam', 'game', 'game ']) {
        await t.enterText(field, text);
        await t.pump();
      }
      await t.tap(find.byKey(const ValueKey('games-sort')));
      await t.pumpAndSettle();
      await t.tap(find.text('Name').last);
      await t.pumpAndSettle();
    });
    // Cells are reused by game id: no card rebuilds, one screen build per step.
    expect(counts[GameCard] ?? 0, lessThanOrEqualTo(1), reason: '$counts');
    expect(counts[GamesScreen] ?? 0, lessThanOrEqualTo(8), reason: '$counts');
    expect(t.takeException(), isNull);
  });

  testWidgets('200 Progress events: Home rebuilds the hero at most once', (
    t,
  ) async {
    await start(t, HomeScreen(clock: () => now));
    final counts = await _count(() async {
      for (var i = 0; i < 200; i++) {
        link.emit(dto.LinkEvent.progress(_progress('g1', i)));
        await t.pump();
      }
    });
    expect(counts[StatusHero] ?? 0, lessThanOrEqualTo(1), reason: '$counts');
  });

  group('play sheet', () {
    Future<FakePlaySession> open(WidgetTester t, Widget screen) async {
      await start(t, screen);
      await t.tap(find.byTooltip('Play').first);
      await t.pump();
      await t.pump(const Duration(milliseconds: 600));
      expect(find.byType(PlaySheet), findsOneWidget);
      return link.plays.last;
    }

    testWidgets('200 repeated step events rebuild the sheet once at most', (
      t,
    ) async {
      final s = await open(t, GamesScreen(clock: () => now));
      s.push(const PlayUpdate.step(PlayStepDto.playing));
      await t.pump();
      final counts = await _count(() async {
        for (var i = 0; i < 200; i++) {
          s.push(const PlayUpdate.step(PlayStepDto.playing));
          await t.pump();
        }
      });
      expect(_sheet(counts), lessThanOrEqualTo(1), reason: '$counts');
      expect(counts[StatusHero] ?? 0, 0, reason: '$counts');
    });

    testWidgets('200 Progress events: the sheet and Home stay in budget', (
      t,
    ) async {
      final s = await open(t, GamesScreen(clock: () => now));
      s.push(const PlayUpdate.step(PlayStepDto.uploading));
      await t.pump();
      final counts = await _count(() async {
        for (var i = 0; i < 200; i++) {
          link.emit(dto.LinkEvent.progress(_progress('botw', i)));
          await t.pump();
        }
      });
      expect(_sheet(counts), lessThanOrEqualTo(1), reason: '$counts');
      expect(counts[GameCard] ?? 0, lessThanOrEqualTo(1), reason: '$counts');
    });

    testWidgets('Home behind the sheet: 200 step events, hero at most once', (
      t,
    ) async {
      await start(t, HomeScreen(clock: () => now));
      c.startPlay(player: 'Daniel', emulator: 'ryujinx', game: 'g1');
      final s = link.plays.last;
      await t.pump();
      final counts = await _count(() async {
        for (var i = 0; i < 200; i++) {
          s.push(const PlayUpdate.step(PlayStepDto.playing));
          await t.pump();
        }
      });
      expect(counts[StatusHero] ?? 0, lessThanOrEqualTo(1), reason: '$counts');
    });
  });

  group('3d destinations', () {
    Future<FakeDaemonLink> app(WidgetTester t) async {
      t.view.physicalSize = const Size(900, 800);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final l = FakeDaemonLink()
        ..nextActivity = CallOk([
          for (var i = 0; i < 500; i++)
            ActivityEntryDto(
              tsMs: BigInt.from(ago(Duration(minutes: i))),
              kind: ActivityKindDto.sync_,
              game: 'Game $i',
              player: 'Daniel',
            ),
        ])
        ..nextDevices = CallOk([
          DeviceDto(
            id: 'deck',
            name: 'Deck',
            lastSeenMs: BigInt.from(1),
            thisDevice: true,
            sessions: const [],
          ),
        ]);
      l.configValues['ui.language'] = '"en"';
      await t.pumpWidget(LemuSyncApp(link: l, locale: const Locale('en')));
      l.emit(
        dto.LinkEvent.snapshot(
          dto.Snapshot(
            connection: online,
            status: status(dto.StateDto.synced, lastSyncMs: 1),
            device: 'deck',
            players: const ['Daniel'],
          ),
        ),
      );
      await t.pump();
      return l;
    }

    testWidgets('navigating to Activity, Devices and Settings stays bounded', (
      t,
    ) async {
      await app(t);
      final counts = await _count(() async {
        for (final name in ['Activity', 'Devices', 'Settings', 'Home']) {
          await t.tap(find.text(name).last);
          await t.pumpAndSettle();
        }
      });
      expect(t.takeException(), isNull);
      // Each trip builds a screen once; nothing rebuilds in a loop.
      expect(
        counts[ActivityList] ?? 0,
        lessThanOrEqualTo(4),
        reason: '$counts',
      );
    });

    testWidgets('scrolling a 500 entry Activity list builds a window only', (
      t,
    ) async {
      await app(t);
      await t.tap(find.text('Activity').last);
      await t.pumpAndSettle();
      final rows = find.textContaining('Game ');
      final first = rows.evaluate().length;
      expect(first, lessThan(60));
      final counts = await _count(() async {
        for (var i = 0; i < 20; i++) {
          await t.drag(find.byType(Scrollable).first, const Offset(0, -400));
          await t.pump();
        }
      });
      expect(rows.evaluate().length, lessThan(60));
      expect(counts[ActivityList] ?? 0, 0, reason: '$counts');
    });

    testWidgets('a repeated StatusChanged rebuilds nothing on Activity', (
      t,
    ) async {
      final l = await app(t);
      await t.tap(find.text('Activity').last);
      await t.pumpAndSettle();
      final same = status(dto.StateDto.synced, lastSyncMs: 1);
      final counts = await _count(() async {
        for (var i = 0; i < 20; i++) {
          l.emit(dto.LinkEvent.status(same));
          await t.pump();
        }
      });
      expect(counts, isEmpty);
    });
  });
}
