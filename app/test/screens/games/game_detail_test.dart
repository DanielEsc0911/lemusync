import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/app/folders.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/components/game_hero.dart';
import 'package:lemusync/design/components/lease_badge.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/command_line.dart';
import 'package:lemusync/screens/games/game_detail.dart';
import 'package:lemusync/screens/games/games_screen.dart';

import '../../app/folders_test.dart' show FakeFoldersApi;
import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../harness.dart';
import 'games_screen_test.dart' show entry;

VersionDto version(String id, {String device = 'deck', bool head = false}) =>
    VersionDto(
      id: id,
      createdMs: BigInt.from(ago(const Duration(hours: 2))),
      device: device,
      files: 2,
      bytes: BigInt.from(1500000),
      head: head,
      tookOver: false,
    );

HistoryDto history2() => HistoryDto(
  name: 'Zelda',
  versions: [
    version('v2', head: true),
    version('v1', device: 'phone'),
  ],
  backups: const ['local-backup-1'],
);

MovedDto moved() =>
    MovedDto(version: 'v1', files: 2, bytes: BigInt.from(1500000));

void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;
  late AppController c;

  Future<void> pump(
    WidgetTester t, {
    double width = 390,
    String locale = 'en',
    FoldersController? folders,
    FolderPicker? picker,
    List<int?> streams = const [0],
    String? art,
    LsColors colors = LsColors.light,
  }) async {
    t.view.physicalSize = Size(width, 900);
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    link = FakeDaemonLink()
      ..nextHistory = CallOk(history2())
      ..nextLeases = const CallOk([])
      ..nextRestore = CallOk(moved());
    c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry('botw', name: 'Zelda', streams: streams, art: art),
            entry('mk8', name: 'Mario Kart'),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(
      harness(
        c,
        GamesScreen(clock: () => now),
        width: width,
        height: 900,
        colors: colors,
        locale: locale,
        folders: folders,
        picker: picker,
      ),
    );
    await t.pump();
  }

  Future<void> open(WidgetTester t) async {
    await t.tap(find.widgetWithText(GameCard, 'Zelda'));
    await t.pumpAndSettle();
  }

  testWidgets('card tap opens the detail and loads each stream', (t) async {
    await pump(t, streams: [0, 0]);
    await open(t);
    expect(find.byType(GameDetail), findsOneWidget);
    expect(link.calls.where((x) => x.startsWith('history')), [
      'history p0 ryujinx botw',
      'history p1 ryujinx botw',
    ]);
    expect(find.text('Save of p0'), findsOneWidget);
    expect(find.text('Save of p1'), findsOneWidget);
    expect(find.text('Restore'), findsWidgets);
    // Local backups are not listed.
    expect(find.textContaining('local-backup'), findsNothing);
  });

  testWidgets('Enter on a focused card opens the detail', (t) async {
    await pump(t);
    for (var i = 0; i < 3; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
    }
    await t.pump();
    await t.sendKeyEvent(LogicalKeyboardKey.enter);
    await t.pumpAndSettle();
    expect(find.byType(GameDetail), findsOneWidget);
  });

  testWidgets('Back returns focus to the card', (t) async {
    await pump(t);
    for (var i = 0; i < 3; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
    }
    await t.pump();
    await t.sendKeyEvent(LogicalKeyboardKey.enter);
    await t.pumpAndSettle();
    Navigator.of(t.element(find.byType(GameDetail))).pop();
    await t.pumpAndSettle();
    expect(find.byType(GameDetail), findsNothing);
    final focused = FocusManager.instance.primaryFocus!;
    expect(
      focused.context!.findAncestorWidgetOfExactType<GameCard>(),
      isNotNull,
    );
  });

  testWidgets('at 1200 dp the detail is a side pane next to the grid', (
    t,
  ) async {
    await pump(t, width: 1200);
    await open(t);
    expect(find.byType(GameDetail), findsOneWidget);
    expect(find.byType(GameCard), findsWidgets);
    expect(find.byType(AppBar), findsNothing);
    await t.tap(find.byTooltip('Close details'));
    await t.pumpAndSettle();
    expect(find.byType(GameDetail), findsNothing);
  });

  Future<void> resize(WidgetTester t, double width) async {
    t.view.physicalSize = Size(width, 900);
    await t.pumpWidget(
      harness(c, GamesScreen(clock: () => now), width: width, height: 900),
    );
    await t.pumpAndSettle();
  }

  testWidgets('shrinking below 1200 dp keeps the detail as a pushed route', (
    t,
  ) async {
    await pump(t, width: 1400);
    await open(t);
    expect(find.byType(AppBar), findsNothing);
    await resize(t, 900);
    expect(find.byType(GameDetail), findsOneWidget);
    expect(find.byType(AppBar), findsOneWidget);
    expect(find.text('Save of p0'), findsOneWidget);
    Navigator.of(t.element(find.byType(GameDetail))).pop();
    await t.pumpAndSettle();
    expect(find.byType(GameDetail), findsNothing);
    expect(find.byType(GameCard), findsWidgets);
  });

  testWidgets('growing past 1200 dp moves the pushed detail to the pane', (
    t,
  ) async {
    await pump(t, width: 900);
    await open(t);
    expect(find.byType(AppBar), findsOneWidget);
    await resize(t, 1400);
    expect(find.byType(AppBar), findsNothing);
    expect(find.byType(GameDetail), findsOneWidget);
    expect(find.byType(GameCard), findsWidgets);
    expect(find.text('Save of p0'), findsOneWidget);
  });

  testWidgets('Close in the pane returns focus to the card', (t) async {
    await pump(t, width: 1400);
    for (var i = 0; i < 3; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
    }
    await t.pump();
    await t.sendKeyEvent(LogicalKeyboardKey.enter);
    await t.pumpAndSettle();
    await t.tap(find.byTooltip('Close details'));
    await t.pumpAndSettle();
    expect(find.byType(GameDetail), findsNothing);
    final focused = FocusManager.instance.primaryFocus!;
    expect(
      focused.context!.findAncestorWidgetOfExactType<GameCard>(),
      isNotNull,
    );
  });

  testWidgets('the open game is the selected card in the pane', (t) async {
    await pump(t, width: 1400);
    expect(
      t.widgetList<GameCard>(find.byType(GameCard)).any((g) => g.selected),
      isFalse,
    );
    await open(t);
    final cards = t.widgetList<GameCard>(find.byType(GameCard)).toList();
    expect(cards.where((g) => g.selected).map((g) => g.title), ['Zelda']);
    expect(
      t.getSemantics(find.bySemanticsLabel(RegExp('^Zelda, ryujinx'))),
      isSemantics(isSelected: true, hasSelectedState: true),
    );
  });

  testWidgets('history reloads when the game gets its players late', (t) async {
    await pump(t, streams: const []);
    await open(t);
    int n() => link.calls.where((x) => x.startsWith('history')).length;
    expect(n(), 0);
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry('botw', name: 'Zelda', streams: const [0]),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pumpAndSettle();
    expect(n(), 1);
    expect(find.text('Save of p0'), findsOneWidget);
  });

  testWidgets('below 1200 dp it is a pushed route', (t) async {
    await pump(t, width: 1199);
    await open(t);
    expect(find.byType(AppBar), findsOneWidget);
    expect(find.byType(GameCard), findsNothing);
  });

  testWidgets('history reloads when last_sync_ms changes', (t) async {
    await pump(t);
    await open(t);
    int n() => link.calls.where((x) => x.startsWith('history')).length;
    expect(n(), 1);
    link.emit(dto.LinkEvent.status(status(dto.StateDto.synced, lastSyncMs: 2)));
    await t.pumpAndSettle();
    expect(n(), 2);
    link.emit(dto.LinkEvent.status(status(dto.StateDto.synced, lastSyncMs: 2)));
    await t.pumpAndSettle();
    expect(n(), 2);
  });

  testWidgets('a lease held elsewhere shows the badge, stale in words', (
    t,
  ) async {
    await pump(t);
    link.nextLeases = CallOk([
      LeaseDto(
        player: 'p0',
        emulator: 'ryujinx',
        game: 'botw',
        device: 'phone',
        renewedMs: ago(const Duration(minutes: 5)),
        live: false,
        ours: false,
      ),
    ]);
    await open(t);
    expect(find.byType(LeaseBadge), findsOneWidget);
    expect(find.textContaining('phone'), findsWidgets);
    expect(t.widget<LeaseBadge>(find.byType(LeaseBadge)).stale, isTrue);
  });

  testWidgets('the stream section has a trailing action slot', (t) async {
    await pump(t);
    await open(t);
    final d = t.widget<GameDetail>(find.byType(GameDetail));
    expect(d.streamActions, isNull);
  });

  group('restore', () {
    Future<void> tapRestore(WidgetTester t) async {
      await t.tap(find.text('Restore').last);
      await t.pumpAndSettle();
    }

    testWidgets('asks first; Cancel does nothing', (t) async {
      await pump(t);
      await open(t);
      await tapRestore(t);
      expect(find.text('Restore this version?'), findsOneWidget);
      expect(find.textContaining('backed up first'), findsOneWidget);
      await t.tap(find.text('Cancel'));
      await t.pumpAndSettle();
      expect(link.calls.where((x) => x.startsWith('restore')), isEmpty);
    });

    testWidgets('Confirm restores once with the version id', (t) async {
      await pump(t);
      await open(t);
      await tapRestore(t);
      await t.tap(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.text('Restore'),
        ),
      );
      await t.pumpAndSettle();
      expect(link.calls.where((x) => x.startsWith('restore')), [
        'restore p0 ryujinx botw v1',
      ]);
      expect(find.textContaining('Restored.'), findsOneWidget);
      // The list is refreshed.
      expect(link.calls.where((x) => x.startsWith('history')).length, 2);
    });

    testWidgets('an error shows localized text and the CLI line', (t) async {
      await pump(t);
      link.nextRestore = const CallFailed(
        dto.ConnectionState.failed(code: 'backend_offline', message: 'x'),
      );
      await open(t);
      await tapRestore(t);
      await t.tap(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.text('Restore'),
        ),
      );
      await t.pumpAndSettle();
      expect(find.textContaining("Can't reach the storage"), findsOneWidget);
      expect(
        t
            .widgetList<CommandLine>(find.byType(CommandLine))
            .map((x) => x.command),
        contains(startsWith('lemusync history')),
      );
    });

    testWidgets('Spanish text', (t) async {
      await pump(t, locale: 'es');
      await open(t);
      await t.tap(find.text('Restaurar').last);
      await t.pumpAndSettle();
      expect(find.text('¿Restaurar esta versión?'), findsOneWidget);
    });

    testWidgets('Android: no CLI line; Apply is refreshed; Apply message', (
      t,
    ) async {
      final api = FakeFoldersApi();
      final folders = FoldersController(api, enabled: true);
      addTearDown(folders.dispose);
      await pump(
        t,
        folders: folders,
        picker: FakeFolderPicker(needsApply: true),
      );
      await open(t);
      final before = api.pendingCalls;
      await tapRestore(t);
      await t.tap(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.text('Restore'),
        ),
      );
      await t.pumpAndSettle();
      expect(api.pendingCalls, greaterThan(before));
      expect(find.textContaining('after you tap Apply'), findsOneWidget);

      link.nextRestore = const CallFailed(
        dto.ConnectionState.failed(code: 'backend_offline', message: 'x'),
      );
      await tapRestore(t);
      await t.tap(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.text('Restore'),
        ),
      );
      await t.pumpAndSettle();
      expect(find.byType(CommandLine), findsNothing);
    });
  });

  group('header with art', () {
    final art = File('test/fixtures/art/horizontal.png').absolute.path;

    testWidgets('shows the banner with title, Play and Change image', (
      t,
    ) async {
      await pump(t, width: 1400, art: art, streams: const []);
      await open(t);
      expect(find.byType(GameHero), findsOneWidget);
      expect(find.byKey(const ValueKey('game-hero-image')), findsOneWidget);
      expect(find.text('Change image'), findsOneWidget);
      expect(find.text('Play'), findsOneWidget);
      // The title is drawn once, in the header.
      expect(find.text('Zelda'), findsWidgets);
      expect(
        find.descendant(
          of: find.byType(GameHero),
          matching: find.text('Zelda'),
        ),
        findsOneWidget,
      );
    });

    testWidgets('with streams the hero has no Play', (t) async {
      await pump(t, width: 1400, art: art, streams: const [0]);
      await open(t);
      expect(find.byType(GameHero), findsOneWidget);
      expect(
        find.descendant(of: find.byType(GameHero), matching: find.text('Play')),
        findsNothing,
      );
    });

    testWidgets('without art the page has no banner', (t) async {
      await pump(t, streams: const []);
      await open(t);
      expect(find.byType(GameHero), findsNothing);
      expect(find.text('Change image'), findsOneWidget);
    });

    testWidgets('high contrast shows no image', (t) async {
      await pump(
        t,
        art: art,
        streams: const [],
        colors: LsColors.darkHighContrast,
      );
      await open(t);
      expect(find.byKey(const ValueKey('game-hero-image')), findsNothing);
      expect(find.text('Change image'), findsOneWidget);
    });

    testWidgets('a broken file falls back to the page without a banner', (
      t,
    ) async {
      await pump(t, art: 'test/fixtures/art/missing.png', streams: const []);
      await t.tap(find.widgetWithText(GameCard, 'Zelda'));
      await t.pump();
      await t.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 300)),
      );
      await t.pumpAndSettle();
      expect(find.byType(GameDetail), findsOneWidget);
      expect(find.byType(GameHero), findsNothing);
      expect(find.text('Change image'), findsOneWidget);
    });
  });
}
