import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:lemusync/design/components/game_card.dart';
import 'package:lemusync/design/theme.dart';
import 'package:lemusync/design/tokens/colors.g.dart';
import 'package:lemusync/l10n/generated/app_localizations.dart';

import '../../support/fonts.dart';

Widget _app(Widget child, {LsColors colors = LsColors.light}) => MaterialApp(
  theme: lsTheme(colors),
  localizationsDelegates: const [
    AppLocalizations.delegate,
    GlobalMaterialLocalizations.delegate,
    GlobalWidgetsLocalizations.delegate,
    GlobalCupertinoLocalizations.delegate,
  ],
  supportedLocales: AppLocalizations.supportedLocales,
  home: Scaffold(
    body: Center(child: SizedBox(width: 320, child: child)),
  ),
);

void main() {
  setUpAll(loadBrandFonts);

  group('artTintIndex (FNV-1a 32 over lowercased "emulator/key", % 6)', () {
    test('pinned vectors', () {
      // Computed independently in Python: 2203233542 % 6 and 2678083907 % 6.
      expect(artTintIndex('dolphin', 'GAFE01'), 2);
      expect(artTintIndex('retroarch', 'Zelda: Ocarina'), 5);
    });

    test('is case-insensitive and stable', () {
      expect(
        artTintIndex('Dolphin', 'gafe01'),
        artTintIndex('dolphin', 'GAFE01'),
      );
    });
  });

  testWidgets('no art shows the title in the recess on the tint', (t) async {
    await t.pumpWidget(
      _app(
        const GameCard(
          title: 'Zelda',
          emulator: 'Dolphin',
          emulatorId: 'dolphin',
          gameKey: 'GAFE01',
        ),
      ),
    );
    final recess = find.byKey(const ValueKey('game-card-art'));
    expect(
      find.descendant(of: recess, matching: find.text('Zelda')),
      findsOneWidget,
    );
    final box = t.widget<ColoredBox>(
      find.descendant(of: recess, matching: find.byType(ColoredBox)).first,
    );
    const c = LsColors.light;
    expect(
      box.color,
      [
        c.artTint1,
        c.artTint2,
        c.artTint3,
        c.artTint4,
        c.artTint5,
        c.artTint6,
      ][2],
    );
  });

  testWidgets('a failed image load falls back to the title on tint', (t) async {
    await t.pumpWidget(
      _app(
        const GameCard(
          title: 'Zelda',
          emulator: 'Dolphin',
          art: '/nonexistent/art.png',
        ),
      ),
    );
    await t.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 300)),
    );
    await t.pump();
    await t.pump();
    final recess = find.byKey(const ValueKey('game-card-art'));
    expect(
      find.descendant(of: recess, matching: find.text('Zelda')),
      findsOneWidget,
    );
  });

  testWidgets('a failed load looks exactly like no art', (t) async {
    Future<(Color, double)> look(String? art) async {
      await t.pumpWidget(
        _app(
          GameCard(
            title: 'Zelda',
            emulator: 'Dolphin',
            emulatorId: 'dolphin',
            gameKey: 'GAFE01',
            art: art,
          ),
        ),
      );
      await t.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 300)),
      );
      await t.pump();
      await t.pump();
      final recess = find.byKey(const ValueKey('game-card-art'));
      final box = t.widget<ColoredBox>(
        find.descendant(of: recess, matching: find.byType(ColoredBox)).first,
      );
      return (box.color, t.getSize(find.byType(GameCard)).height);
    }

    final none = await look(null);
    final failed = await look('/nonexistent/art.png');
    expect(failed.$1, none.$1);
    expect(failed.$1, isNot(LsColors.light.surfaceSunken));
    expect(failed.$2, closeTo(none.$2, 0.01));
  });

  testWidgets('no-art and art cards are equally tall', (t) async {
    Future<double> height(String? art) async {
      await t.pumpWidget(
        _app(GameCard(title: 'Zelda', emulator: 'Dolphin', art: art)),
      );
      await t.pump();
      return t.getSize(find.byType(GameCard)).height;
    }

    final none = await height(null);
    final art = await height(
      File('test/fixtures/art/horizontal.png').absolute.path,
    );
    expect(none, closeTo(art, 0.01));
  });

  testWidgets('with art the recess holds no title', (t) async {
    await t.pumpWidget(
      _app(
        GameCard(
          title: 'Zelda',
          emulator: 'Dolphin',
          art: File('test/fixtures/art/horizontal.png').absolute.path,
        ),
      ),
    );
    final recess = find.byKey(const ValueKey('game-card-art'));
    expect(
      find.descendant(of: recess, matching: find.text('Zelda')),
      findsNothing,
    );
  });

  testWidgets('high contrast tints equal the sunken surface', (t) async {
    for (final c in [LsColors.lightHighContrast, LsColors.darkHighContrast]) {
      for (final tint in [
        c.artTint1,
        c.artTint2,
        c.artTint3,
        c.artTint4,
        c.artTint5,
        c.artTint6,
      ]) {
        expect(tint, c.surfaceSunken);
      }
    }
  });
}
