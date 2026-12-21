import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/app/folders.dart';
import 'package:lemusync/bridge/link/art_model.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/components/game_hero.dart';
import 'package:lemusync/design/components/lease_badge.dart';
import 'package:lemusync/design/icons.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/design/tokens/size.g.dart';
import 'package:lemusync/design/tokens/space.g.dart';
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

/// [g] with the page banner set (the shared `entry` has no banner).
dto.GameEntry withBanner(dto.GameEntry g, String? banner) => dto.GameEntry(
  emulator: g.emulator,
  key: g.key,
  name: g.name,
  launchable: g.launchable,
  art: g.art,
  path: g.path,
  source: g.source,
  aliases: g.aliases,
  banner: banner,
  streams: g.streams,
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
    String? banner,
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
            withBanner(
              entry('botw', name: 'Zelda', streams: streams, art: art),
              banner,
            ),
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

  group('header with banner', () {
    final art = File('test/fixtures/art/horizontal.png').absolute.path;

    testWidgets('shows the banner with title and Play, no Change image', (
      t,
    ) async {
      await pump(t, width: 1400, banner: art, streams: const []);
      await open(t);
      expect(find.byType(GameHero), findsOneWidget);
      expect(find.byKey(const ValueKey('game-hero-image')), findsOneWidget);
      expect(find.text('Change image'), findsNothing);
      expect(find.text('Play'), findsOneWidget);
      expect(
        find.descendant(
          of: find.byType(GameHero),
          matching: find.text('Zelda'),
        ),
        findsOneWidget,
      );
    });

    testWidgets('with streams the hero has no Play', (t) async {
      await pump(t, width: 1400, banner: art, streams: const [0]);
      await open(t);
      expect(find.byType(GameHero), findsOneWidget);
      expect(
        find.descendant(of: find.byType(GameHero), matching: find.text('Play')),
        findsNothing,
      );
    });

    testWidgets('the header uses the banner, not the card art', (t) async {
      await pump(t, width: 1400, art: art, streams: const []);
      await open(t);
      expect(find.byType(GameHero), findsNothing);
      expect(find.byKey(const ValueKey('game-hero-image')), findsNothing);
    });

    testWidgets('without a banner the page has no hero', (t) async {
      await pump(t, streams: const []);
      await open(t);
      expect(find.byType(GameHero), findsNothing);
      expect(find.text('Change image'), findsNothing);
    });

    testWidgets('high contrast shows no image', (t) async {
      await pump(
        t,
        banner: art,
        streams: const [],
        colors: LsColors.darkHighContrast,
      );
      await open(t);
      expect(find.byKey(const ValueKey('game-hero-image')), findsNothing);
    });

    testWidgets('a broken banner file falls back to no hero', (t) async {
      await pump(t, banner: 'test/fixtures/art/missing.png', streams: const []);
      await t.tap(find.widgetWithText(GameCard, 'Zelda'));
      await t.pump();
      await t.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 300)),
      );
      await t.pumpAndSettle();
      expect(find.byType(GameDetail), findsOneWidget);
      expect(find.byType(GameHero), findsNothing);
      expect(find.byTooltip('More options for Zelda'), findsOneWidget);
    });
  });

  group('game menu', () {
    final art = File('test/fixtures/art/horizontal.png').absolute.path;
    const tip = 'More options for Zelda';

    for (final (w, where) in [(1400.0, 'pane'), (390.0, 'page')]) {
      for (final withArt in [true, false]) {
        testWidgets(
          'one menu button, $where, ${withArt ? 'banner' : 'no art'}',
          (t) async {
            await pump(
              t,
              width: w,
              banner: withArt ? art : null,
              streams: const [],
            );
            await open(t);
            expect(find.byType(GameHero).evaluate().length, withArt ? 1 : 0);
            expect(find.byTooltip(tip), findsOneWidget);
            expect(
              find.bySemanticsLabel(RegExp('More options for Zelda')),
              findsOneWidget,
            );
            expect(find.text('Change image'), findsNothing);
            expect(
              t.getSize(find.byTooltip(tip)).shortestSide,
              greaterThanOrEqualTo(LsSize.target),
            );
            if (where == 'pane') {
              // Next to Close.
              expect(find.byTooltip('Close details'), findsOneWidget);
              expect(
                (t.getCenter(find.byTooltip(tip)).dy -
                        t.getCenter(find.byTooltip('Close details')).dy)
                    .abs(),
                lessThan(8),
              );
            }
          },
        );
      }
    }

    for (final (w, where) in [(1400.0, 'pane'), (390.0, 'page')]) {
      testWidgets('open menu stays inside the window, $where, es 200%', (
        t,
      ) async {
        await pump(t, width: w, locale: 'es', streams: const []);
        await t.pumpWidget(
          harness(
            c,
            GameDetail(
              emulator: 'ryujinx',
              gameKey: 'botw',
              clock: () => now,
              onClose: where == 'pane' ? () {} : null,
              showTitle: where == 'pane',
              onRename: (_) {},
              onAliases: (_) {},
              onInfo: (_) {},
            ),
            width: w,
            height: 900,
            locale: 'es',
            scale: 2,
          ),
        );
        await t.pump();
        await t.tap(find.byIcon(LsIcons.more));
        await t.pumpAndSettle();
        final menu = t.getRect(
          find
              .ancestor(
                of: find.byType(MenuItemButton).first,
                matching: find.byType(Material),
              )
              .first,
        );
        expect(menu.right, lessThanOrEqualTo(w - LsSpace.lg));
        expect(menu.left, greaterThanOrEqualTo(LsSpace.lg));
      });
    }

    testWidgets('arrow down moves between items; Space opens the menu', (
      t,
    ) async {
      await pump(t, width: 1400, streams: const []);
      await t.pumpWidget(
        harness(
          c,
          GameDetail(
            emulator: 'ryujinx',
            gameKey: 'botw',
            clock: () => now,
            onClose: () {},
            onRename: (_) {},
            onAliases: (_) {},
            onInfo: (_) {},
          ),
          width: 1400,
          height: 900,
        ),
      );
      await t.pump();
      Focus.of(t.element(find.byIcon(LsIcons.more))).requestFocus();
      await t.pump();
      await t.sendKeyEvent(LogicalKeyboardKey.space);
      await t.pumpAndSettle();
      expect(find.byType(MenuItemButton), findsWidgets);
      await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await t.pump();
      expect(_focusedItem(), 'Change banner…');
      await t.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await t.pump();
      expect(_focusedItem(), 'Rename…');
    });

    testWidgets('the page keeps the menu in the body, not the app bar', (
      t,
    ) async {
      await pump(t);
      await open(t);
      expect(
        find.descendant(of: find.byType(AppBar), matching: find.byTooltip(tip)),
        findsNothing,
      );
    });

    testWidgets('default wiring opens each dialog', (t) async {
      await pump(t, width: 1400);
      await open(t);
      for (final (item, probe) in [
        ('Rename…', const ValueKey('rename-field')),
        ('Aliases…', null),
        ('Game info', null),
      ]) {
        await t.tap(find.byTooltip(tip));
        await t.pumpAndSettle();
        expect(find.byType(MenuItemButton).evaluate().length, 4);
        await t.tap(find.text(item));
        await t.pumpAndSettle();
        expect(find.byType(Dialog), findsOneWidget, reason: item);
        if (probe != null) expect(find.byKey(probe), findsOneWidget);
        await t.tap(
          find.text('Cancel').evaluate().isNotEmpty
              ? find.text('Cancel')
              : find.byType(Dialog).first,
        );
        await t.pumpAndSettle();
        if (find.byType(Dialog).evaluate().isNotEmpty) {
          await t.sendKeyEvent(LogicalKeyboardKey.escape);
          await t.pumpAndSettle();
        }
      }
    });

    for (final (w, where) in [(390.0, 'compact page'), (1400.0, 'pane')]) {
      testWidgets('Rename then Save shows the name the link returns, $where', (
        t,
      ) async {
        await pump(t, width: w);
        await open(t);
        link.next = const dto.Snapshot(connection: online, players: ['Daniel']);
        link.nextConfigSet = const CallOk(null);
        link.nextGames = dto.GamesDto(
          games: [
            entry('botw', name: 'Breath of the Wild'),
            entry('mk8', name: 'Mario Kart'),
          ],
          recent: const [],
        );
        await t.tap(find.byTooltip(tip));
        await t.pumpAndSettle();
        await t.tap(find.text('Rename…'));
        await t.pumpAndSettle();
        // Typed text differs from what the link returns: the title must follow the link.
        await t.enterText(find.byKey(const ValueKey('rename-field')), 'Typed');
        await t.pump();
        await t.tap(find.byKey(const ValueKey('rename-save')));
        await t.pumpAndSettle();
        expect(link.calls, contains('config_set names.ryujinx.botw Typed'));
        expect(find.text('Breath of the Wild'), findsWidgets);
        expect(find.text('Typed'), findsNothing);
      });
    }

    testWidgets('four items in order, each calling its callback', (t) async {
      final calls = <String>[];
      t.view.physicalSize = const Size(900, 900);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      link = FakeDaemonLink()
        ..nextHistory = CallOk(history2())
        ..nextLeases = const CallOk([]);
      c = AppController(link)..start();
      addTearDown(c.dispose);
      await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
      link.emit(
        dto.LinkEvent.games(
          dto.GamesDto(
            games: [entry('botw', name: 'Zelda')],
            recent: const [],
          ),
        ),
      );
      await t.pump();
      await t.pumpWidget(
        harness(
          c,
          GameDetail(
            emulator: 'ryujinx',
            gameKey: 'botw',
            clock: () => now,
            onRename: (g) => calls.add('rename ${g.key}'),
            onAliases: (g) => calls.add('aliases ${g.key}'),
            onInfo: (g) => calls.add('info ${g.key}'),
          ),
          width: 900,
          height: 900,
        ),
      );
      await t.pump();
      await t.tap(find.byTooltip(tip));
      await t.pumpAndSettle();
      final labels = [
        for (final w in t.widgetList<MenuItemButton>(
          find.byType(MenuItemButton),
        ))
          ((w.child as Text).data),
      ];
      expect(labels, ['Change banner…', 'Rename…', 'Aliases…', 'Game info']);
      var first = true;
      for (final name in ['Rename…', 'Aliases…', 'Game info']) {
        if (!first) {
          await t.tap(find.byTooltip(tip));
          await t.pumpAndSettle();
        }
        first = false;
        await t.tap(find.text(name));
        await t.pumpAndSettle();
      }
      expect(calls, ['rename botw', 'aliases botw', 'info botw']);
    });

    testWidgets('keyboard: Enter opens, Esc closes, focus returns', (t) async {
      await pump(t, width: 1400);
      await open(t);
      Focus.of(t.element(find.byIcon(LsIcons.more))).requestFocus();
      bool onButton() =>
          FocusManager.instance.primaryFocus?.context
              ?.findAncestorWidgetOfExactType<IconButton>() !=
          null;
      await t.pump();
      expect(onButton(), isTrue);
      await t.sendKeyEvent(LogicalKeyboardKey.enter);
      await t.pumpAndSettle();
      expect(find.text('Change banner…'), findsOneWidget);
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      await t.pumpAndSettle();
      expect(find.text('Change banner…'), findsNothing);
      expect(onButton(), isTrue);
    });

    testWidgets('Change banner opens the banner picker and refreshes', (
      t,
    ) async {
      await pump(t, width: 1400);
      link
        ..nextArtFetch = const CallOk(
          ArtFetchDto(fetched: 0, missing: 0, failed: 0),
        )
        ..nextArtListing = const CallOk(
          ArtListingDto(download: true, items: []),
        )
        ..nextArtChoose = const CallOk(null);
      await open(t);
      await t.tap(find.byTooltip(tip));
      await t.pumpAndSettle();
      await t.tap(find.text('Change banner…'));
      await t.pumpAndSettle();
      expect(find.text('Change banner'), findsOneWidget);
      expect(link.calls, contains('art_listing ryujinx botw banner'));
      await t.tap(find.text('No banner'));
      await t.pumpAndSettle();
      expect(link.calls, contains('art_choose ryujinx botw none banner'));
      expect(link.gamesCalls, greaterThan(0));
    });
  });
}

/// The label of the focused menu item, or null.
String? _focusedItem() {
  final item = FocusManager.instance.primaryFocus?.context
      ?.findAncestorWidgetOfExactType<MenuItemButton>();
  final child = item?.child;
  return child is Text ? child.data : null;
}
