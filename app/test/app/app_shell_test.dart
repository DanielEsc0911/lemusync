import 'dart:ui' show Tristate;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/app/app_controller.dart';
import 'package:lemusync/app/app_scope.dart';
import 'package:lemusync/app/app_shell.dart';
import 'package:lemusync/app/destination.dart';
import 'package:lemusync/bridge/link/model.dart' as dto;
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/theme.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/l10n/generated/app_localizations.dart';
import 'package:lemusync/main.dart';
import 'package:lemusync/screens/games/game_detail.dart';
import 'package:lemusync/screens/games/games_screen.dart';

import '../screens/games/games_screen_test.dart' show entry;
import '../screens/harness.dart' show feed, now, status;
import '../support/fake_link.dart';
import '../support/fonts.dart';

Widget _app(
  Widget home, {
  LsColors colors = LsColors.light,
  Locale locale = const Locale('en'),
  double textScale = 1,
  bool disableAnimations = false,
}) {
  return MaterialApp(
    theme: lsTheme(colors),
    locale: locale,
    localizationsDelegates: const [
      AppLocalizations.delegate,
      GlobalMaterialLocalizations.delegate,
      GlobalWidgetsLocalizations.delegate,
      GlobalCupertinoLocalizations.delegate,
    ],
    supportedLocales: AppLocalizations.supportedLocales,
    builder: (context, child) => MediaQuery(
      data: MediaQuery.of(context).copyWith(
        textScaler: TextScaler.linear(textScale),
        disableAnimations: disableAnimations,
      ),
      child: child!,
    ),
    home: home,
  );
}

void _size(WidgetTester t, double w) {
  t.view.physicalSize = Size(w, 800);
  t.view.devicePixelRatio = 1;
  addTearDown(t.view.reset);
}

