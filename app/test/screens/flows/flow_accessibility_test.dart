import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/call_result.dart';
import 'package:lemusync/app/folder_picker.dart';
import 'package:lemusync/bridge/link/flow_model.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/bridge/link/play.dart';
import 'package:lemusync/design/components/conflict_compare.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/components/progress_ring.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/screens/flows/play_sheet.dart';
import 'package:lemusync/screens/games/games_screen.dart';
import 'package:lemusync/screens/home/home_screen.dart';
import 'package:lemusync/screens/setup/setup_controller.dart';
import 'package:lemusync/screens/setup/setup_flow.dart';

import '../../support/fake_link.dart';
import '../../support/fonts.dart';
import '../games/game_detail_test.dart' show history2;
import '../games/games_screen_test.dart' show entry;
import '../harness.dart';
import 'play_test.dart' show conflictQ, done, lease, settle;
import 'resolve_test.dart' show conflict, moved;

/// Every 3c screen at 200 % text and 320 px, in the four themes, on desktop
/// and with the Android capability set; semantic order; reduce motion.
void main() {
  setUpAll(loadBrandFonts);

  late FakeDaemonLink link;
  late AppController c;

  /// 200 % applies to the screen (harness `scale`) and to the dialogs and
  /// sheets, which sit above the harness's own MediaQuery (platform value).
  void bigText(WidgetTester t, {double width = 320, bool reduce = false}) {
    t.view.physicalSize = Size(width, 900);
    t.view.devicePixelRatio = 1;
    t.platformDispatcher.textScaleFactorTestValue = 2;
    if (reduce) {
      t.platformDispatcher.accessibilityFeaturesTestValue =
          const FakeAccessibilityFeatures(disableAnimations: true);
    }
    addTearDown(() {
      t.view.reset();
      t.platformDispatcher.clearTextScaleFactorTestValue();
      t.platformDispatcher.clearAccessibilityFeaturesTestValue();
    });
  }

  LeaseDto leaseOf({bool ours = false, bool live = false}) => LeaseDto(
    player: 'p0',
    emulator: 'ryujinx',
    game: 'botw',
    device: 'phone',
    renewedMs: ago(const Duration(minutes: 5)),
    live: live,
    ours: ours,
  );

  Future<void> boot(
    WidgetTester t,
    Widget home, {
    required LsColors colors,
    bool android = false,
    int conflicts = 0,
    int width = 320,
    List<String> players = const ['Daniel'],
    List<LeaseDto> leases = const [],
    bool reduce = false,
  }) async {
    bigText(t, width: width.toDouble(), reduce: reduce);
    link = FakeDaemonLink()
      ..nextHistory = CallOk(history2())
      ..nextLeases = CallOk(leases)
      ..nextConflicts = CallOk([
        conflict(),
        if (conflicts > 1) conflict(game: 'mk8'),
      ])
      ..nextResolve = CallOk(moved());
    c = AppController(link)..start();
    addTearDown(c.dispose);
    await feed(
      t,
      link,
      st: status(
        conflicts > 0 ? dto.StateDto.attention : dto.StateDto.synced,
        lastSyncMs: 1,
        conflicts: conflicts,
      ),
      players: players,
    );
    link.emit(
      dto.LinkEvent.games(
        dto.GamesDto(
          games: [
            entry(
              'botw',
              name: 'The Legend of Zelda: Breath of the Wild',
              streams: [0],
            ),
            entry('mk8', name: 'Mario Kart 8 Deluxe'),
          ],
          recent: const [],
        ),
      ),
    );
    await t.pump();
    await t.pumpWidget(
      harness(
        c,
        home,
        colors: colors,
        scale: 2,
        width: width.toDouble(),
        height: 900,
        locale: 'es',
        disableAnimations: reduce,
        picker: android ? FakeFolderPicker(needsApply: true) : null,
      ),
    );
    await t.pump();
  }

  void noOverflow(WidgetTester t) => expect(t.takeException(), isNull);

  Future<void> openDetail(WidgetTester t) async {
    await t.tap(
      find.widgetWithText(GameCard, 'The Legend of Zelda: Breath of the Wild'),
    );
    await settle(t);
  }

  for (final MapEntry(key: theme, value: colors) in themes.entries) {
    for (final android in [false, true]) {
      final tag = '$theme${android ? ' android' : ''}';
      Future<void> games(
        WidgetTester t, {
        int conflicts = 0,
        List<LeaseDto> leases = const [],
        List<String> players = const ['Daniel'],
      }) => boot(
        t,
        GamesScreen(clock: () => now),
        colors: colors,
        android: android,
        conflicts: conflicts,
        leases: leases,
        players: players,
      );

      testWidgets('game detail, lease elsewhere, $tag', (t) async {
        await games(t, leases: [leaseOf()]);
        await openDetail(t);
        noOverflow(t);
      });

      testWidgets('game detail, our stale lease, two players, $tag', (t) async {
        await games(
          t,
          leases: [leaseOf(ours: true)],
          players: const ['Daniel', 'Ana'],
          conflicts: 1,
        );
        await openDetail(t);
        noOverflow(t);
      });

      testWidgets('Release confirm, $tag', (t) async {
        await games(t, leases: [leaseOf(ours: true)]);
        await openDetail(t);
        await t.tap(find.text('Liberar'));
        await settle(t);
        expect(find.byType(AlertDialog), findsOneWidget);
        noOverflow(t);
      });

      testWidgets('Restore confirm, $tag', (t) async {
        await games(t);
        await openDetail(t);
        await t.tap(find.text('Restaurar').last);
        await settle(t);
        expect(find.byType(AlertDialog), findsOneWidget);
        noOverflow(t);
      });

      testWidgets('Restore done banner, $tag', (t) async {
        await games(t);
        link.nextRestore = CallOk(moved());
        await openDetail(t);
        await t.tap(find.text('Restaurar').last);
        await settle(t);
        await t.tap(
          find.descendant(
            of: find.byType(AlertDialog),
            matching: find.widgetWithText(FilledButton, 'Restaurar'),
          ),
        );
        await settle(t);
        expect(find.byType(AlertDialog), findsNothing);
        expect(
          find.textContaining(android ? 'Listo.' : 'Restaurada.'),
          findsWidgets,
        );
        noOverflow(t);
      });

      Future<void> home(WidgetTester t, int n) => boot(
        t,
        HomeScreen(clock: () => now),
        colors: colors,
        android: android,
        conflicts: n,
      );

      testWidgets('Resolve compare and confirm, $tag', (t) async {
        await home(t, 1);
        await t.tap(find.text('Revisar'));
        await settle(t);
        expect(find.byType(ConflictCompare), findsOneWidget);
        noOverflow(t);
        await t.tap(find.byType(FilledButton).first);
        await settle(t);
        expect(find.byType(AlertDialog), findsOneWidget);
        noOverflow(t);
      });

      testWidgets('Resolve list, $tag', (t) async {
        await home(t, 2);
        await t.tap(find.text('Revisar'));
        await settle(t);
        noOverflow(t);
      });

      if (android) continue;

      Future<FakePlaySession> play(WidgetTester t) async {
        await games(t);
        await t.tap(find.byTooltip('Jugar').first);
        await settle(t);
        expect(find.byType(PlaySheet), findsOneWidget);
        return link.plays.last;
      }

      final steps = <String, PlayUpdate Function()?>{
        'pulling': null,
        'waiting': () => const PlayUpdate.step(PlayStepDto.waitingForLease),
        'lease live': lease,
        'lease stale': () => lease(stale: true),
        'conflict': conflictQ,
        'playing': () => const PlayUpdate.step(PlayStepDto.playing),
        'uploading': () => const PlayUpdate.step(PlayStepDto.uploading),
        'done': done,
        'failed': () => const PlayUpdate.failed(
          dto.ConnectionState.failed(code: 'backend_offline', message: 'x'),
        ),
      };
      for (final MapEntry(key: name, value: make) in steps.entries) {
        testWidgets('play sheet $name, $tag', (t) async {
          final s = await play(t);
          if (make != null) s.push(make());
          await settle(t);
          noOverflow(t);
        });
      }

      for (final kind in ['done', 'failed']) {
        testWidgets('play result banner $kind, $tag', (t) async {
          final s = await play(t);
          // The result shows as a banner only if the sheet was closed first
          // (a result seen in the sheet needs no banner).
          Navigator.of(t.element(find.byType(PlaySheet))).pop();
          await settle(t);
          expect(find.byType(PlaySheet), findsNothing);
          s.push(
            kind == 'done'
                ? done()
                : const PlayUpdate.failed(
                    dto.ConnectionState.failed(
                      code: 'backend_offline',
                      message: 'x',
                    ),
                  ),
          );
          await settle(t);
          expect(find.byType(PlaySheet), findsNothing);
          expect(
            find.textContaining(kind == 'done' ? 'Listo.' : 'no terminó'),
            findsWidgets,
          );
          noOverflow(t);
        });
      }
    }
  }

  testWidgets('game detail side pane at 1200 and 200 %', (t) async {
    await boot(
      t,
      GamesScreen(clock: () => now),
      colors: themes['light']!,
      width: 1200,
      leases: [leaseOf()],
    );
    await openDetail(t);
    noOverflow(t);
  });

  for (final MapEntry(key: theme, value: colors) in themes.entries) {
    for (final android in [false, true]) {
      for (final (step, joining) in [
        for (final s in SetupStep.values) (s, s == SetupStep.mapAccounts),
        (SetupStep.passphrase, true),
      ]) {
        testWidgets(
          'setup ${step.name}${joining ? ' (join)' : ''}, $theme${android ? ' android' : ''}',
          (t) async {
            bigText(t);
            link = FakeDaemonLink();
            c = AppController(link)..start();
            addTearDown(c.dispose);
            final picker = FakeFolderPicker(needsApply: android);
            await t.pumpWidget(
              harness(
                c,
                SetupFlow(
                  setup: SetupController(
                    link,
                    picker,
                    start: step,
                    joining: joining,
                  ),
                ),
                colors: colors,
                scale: 2,
                width: 320,
                height: 900,
                locale: 'es',
                picker: picker,
              ),
            );
            await t.pump();
            await t.pump();
            noOverflow(t);
          },
        );
      }
    }
  }

  testWidgets('setup join and storage screens at 200 % and 320', (t) async {
    bigText(t);
    link = FakeDaemonLink();
    c = AppController(link)..start();
    addTearDown(c.dispose);
    final picker = FakeFolderPicker();
    await t.pumpWidget(
      harness(
        c,
        SetupFlow(setup: SetupController(link, picker)),
        scale: 2,
        width: 320,
        height: 900,
        picker: picker,
      ),
    );
    await t.tap(find.text('Join an existing repo'));
    await t.pumpAndSettle();
    noOverflow(t);
  });

  testWidgets('play sheet order: title first, Cancel before the confirm', (
    t,
  ) async {
    final h = t.ensureSemantics();
    await boot(t, GamesScreen(clock: () => now), colors: themes['light']!);
    await t.tap(find.byTooltip('Jugar').first);
    await settle(t);
    link.plays.last.push(lease());
    await settle(t);
    await t.ensureVisible(find.text('Jugar de todos modos'));
    await t.tap(find.text('Jugar de todos modos'));
    await settle(t);
    final labels = <String>[];
    void walk(SemanticsNode n) {
      if (n.label.isNotEmpty) labels.add(n.label);
      for (final k in n.debugListChildrenInOrder(
        DebugSemanticsDumpOrder.traversalOrder,
      )) {
        walk(k);
      }
    }

    walk(t.binding.renderViews.first.owner!.semanticsOwner!.rootSemanticsNode!);
    final title = labels.indexWhere((l) => l == '¿Jugar de todos modos?');
    final cancel = labels.indexWhere((l) => l == 'Cancelar');
    final confirm = labels.lastIndexWhere((l) => l == 'Jugar de todos modos');
    expect(title, isNonNegative, reason: '$labels');
    expect(cancel, isNonNegative, reason: '$labels');
    expect(confirm, isNonNegative, reason: '$labels');
    expect(title, lessThan(cancel), reason: '$labels');
    expect(cancel, lessThan(confirm), reason: '$labels');
    h.dispose();
  });

  for (final reduce in [true, false]) {
    testWidgets('reduce motion ${reduce ? 'on: no' : 'off: an'} animation '
        'on the pulling step', (t) async {
      await boot(
        t,
        GamesScreen(clock: () => now),
        colors: themes['light']!,
        reduce: reduce,
      );
      await t.tap(find.byTooltip('Jugar').first);
      await settle(t);
      expect(find.byType(PlaySheet), findsOneWidget);
      expect(find.byType(ProgressRing), findsWidgets);
      await t.pump(const Duration(milliseconds: 50));
      expect(t.hasRunningAnimations, !reduce);
    });
  }
}