void main() {
  setUpAll(loadBrandFonts);

  Future<List<Destination>> pump(
    WidgetTester t,
    double w, {
    Locale locale = const Locale('en'),
    double scale = 1,
    LsColors colors = LsColors.light,
  }) async {
    _size(t, w);
    final picked = <Destination>[];
    await t.pumpWidget(
      _app(
        AppShell(
          current: Destination.home,
          onSelect: picked.add,
          body: const TextField(),
        ),
        locale: locale,
        textScale: scale,
        colors: colors,
      ),
    );
    return picked;
  }

  testWidgets('bar at 390, rail at 900, sidebar at 1400', (t) async {
    await pump(t, 390);
    expect(find.byType(NavigationBar), findsOneWidget);
    expect(find.byType(NavigationRail), findsNothing);
    await pump(t, 900);
    expect(find.byType(NavigationBar), findsNothing);
    expect(
      t.widget<NavigationRail>(find.byType(NavigationRail)).extended,
      isFalse,
    );
    await pump(t, 1400);
    expect(
      t.widget<NavigationRail>(find.byType(NavigationRail)).extended,
      isTrue,
    );
  });

  for (final w in [390.0, 900.0, 1400.0]) {
    testWidgets('Home, Games, Activity, Devices then Settings at $w', (
      t,
    ) async {
      await pump(t, w);
      final names = ['Home', 'Games', 'Activity', 'Devices', 'Settings'];
      final at = [for (final n in names) t.getTopLeft(find.text(n))];
      for (var k = 0; k < at.length - 1; k++) {
        expect(
          w < 600 ? at[k].dx < at[k + 1].dx : at[k].dy < at[k + 1].dy,
          isTrue,
        );
      }
    });

    testWidgets('tapping selects at $w', (t) async {
      final picked = await pump(t, w);
      await t.tap(find.text('Games'));
      await t.tap(find.text('Home'));
      expect(picked, [Destination.games, Destination.home]);
    });
  }

  testWidgets('Ctrl and Meta digits select; 6 does nothing', (t) async {
    final picked = await pump(t, 900);
    await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await t.sendKeyEvent(LogicalKeyboardKey.digit2);
    await t.sendKeyEvent(LogicalKeyboardKey.digit1);
    await t.sendKeyEvent(LogicalKeyboardKey.digit6);
    await t.sendKeyEvent(LogicalKeyboardKey.digit3);
    await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await t.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await t.sendKeyEvent(LogicalKeyboardKey.digit2);
    await t.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    expect(picked, [
      Destination.games,
      Destination.home,
      Destination.activity,
      Destination.games,
    ]);
  });

  testWidgets('plain digits in a text field do not select', (t) async {
    final picked = await pump(t, 900);
    await t.tap(find.byType(TextField));
    await t.pump();
    await t.sendKeyEvent(LogicalKeyboardKey.digit2);
    expect(picked, isEmpty);
  });

  testWidgets('tap targets, contrast and semantics', (t) async {
    for (final w in [390.0, 900.0]) {
      final h = t.ensureSemantics();
      await pump(t, w);
      await expectLater(t, meetsGuideline(androidTapTargetGuideline));
      await expectLater(t, meetsGuideline(textContrastGuideline));
      final data = t.getSemantics(find.text('Home').first);
      expect(data.label, contains('Home'));
      expect(data.flagsCollection.isSelected, Tristate.isTrue);
      h.dispose();
    }
  });

  testWidgets('200 percent text does not overflow, four themes, es', (t) async {
    for (final c in [
      LsColors.light,
      LsColors.dark,
      LsColors.lightHighContrast,
      LsColors.darkHighContrast,
    ]) {
      await pump(t, 390, scale: 2, colors: c, locale: const Locale('es'));
      expect(t.takeException(), isNull);
    }
  });

  testWidgets('reduce motion: no animation keeps running after a change', (
    t,
  ) async {
    _size(t, 900);
    var current = Destination.home;
    await t.pumpWidget(
      _app(
        AppShell(current: current, onSelect: (_) {}, body: const SizedBox()),
        disableAnimations: true,
      ),
    );
    current = Destination.games;
    await t.pumpWidget(
      _app(
        AppShell(current: current, onSelect: (_) {}, body: const SizedBox()),
        disableAnimations: true,
      ),
    );
    // NavigationRail runs its own short selection animation and ignores
    // disableAnimations; the shell adds none and nothing keeps running.
    await t.pump(const Duration(milliseconds: 500));
    expect(t.binding.transientCallbackCount, 0);
  });

  testWidgets('main wiring: opens on Home, Games reuses the gate', (t) async {
    _size(t, 900);
    final link = FakeDaemonLink();
    await t.pumpWidget(LemuSyncApp(link: link, locale: const Locale('en')));
    await t.pump();
    expect(link.hasListener, isTrue);
    // Home is the body (waiting for the daemon); Games shows the same gate.
    expect(find.text('Connecting…'), findsOneWidget);
    expect(find.text('Home'), findsOneWidget);
    await t.tap(find.text('Games'));
    await t.pump();
    expect(find.text('Connecting…'), findsOneWidget);
    expect(find.text('Games'), findsOneWidget);
    expect(find.text('Home'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a status-only notification does not rebuild the root (F2)', (
    t,
  ) async {
    _size(t, 900);
    final link = FakeDaemonLink()..configValues['ui.theme'] = '"dark"';
    await t.pumpWidget(LemuSyncApp(link: link, locale: const Locale('en')));
    await t.runAsync(() => Future<void>.delayed(Duration.zero));
    await t.pump();
    await t.pump(const Duration(milliseconds: 400));
    final app = t.widget<MaterialApp>(find.byType(MaterialApp));
    final theme = app.darkTheme;
    link.emit(
      dto.LinkEvent.status(
        dto.StatusDto(
          state: dto.StateDto.syncing,
          uploads: 0,
          downloads: 0,
          bytes: BigInt.zero,
          queued: 0,
          conflicts: 0,
          foreignLeases: 0,
        ),
      ),
    );
    await t.pump();
    await t.pump();
    final c = AppScope.maybeRead(t.element(find.byType(AppShell)))!;
    expect(c.state.status?.state, dto.StateDto.syncing); // it did notify
    final again = t.widget<MaterialApp>(find.byType(MaterialApp));
    expect(identical(again, app), isTrue);
    expect(identical(again.darkTheme, theme), isTrue);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a test-passed locale wins over ui.language', (t) async {
    _size(t, 900);
    final link = FakeDaemonLink()..configValues['ui.language'] = '"es"';
    await t.pumpWidget(LemuSyncApp(link: link, locale: const Locale('en')));
    await t.runAsync(() => Future<void>.delayed(Duration.zero));
    await t.pump();
    expect(find.text('Games'), findsOneWidget);
    expect(find.text('Juegos'), findsNothing);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('system plus the OS high-contrast flag selects the HC sets', (
    t,
  ) async {
    _size(t, 900);
    t.platformDispatcher.accessibilityFeaturesTestValue =
        const FakeAccessibilityFeatures(highContrast: true);
    addTearDown(t.platformDispatcher.clearAccessibilityFeaturesTestValue);
    await t.pumpWidget(
      LemuSyncApp(link: FakeDaemonLink(), locale: const Locale('en')),
    );
    await t.pump();
    final ctx = t.element(find.byType(Scaffold).first);
    expect(
      Theme.of(ctx).colorScheme.onSurface,
      lsTheme(LsColors.lightHighContrast).colorScheme.onSurface,
    );
    expect(
      lsTheme(LsColors.light).colorScheme.onSurface,
      isNot(lsTheme(LsColors.lightHighContrast).colorScheme.onSurface),
    );
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the debug banner is off', (t) async {
    _size(t, 900);
    await t.pumpWidget(
      LemuSyncApp(link: FakeDaemonLink(), locale: const Locale('en')),
    );
    expect(
      t
          .widget<MaterialApp>(find.byType(MaterialApp))
          .debugShowCheckedModeBanner,
      isFalse,
    );
    await t.pumpWidget(const SizedBox());
  });

  group('game detail across resizes (real shell)', () {
    Future<void> boot(WidgetTester t, double w) async {
      _size(t, w);
      final link = FakeDaemonLink();
      final c = AppController(link)..start();
      addTearDown(c.dispose);
      await feed(t, link, st: status(dto.StateDto.synced, lastSyncMs: 1));
      link.emit(
        dto.LinkEvent.games(
          dto.GamesDto(
            games: [
              entry('botw', name: 'Zelda', streams: const [0]),
              entry('mk8', name: 'Mario Kart'),
            ],
            recent: const [],
          ),
        ),
      );
      await t.pump();
      await t.pumpWidget(
        AppScope(
          controller: c,
          child: _app(
            AppShell(
              current: Destination.games,
              onSelect: (_) {},
              body: GamesScreen(clock: () => now),
            ),
          ),
        ),
      );
      await t.pump();
    }

    Future<void> resizeTo(WidgetTester t, double w) async {
      t.view.physicalSize = Size(w, 800);
      await t.pumpAndSettle();
    }

    Future<void> open(WidgetTester t) async {
      await t.tap(find.widgetWithText(GameCard, 'Zelda'));
      await t.pumpAndSettle();
    }

    void expectPane(WidgetTester t) {
      expect(find.byType(GameDetail), findsOneWidget);
      expect(find.byType(AppBar), findsNothing, reason: 'no pushed page');
      expect(find.byType(GameCard), findsWidgets, reason: 'grid beside it');
      expect(find.text('Zelda'), findsWidgets);
      expect(t.widget<GameDetail>(find.byType(GameDetail)).gameKey, 'botw');
    }

    void expectPage(WidgetTester t) {
      expect(find.byType(GameDetail), findsOneWidget);
      expect(find.byType(AppBar), findsOneWidget, reason: 'pushed page');
      expect(find.byType(GameCard), findsNothing);
    }

    testWidgets('(a) open at 500, widen to 1400: side pane', (t) async {
      await boot(t, 500);
      await open(t);
      expectPage(t);
      await resizeTo(t, 1400);
      expectPane(t);
    });

    testWidgets('(b) open at 900, widen to 1400: side pane', (t) async {
      await boot(t, 900);
      await open(t);
      expectPage(t);
      await resizeTo(t, 1400);
      expectPane(t);
    });

    testWidgets('(c) 1400 -> 900 -> 1400: pane, page, pane', (t) async {
      await boot(t, 1400);
      await open(t);
      expectPane(t);
      await resizeTo(t, 900);
      expectPage(t);
      await resizeTo(t, 1400);
      expectPane(t);
    });

    testWidgets('(d) 1400 -> 500 -> 1400: pane, page, pane', (t) async {
      await boot(t, 1400);
      await open(t);
      expectPane(t);
      await resizeTo(t, 500);
      expectPage(t);
      await resizeTo(t, 1400);
      expectPane(t);
    });

    testWidgets('(e) after (d), Close returns focus to the card', (t) async {
      await boot(t, 1400);
      // Keyboard open, so the card has focus to give back.
      final ink = find.descendant(
        of: find.widgetWithText(GameCard, 'Zelda'),
        matching: find.byType(InkWell),
      );
      final node = Focus.of(
        t.element(
          find.descendant(of: ink.first, matching: find.byType(Text)).first,
        ),
      );
      node.requestFocus();
      await t.pump();
      await t.sendKeyEvent(LogicalKeyboardKey.enter);
      await t.pumpAndSettle();
      expectPane(t);
      await resizeTo(t, 500);
      await resizeTo(t, 1400);
      expectPane(t);
      await t.tap(find.byTooltip('Close details'));
      await t.pumpAndSettle();
      expect(find.byType(GameDetail), findsNothing);
      final focused = FocusManager.instance.primaryFocus!;
      expect(
        focused.context!.findAncestorWidgetOfExactType<GameCard>(),
        isNotNull,
      );
    });
  });
}
